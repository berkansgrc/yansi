use pardus_cast_core::control::ReceiverEvent;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Starting,
    WifiConsent {
        interface: String,
    },
    Ready,
    Request {
        peer: String,
        name: Option<String>,
    },
    Pairing,
    GroupReady,
    Connected,
    Receiving,
    Streaming,
    Stopping,
    Error(String),
}

impl Phase {
    pub fn apply(&mut self, event: ReceiverEvent) {
        if matches!(self, Self::Stopping)
            && !matches!(event, ReceiverEvent::Stopped | ReceiverEvent::Error { .. })
        {
            return;
        }
        if matches!(self, Self::Error(_)) && matches!(event, ReceiverEvent::Stopped) {
            return;
        }
        if matches!(self, Self::Streaming) && matches!(event, ReceiverEvent::Receiving) {
            return;
        }
        *self = match event {
            ReceiverEvent::Concurrent { .. } | ReceiverEvent::AdapterSelected { .. } => return,
            ReceiverEvent::WifiConsent { interface } => Self::WifiConsent { interface },
            ReceiverEvent::Starting => Self::Starting,
            ReceiverEvent::Ready { .. } | ReceiverEvent::RequestDismissed => Self::Ready,
            ReceiverEvent::Request { peer, name } => Self::Request { peer, name },
            ReceiverEvent::Pairing => Self::Pairing,
            ReceiverEvent::GroupReady => Self::GroupReady,
            ReceiverEvent::IpReady => Self::Connected,
            ReceiverEvent::Receiving => Self::Receiving,
            ReceiverEvent::Stopped => Self::Idle,
            ReceiverEvent::Error { message } => Self::Error(message),
        }
    }
    pub fn frame(&mut self) {
        if matches!(self, Self::Connected | Self::Receiving | Self::Streaming) {
            *self = Self::Streaming;
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Kapalı",
            Self::Starting => "Başlatılıyor",
            Self::Ready => "Bağlantı bekleniyor",
            Self::WifiConsent { .. } | Self::Request { .. } => "Onay bekleniyor",
            Self::Pairing => "Eşleşiyor",
            Self::GroupReady => "IP bağlantısı kuruluyor",
            Self::Connected | Self::Receiving => "Yayın hazırlanıyor",
            Self::Streaming => "Yayında",
            Self::Stopping => "Kapatılıyor",
            Self::Error(_) => "Bağlantı hatası",
        }
    }
    pub fn title(&self) -> &'static str {
        match self {
            Self::Idle => "Tablet ekranını yansıt",
            Self::Starting => "Alıcı hazırlanıyor",
            Self::Ready => "Tahta bağlantıya hazır",
            Self::WifiConsent { .. } => "Wi-Fi geçici olarak kesilsin mi?",
            Self::Request { .. } => "Yeni bağlantı isteği",
            Self::Pairing | Self::GroupReady | Self::Connected | Self::Receiving => {
                "Tablet bağlanıyor"
            }
            Self::Streaming => "Tablet yayını",
            Self::Stopping => "Yayın kapatılıyor",
            Self::Error(_) => "Bağlantı kurulamıyor",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reception_does_not_claim_to_show_video_until_frame() {
        let mut phase = Phase::Starting;
        phase.apply(ReceiverEvent::Ready {
            name: "Tahta".into(),
        });
        phase.apply(ReceiverEvent::Request {
            peer: "aa".into(),
            name: None,
        });
        assert!(matches!(phase, Phase::Request { .. }));
        phase.apply(ReceiverEvent::Pairing);
        phase.apply(ReceiverEvent::IpReady);
        phase.apply(ReceiverEvent::Receiving);
        assert_eq!(phase, Phase::Receiving);
        phase.frame();
        assert_eq!(phase, Phase::Streaming);
        phase.apply(ReceiverEvent::Receiving);
        assert_eq!(phase, Phase::Streaming);
    }
    #[test]
    fn stop_prevents_stale_request_and_frame_from_restoring_session() {
        let mut phase = Phase::Stopping;
        phase.apply(ReceiverEvent::Request {
            peer: "aa".into(),
            name: None,
        });
        phase.frame();
        assert_eq!(phase, Phase::Stopping);
        phase.apply(ReceiverEvent::Stopped);
        assert_eq!(phase, Phase::Idle);
    }
}

#[cfg(unix)]
pub mod update;
