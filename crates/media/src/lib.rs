//! Local, bounded RTP transport between the privileged receiver and desktop player.
#[cfg(unix)]
pub mod relay;

pub mod lpcm;

pub const MAX_PACKET: usize = 65_507;
pub const END_SESSION: &[u8] = &[0];

/// Validate the RTP v2 header, extensions/padding and MPEG-TS payload type.
/// Datagrams remain intact so GStreamer's jitterbuffer can use sequence/timestamps.
pub fn is_mpegts_rtp(packet: &[u8]) -> bool {
    if packet.len() < 12
        || packet.len() > MAX_PACKET
        || packet[0] >> 6 != 2
        || packet[1] & 0x7f != 33
    {
        return false;
    }
    let mut start = 12 + usize::from(packet[0] & 0x0f) * 4;
    if start > packet.len() {
        return false;
    }
    if packet[0] & 0x10 != 0 {
        let Some(header) = packet.get(start..start + 4) else {
            return false;
        };
        start += 4 + usize::from(u16::from_be_bytes([header[2], header[3]])) * 4;
    }
    let end = if packet[0] & 0x20 != 0 {
        let padding = usize::from(*packet.last().unwrap_or(&0));
        if padding == 0 || padding > packet.len() {
            return false;
        }
        packet.len() - padding
    } else {
        packet.len()
    };
    let Some(payload) = packet.get(start..end) else {
        return false;
    };
    !payload.is_empty()
        && payload.len() % 188 == 0
        && payload.chunks_exact(188).all(|ts| ts[0] == 0x47)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_packet_boundaries_and_mpegts_sync() {
        let mut p = vec![0; 12 + 188];
        p[0] = 0x80;
        p[1] = 33;
        p[12] = 0x47;
        assert!(is_mpegts_rtp(&p));
        p[12] = 0;
        assert!(!is_mpegts_rtp(&p));
        p[12] = 0x47;
        p[0] = 0x90;
        assert!(!is_mpegts_rtp(&p)); // extension consumes payload
        assert!(!is_mpegts_rtp(&p[..5]));
    }
}

#[cfg(feature = "gst-runtime")]
pub mod pipeline;
