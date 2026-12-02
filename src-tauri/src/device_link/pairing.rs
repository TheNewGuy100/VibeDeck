//! The window in which a device may pair: one secret, used once, for a short time, with few tries.
//!
//! The host opens it when its owner asks to add a device and shows the QR code. The secret is what the code
//! carries; it is mixed into the handshake (see `session`), so it never crosses the network. Time is passed in,
//! so the rules can be tested without waiting.

use super::session::{random_secret, LinkError, Secret};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// How long a code stays good.
pub const WINDOW: Duration = Duration::from_secs(120);
/// Wrong secrets allowed before the window closes by itself.
pub const MAX_ATTEMPTS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowError {
    Expired,
    Used,
    TooManyAttempts,
}

#[derive(Debug)]
pub struct PairingWindow {
    secret: Secret,
    opened: Instant,
    ttl: Duration,
    attempts_left: u8,
    used: bool,
}

impl PairingWindow {
    pub fn open(now: Instant) -> Result<Self, LinkError> {
        Self::open_with(now, WINDOW, MAX_ATTEMPTS)
    }

    pub fn open_with(now: Instant, ttl: Duration, attempts: u8) -> Result<Self, LinkError> {
        Ok(PairingWindow { secret: random_secret()?, opened: now, ttl, attempts_left: attempts, used: false })
    }

    /// For the QR code. Only the host's screen shows it.
    pub fn secret(&self) -> &Secret {
        &self.secret
    }

    /// An attempt starts: gives the secret to run a handshake with, and counts the try. Whether it worked is told
    /// with `succeeded`; anything else (a wrong secret, a connection that dropped) stays counted.
    pub fn begin_attempt(&mut self, now: Instant) -> Result<Secret, WindowError> {
        if self.used {
            return Err(WindowError::Used);
        }
        if now.saturating_duration_since(self.opened) >= self.ttl {
            return Err(WindowError::Expired);
        }
        if self.attempts_left == 0 {
            return Err(WindowError::TooManyAttempts);
        }
        self.attempts_left -= 1;
        Ok(self.secret)
    }

    /// The handshake finished: the secret is spent, for good.
    pub fn succeeded(&mut self) {
        self.used = true;
        self.secret = [0u8; 32];
    }

    pub fn is_open(&self, now: Instant) -> bool {
        !self.used && self.attempts_left > 0 && now.saturating_duration_since(self.opened) < self.ttl
    }
}

/// What the QR code says: where to knock, and the secret to knock with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub addresses: Vec<IpAddr>,
    pub port: u16,
    pub secret: Secret,
}

const SCHEME: &str = "vibedeck-link:";
const MAX_ADDRESSES: usize = 4;

impl Offer {
    /// `vibedeck-link:1;192.168.0.5,192.168.0.6;47321;<secret in base64url>`
    pub fn encode(&self) -> String {
        let addresses: Vec<String> = self.addresses.iter().take(MAX_ADDRESSES).map(|a| a.to_string()).collect();
        format!("{SCHEME}{};{};{};{}", super::protocol::VERSION, addresses.join(","), self.port, URL_SAFE_NO_PAD.encode(self.secret))
    }

    /// Anything that is not exactly an offer of this version is refused: a code is data from the outside.
    pub fn decode(text: &str) -> Option<Offer> {
        if text.len() > 300 {
            return None;
        }
        let parts: Vec<&str> = text.strip_prefix(SCHEME)?.split(';').collect();
        let [version, addresses, port, secret] = parts[..] else { return None };
        if version.parse::<u16>().ok()? != super::protocol::VERSION {
            return None;
        }
        let addresses: Vec<IpAddr> = addresses.split(',').map(|a| a.parse().ok()).collect::<Option<_>>()?;
        if addresses.is_empty() || addresses.len() > MAX_ADDRESSES {
            return None;
        }
        let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
        let secret: Secret = URL_SAFE_NO_PAD.decode(secret).ok()?.try_into().ok()?;
        Some(Offer { addresses, port, secret })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_good_for_one_success_only() {
        let now = Instant::now();
        let mut window = PairingWindow::open(now).unwrap();
        let secret = window.begin_attempt(now).unwrap();
        assert_eq!(&secret, window.secret());
        window.succeeded();
        assert_eq!(window.begin_attempt(now), Err(WindowError::Used));
        assert!(!window.is_open(now));
        assert_eq!(window.secret(), &[0u8; 32]);
    }

    #[test]
    fn a_secret_expires() {
        let now = Instant::now();
        let mut window = PairingWindow::open_with(now, Duration::from_secs(10), 3).unwrap();
        assert!(window.begin_attempt(now + Duration::from_secs(9)).is_ok());
        assert_eq!(window.begin_attempt(now + Duration::from_secs(10)), Err(WindowError::Expired));
        assert!(!window.is_open(now + Duration::from_secs(11)));
    }

    #[test]
    fn tries_are_limited_even_when_each_one_fails() {
        let now = Instant::now();
        let mut window = PairingWindow::open(now).unwrap();
        for _ in 0..MAX_ATTEMPTS {
            assert!(window.begin_attempt(now).is_ok());
        }
        assert_eq!(window.begin_attempt(now), Err(WindowError::TooManyAttempts));
        assert!(!window.is_open(now));
    }

    #[test]
    fn the_offer_survives_the_code_and_only_that() {
        let offer = Offer { addresses: vec!["192.168.0.5".parse().unwrap(), "10.0.0.2".parse().unwrap()], port: 47321, secret: random_secret().unwrap() };
        let text = offer.encode();
        assert!(text.len() < 120, "a short code is easier to scan: {}", text.len());
        assert_eq!(Offer::decode(&text), Some(offer));
    }

    #[test]
    fn a_code_that_is_not_an_offer_is_refused() {
        let secret = URL_SAFE_NO_PAD.encode([1u8; 32]);
        for text in [
            String::new(),
            "https://example.com".into(),
            "vibedeck-link:".into(),
            format!("vibedeck-link:2;192.168.0.5;47321;{secret}"),
            format!("vibedeck-link:1;;47321;{secret}"),
            format!("vibedeck-link:1;not-an-address;47321;{secret}"),
            format!("vibedeck-link:1;192.168.0.5;0;{secret}"),
            format!("vibedeck-link:1;192.168.0.5;70000;{secret}"),
            format!("vibedeck-link:1;192.168.0.5;47321;{}", URL_SAFE_NO_PAD.encode([1u8; 16])),
            format!("vibedeck-link:1;192.168.0.5;47321;{secret};extra"),
            format!("vibedeck-link:1;1.1.1.1,1.1.1.2,1.1.1.3,1.1.1.4,1.1.1.5;47321;{secret}"),
            "x".repeat(400),
        ] {
            assert_eq!(Offer::decode(&text), None, "{text:?}");
        }
    }
}
