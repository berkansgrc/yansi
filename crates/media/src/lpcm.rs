//! Normalize WFD R1 stereo LPCM (private stream type 0x83) to HDMV LPCM.
//! The audio bytes and PES timestamps remain untouched; only descriptors and
//! the four-byte private LPCM header change before GStreamer's TS demuxer.

const TS: usize = 188;
const WFD_PMT_PID: u16 = 0x100;

#[derive(Debug)]
pub struct Normalizer {
    pmt_pid: u16,
    pcm_pid: Option<u16>,
}
impl Default for Normalizer {
    fn default() -> Self {
        Self {
            pmt_pid: WFD_PMT_PID,
            pcm_pid: None,
        }
    }
}

fn pid(hi: u8, lo: u8) -> u16 {
    (u16::from(hi & 0x1f) << 8) | u16::from(lo)
}
fn length12(hi: u8, lo: u8) -> usize {
    (usize::from(hi & 0x0f) << 8) | usize::from(lo)
}
fn write_length(bytes: &mut [u8], len: usize) {
    bytes[0] = (bytes[0] & 0xf0) | ((len >> 8) as u8 & 0x0f);
    bytes[1] = len as u8;
}

pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn payload_start(packet: &[u8]) -> Option<usize> {
    if packet.len() != TS || packet[0] != 0x47 || packet[1] & 0x80 != 0 || packet[3] & 0xc0 != 0 {
        return None;
    }
    let offset = match (packet[3] >> 4) & 3 {
        1 => 4,
        3 => 5 + usize::from(packet[4]),
        _ => return None,
    };
    (offset < TS).then_some(offset)
}

fn section_start(packet: &[u8], payload: usize) -> Option<usize> {
    let offset = payload + 1 + usize::from(*packet.get(payload)?);
    (offset + 3 <= TS).then_some(offset)
}

fn section(packet: &[u8], start: usize) -> Option<&[u8]> {
    let len = length12(*packet.get(start + 1)?, *packet.get(start + 2)?);
    let data = packet.get(start..start + 3 + len)?;
    (data.len() >= 8 && crc32(data) == 0).then_some(data)
}

fn descriptor_present(mut descriptors: &[u8], tag: u8) -> bool {
    while descriptors.len() >= 2 {
        let len = usize::from(descriptors[1]);
        if descriptors.len() < 2 + len {
            return false;
        }
        if descriptors[0] == tag {
            return true;
        }
        descriptors = &descriptors[2 + len..];
    }
    false
}

impl Normalizer {
    pub fn normalize(&mut self, bytes: &mut [u8]) -> Result<(), &'static str> {
        if bytes.len() % TS != 0 {
            return Err("MPEG-TS tamponu 188 baytlık paketlere hizalı değil");
        }
        for packet in bytes.chunks_exact_mut(TS) {
            if packet[1] & 0x40 == 0 {
                continue;
            }
            let Some(start) = payload_start(packet) else {
                continue;
            };
            let track = pid(packet[1], packet[2]);
            if track == 0 {
                if let Some(data) =
                    section_start(packet, start).and_then(|offset| section(packet, offset))
                {
                    if data[0] == 0 && data.len() >= 12 {
                        for program in data[8..data.len() - 4].chunks_exact(4) {
                            if program[0] != 0 || program[1] != 0 {
                                self.pmt_pid = pid(program[2], program[3]);
                                break;
                            }
                        }
                    }
                }
            } else if track == self.pmt_pid {
                if let Some(offset) = section_start(packet, start) {
                    self.rewrite_pmt(packet, offset)?;
                }
            } else if self.pcm_pid == Some(track) {
                Self::rewrite_pes(packet, start)?;
            }
        }
        Ok(())
    }

    fn rewrite_pmt(&mut self, packet: &mut [u8], start: usize) -> Result<(), &'static str> {
        if packet[start] != 2 {
            return Ok(());
        }
        let Some(data) = section(packet, start) else {
            // Ignore an incomplete/corrupted PSI update until the repeated PMT arrives.
            return Ok(());
        };
        if data.len() < 16 {
            return Ok(());
        }
        let mut table = data[..data.len() - 4].to_vec();
        let descriptors_len = length12(table[10], table[11]);
        let first_es = 12 + descriptors_len;
        if first_es > table.len() {
            return Err("PMT program açıklama uzunluğu geçersiz");
        }
        let mut cursor = first_es;
        let mut pcm = None;
        while cursor < table.len() {
            if cursor + 5 > table.len() {
                return Err("PMT akış kaydı eksik");
            }
            let len = length12(table[cursor + 3], table[cursor + 4]);
            let end = cursor + 5 + len;
            let descriptors = table
                .get(cursor + 5..end)
                .ok_or("PMT akış açıklaması eksik")?;
            if table[cursor] == 0x83 && descriptor_present(descriptors, 0x83) {
                if pcm.is_some() {
                    return Err("Birden fazla WFD LPCM akışı desteklenmiyor");
                }
                pcm = Some(pid(table[cursor + 1], table[cursor + 2]));
                table[cursor] = 0x80; // HDMV LPCM
            }
            cursor = end;
        }
        let Some(pcm) = pcm else {
            self.pcm_pid = None;
            return Ok(());
        };
        // GStreamer identifies 0x80 LPCM only in an HDMV program.
        // Preserve existing program descriptors and append registration descriptor.
        table.splice(first_es..first_es, [0x05, 0x04, b'H', b'D', b'M', b'V']);
        write_length(&mut table[10..12], descriptors_len + 6);
        let new_section_len = table.len() + 4 - 3;
        write_length(&mut table[1..3], new_section_len);
        let crc = crc32(&table);
        table.extend_from_slice(&crc.to_be_bytes());
        let original_end = start + data.len();
        let new_end = start + table.len();
        if new_end > TS || packet[original_end..new_end].iter().any(|b| *b != 0xff) {
            return Err("WFD LPCM PMT dönüşümü için tek TS paketinde yeterli dolgu yok");
        }
        packet[start..new_end].copy_from_slice(&table);
        self.pcm_pid = Some(pcm);
        Ok(())
    }

    fn rewrite_pes(packet: &mut [u8], start: usize) -> Result<(), &'static str> {
        let pes = &mut packet[start..];
        if pes.len() < 9 || pes[..4] != [0, 0, 1, 0xbd] {
            return Err("WFD LPCM PES başlığı geçersiz");
        }
        let length = usize::from(u16::from_be_bytes([pes[4], pes[5]]));
        let header_len = usize::from(pes[8]);
        let audio = length
            .checked_sub(3 + header_len + 4)
            .ok_or("WFD LPCM PES uzunluğu geçersiz")?;
        if audio == 0 || audio % 4 != 0 {
            return Err("WFD LPCM stereo örnek uzunluğu geçersiz");
        }
        let private = pes
            .get_mut(9 + header_len..13 + header_len)
            .ok_or("WFD LPCM özel başlığı TS paketine sığmıyor")?;
        if private[0] != 0xa0 || private[1] != 0x06 || private[3] != 0x11 {
            return Err("Yalnızca WFD 16-bit 48 kHz stereo LPCM destekleniyor");
        }
        let audio = (audio as u16).to_be_bytes();
        private.copy_from_slice(&[audio[0], audio[1], 0x31, 0x40]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rewrites_wfd_pmt_and_pes_preserving_samples_and_crc() {
        let mut pmt = [0xff; TS];
        pmt[..5].copy_from_slice(&[0x47, 0x41, 0, 0x10, 0]);
        let mut table = vec![
            2, 0xb0, 0, 0, 1, 0xc1, 0, 0, 0xe0, 0x11, 0xf0, 0, 0x1b, 0xf0, 0, 0xf0, 0, 0x83, 0xf1,
            0, 0xf0, 3, 0x83, 1, 0,
        ];
        let len = table.len() + 4 - 3;
        write_length(&mut table[1..3], len);
        let crc = crc32(&table);
        table.extend_from_slice(&crc.to_be_bytes());
        pmt[5..5 + table.len()].copy_from_slice(&table);
        let mut pcm = [0xff; TS];
        pcm[..4].copy_from_slice(&[0x47, 0x51, 0, 0x10]);
        pcm[4..17].copy_from_slice(&[0, 0, 1, 0xbd, 0, 11, 0x80, 0, 0, 0xa0, 6, 0, 0x11]);
        pcm[17..21].copy_from_slice(&[1, 2, 3, 4]);
        let mut normalizer = Normalizer::default();
        normalizer.normalize(&mut pmt).unwrap();
        let data = section(&pmt, 5).unwrap();
        assert!(data.windows(4).any(|w| w == b"HDMV"));
        assert_eq!(normalizer.pcm_pid, Some(0x1100));
        normalizer.normalize(&mut pcm).unwrap();
        assert_eq!(&pcm[13..21], &[0, 4, 0x31, 0x40, 1, 2, 3, 4]);
    }
}
