//! The Noise handshakes and the encrypted channel (docs/device-link.md, "Pareamento e canal seguro").
//!
//! Two handshakes, both with the controller as initiator and the host as responder:
//! - pairing, `XXpsk3`: the one-time secret the QR code carried is mixed in at the last message, so a device
//!   that did not scan the code cannot finish it; afterwards each side knows the other's static key;
//! - reconnecting, `XX` without a secret: the keys are exchanged again and the host checks the controller's
//!   against the devices it paired (`trust`), so nothing but a paired key gets through.
//!
//! The version of the protocol is in the prologue: two versions never get to share a channel.
//! The channel closes for good on the first frame that does not open (tampered, replayed, out of order).

use super::protocol::{MAX_MESSAGE_BYTES, VERSION};
use snow::{params::NoiseParams, Builder, HandshakeState, TransportState};

const PAIRING_PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
const RECONNECT_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
/// The tag of the cipher is 16 bytes.
const TAG_BYTES: usize = 16;
/// The largest frame on the wire: a message and its tag.
pub const MAX_FRAME_BYTES: usize = MAX_MESSAGE_BYTES + TAG_BYTES;
/// Handshake messages are small (a few keys); anything bigger is not one.
const MAX_HANDSHAKE_BYTES: usize = 512;

pub type PublicKey = [u8; 32];
pub type Secret = [u8; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    /// The handshake failed: wrong secret, wrong order, garbage. Close the connection, say nothing.
    Handshake,
    /// A frame that does not open, or does not fit.
    Frame,
    /// The connection itself failed or timed out.
    Io,
    /// The channel was closed by an earlier error.
    Closed,
    /// The secret was right and the host closed the connection after: its owner said no, or did not answer in time.
    Declined,
}

/// The static key of this device. The private half never leaves the device; keeping it is for the caller
/// (the platform's protected storage), this type only holds it while the app runs.
#[derive(Clone)]
pub struct Identity {
    private: Vec<u8>,
    pub public: PublicKey,
}

impl Identity {
    pub fn generate() -> Result<Self, LinkError> {
        let keys = builder(RECONNECT_PATTERN)?.generate_keypair().map_err(|_| LinkError::Handshake)?;
        Self::from_private(&keys.private)
    }

    pub fn from_private(private: &[u8]) -> Result<Self, LinkError> {
        let public = public_from_private(private)?;
        Ok(Identity { private: private.to_vec(), public })
    }

    pub fn private_bytes(&self) -> &[u8] {
        &self.private
    }
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the private half, not even in a log.
        write!(f, "Identity({})", short(&self.public))
    }
}

/// A short name for a key, for the host to show and for logs. Not a secret, not an identity by itself.
pub fn short(key: &PublicKey) -> String {
    key[..4].iter().map(|b| format!("{b:02x}")).collect()
}

fn public_from_private(private: &[u8]) -> Result<PublicKey, LinkError> {
    // X25519: the public key is the base point times the private key; snow does not expose it alone, so a
    // handshake's first message (which starts with an ephemeral key) cannot be used. Derive it with the same
    // curve through a full local handshake against ourselves and read the key the peer saw.
    let mut a = start(RECONNECT_PATTERN, private, None, true)?;
    let mut b = start(RECONNECT_PATTERN, private, None, false)?;
    let mut wire = [0u8; MAX_HANDSHAKE_BYTES];
    let mut sink = [0u8; MAX_HANDSHAKE_BYTES];
    let n = a.write_message(&[], &mut wire).map_err(|_| LinkError::Handshake)?;
    b.read_message(&wire[..n], &mut sink).map_err(|_| LinkError::Handshake)?;
    let n = b.write_message(&[], &mut wire).map_err(|_| LinkError::Handshake)?;
    a.read_message(&wire[..n], &mut sink).map_err(|_| LinkError::Handshake)?;
    let remote = a.get_remote_static().ok_or(LinkError::Handshake)?;
    <PublicKey>::try_from(remote).map_err(|_| LinkError::Handshake)
}

fn params(pattern: &str) -> Result<NoiseParams, LinkError> {
    pattern.parse().map_err(|_| LinkError::Handshake)
}

fn builder(pattern: &str) -> Result<Builder<'static>, LinkError> {
    Ok(Builder::new(params(pattern)?))
}

fn prologue() -> Vec<u8> {
    let mut bytes = b"vibedeck-device-link".to_vec();
    bytes.extend_from_slice(&VERSION.to_be_bytes());
    bytes
}

fn start(pattern: &str, private: &[u8], secret: Option<&Secret>, initiator: bool) -> Result<HandshakeState, LinkError> {
    let mut b = builder(pattern)?.local_private_key(private).map_err(|_| LinkError::Handshake)?;
    let prologue = prologue();
    b = b.prologue(&prologue).map_err(|_| LinkError::Handshake)?;
    if let Some(secret) = secret {
        b = b.psk(3, secret).map_err(|_| LinkError::Handshake)?;
    }
    if initiator { b.build_initiator() } else { b.build_responder() }.map_err(|_| LinkError::Handshake)
}

/// One handshake in progress. The three messages go: controller writes, host reads and writes, controller reads
/// and writes, host reads. `write` and `read` alternate; any error ends it.
pub struct Handshake {
    state: HandshakeState,
}

impl Handshake {
    /// Pairing, with the secret the QR code carried.
    pub fn pairing(identity: &Identity, secret: &Secret, initiator: bool) -> Result<Self, LinkError> {
        Ok(Handshake { state: start(PAIRING_PATTERN, &identity.private, Some(secret), initiator)? })
    }

    /// A connection between devices that already paired.
    pub fn reconnect(identity: &Identity, initiator: bool) -> Result<Self, LinkError> {
        Ok(Handshake { state: start(RECONNECT_PATTERN, &identity.private, None, initiator)? })
    }

    pub fn write(&mut self) -> Result<Vec<u8>, LinkError> {
        let mut wire = [0u8; MAX_HANDSHAKE_BYTES];
        let n = self.state.write_message(&[], &mut wire).map_err(|_| LinkError::Handshake)?;
        Ok(wire[..n].to_vec())
    }

    pub fn read(&mut self, message: &[u8]) -> Result<(), LinkError> {
        if message.len() > MAX_HANDSHAKE_BYTES {
            return Err(LinkError::Handshake);
        }
        let mut sink = [0u8; MAX_HANDSHAKE_BYTES];
        self.state.read_message(message, &mut sink).map_err(|_| LinkError::Handshake)?;
        Ok(())
    }

    pub fn is_finished(&self) -> bool {
        self.state.is_handshake_finished()
    }

    /// Ends the handshake: the channel, and the static key the other side proved to hold.
    pub fn finish(self) -> Result<(Channel, PublicKey), LinkError> {
        if !self.state.is_handshake_finished() {
            return Err(LinkError::Handshake);
        }
        let remote = self.state.get_remote_static().and_then(|key| <PublicKey>::try_from(key).ok()).ok_or(LinkError::Handshake)?;
        let transport = self.state.into_transport_mode().map_err(|_| LinkError::Handshake)?;
        Ok((Channel { transport, closed: false }, remote))
    }
}

/// The encrypted channel. Frames are numbered by the cipher: one that is repeated, dropped in between or changed
/// does not open, and then the channel is closed for good.
pub struct Channel {
    transport: TransportState,
    closed: bool,
}

impl Channel {
    pub fn seal(&mut self, message: &[u8]) -> Result<Vec<u8>, LinkError> {
        if self.closed {
            return Err(LinkError::Closed);
        }
        if message.len() > MAX_MESSAGE_BYTES {
            return Err(LinkError::Frame);
        }
        let mut frame = vec![0u8; message.len() + TAG_BYTES];
        match self.transport.write_message(message, &mut frame) {
            Ok(n) => {
                frame.truncate(n);
                Ok(frame)
            }
            Err(_) => Err(self.close(LinkError::Frame)),
        }
    }

    pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, LinkError> {
        if self.closed {
            return Err(LinkError::Closed);
        }
        if frame.len() > MAX_FRAME_BYTES || frame.len() < TAG_BYTES {
            return Err(self.close(LinkError::Frame));
        }
        let mut message = vec![0u8; frame.len()];
        match self.transport.read_message(frame, &mut message) {
            Ok(n) => {
                message.truncate(n);
                Ok(message)
            }
            Err(_) => Err(self.close(LinkError::Frame)),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn close(&mut self, error: LinkError) -> LinkError {
        self.closed = true;
        error
    }
}

/// A fresh random secret of 128 bits or more (the QR code carries it), from the operating system.
pub fn random_secret() -> Result<Secret, LinkError> {
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| LinkError::Handshake)?;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the three messages between two handshakes. Returns the first error from either side.
    fn run(controller: &mut Handshake, host: &mut Handshake) -> Result<(), LinkError> {
        let m1 = controller.write()?;
        host.read(&m1)?;
        let m2 = host.write()?;
        controller.read(&m2)?;
        let m3 = controller.write()?;
        host.read(&m3)
    }

    fn paired(secret: &Secret) -> (Identity, Identity, Channel, Channel) {
        let (controller_id, host_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let mut controller = Handshake::pairing(&controller_id, secret, true).unwrap();
        let mut host = Handshake::pairing(&host_id, secret, false).unwrap();
        run(&mut controller, &mut host).unwrap();
        let (c, seen_host) = controller.finish().unwrap();
        let (h, seen_controller) = host.finish().unwrap();
        assert_eq!(seen_host, host_id.public);
        assert_eq!(seen_controller, controller_id.public);
        (controller_id, host_id, c, h)
    }

    #[test]
    fn pairing_with_the_same_secret_exchanges_keys_and_carries_data() {
        let (_, _, mut controller, mut host) = paired(&random_secret().unwrap());
        let frame = controller.seal(b"hello").unwrap();
        assert_eq!(host.open(&frame).unwrap(), b"hello");
        let frame = host.seal(b"back").unwrap();
        assert_eq!(controller.open(&frame).unwrap(), b"back");
    }

    #[test]
    fn a_wrong_secret_never_finishes_the_handshake() {
        let (a, b) = (random_secret().unwrap(), random_secret().unwrap());
        assert_ne!(a, b);
        let mut controller = Handshake::pairing(&Identity::generate().unwrap(), &a, true).unwrap();
        let mut host = Handshake::pairing(&Identity::generate().unwrap(), &b, false).unwrap();
        assert_eq!(run(&mut controller, &mut host), Err(LinkError::Handshake));
        assert!(host.finish().is_err());
    }

    #[test]
    fn pairing_and_reconnecting_do_not_mix() {
        let secret = random_secret().unwrap();
        let mut controller = Handshake::pairing(&Identity::generate().unwrap(), &secret, true).unwrap();
        let mut host = Handshake::reconnect(&Identity::generate().unwrap(), false).unwrap();
        assert!(run(&mut controller, &mut host).is_err());
    }

    #[test]
    fn garbage_in_a_handshake_is_an_error_not_a_panic() {
        let host = || Handshake::reconnect(&Identity::generate().unwrap(), false).unwrap();
        for bytes in [&[][..], &[0u8; 3][..], &[7u8; 600][..]] {
            assert_eq!(host().read(bytes), Err(LinkError::Handshake));
        }
        // Any 32 bytes are a fair first message (an ephemeral key); the handshake then cannot go on.
        let mut h = host();
        assert!(h.read(&[0xffu8; 32]).is_ok());
        h.write().unwrap();
        assert_eq!(h.read(&[0xffu8; 64]), Err(LinkError::Handshake));
        assert!(h.finish().is_err());
        // And a handshake that is not finished gives no channel.
        let unfinished = Handshake::reconnect(&Identity::generate().unwrap(), true).unwrap();
        assert!(unfinished.finish().is_err());
    }

    #[test]
    fn reconnecting_shows_the_key_the_host_will_check() {
        let (controller_id, host_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let mut controller = Handshake::reconnect(&controller_id, true).unwrap();
        let mut host = Handshake::reconnect(&host_id, false).unwrap();
        run(&mut controller, &mut host).unwrap();
        let (_, seen_controller) = host.finish().unwrap();
        assert_eq!(seen_controller, controller_id.public);
    }

    #[test]
    fn an_identity_kept_and_loaded_again_is_the_same_key() {
        let first = Identity::generate().unwrap();
        let again = Identity::from_private(first.private_bytes()).unwrap();
        assert_eq!(first.public, again.public);
        assert!(format!("{first:?}").len() < 30, "the debug form must not show the key");
    }

    #[test]
    fn a_replayed_frame_does_not_open_and_closes_the_channel() {
        let (_, _, mut controller, mut host) = paired(&random_secret().unwrap());
        let frame = controller.seal(b"next").unwrap();
        assert!(host.open(&frame).is_ok());
        assert_eq!(host.open(&frame), Err(LinkError::Frame));
        assert!(host.is_closed());
        // Nothing opens afterwards, not even a good frame.
        let good = controller.seal(b"again").unwrap();
        assert_eq!(host.open(&good), Err(LinkError::Closed));
    }

    #[test]
    fn a_frame_that_skips_one_or_changes_a_byte_closes_the_channel() {
        let (_, _, mut controller, mut host) = paired(&random_secret().unwrap());
        let first = controller.seal(b"one").unwrap();
        let second = controller.seal(b"two").unwrap();
        // Out of order: the second before the first.
        assert_eq!(host.open(&second), Err(LinkError::Frame));
        assert!(host.is_closed());
        let _ = first;

        let (_, _, mut controller, mut host) = paired(&random_secret().unwrap());
        let mut frame = controller.seal(b"volume").unwrap();
        frame[0] ^= 1;
        assert_eq!(host.open(&frame), Err(LinkError::Frame));
        assert!(host.is_closed());
    }

    #[test]
    fn frames_of_the_wrong_size_close_the_channel() {
        let (_, _, mut controller, mut host) = paired(&random_secret().unwrap());
        assert_eq!(host.open(&[1, 2, 3]), Err(LinkError::Frame));
        assert!(host.is_closed());
        assert_eq!(controller.seal(&vec![0u8; MAX_MESSAGE_BYTES + 1]), Err(LinkError::Frame));
        // A message of the largest size still goes through.
        let (_, _, mut controller, mut host) = paired(&random_secret().unwrap());
        let frame = controller.seal(&vec![9u8; MAX_MESSAGE_BYTES]).unwrap();
        assert_eq!(frame.len(), MAX_FRAME_BYTES);
        assert_eq!(host.open(&frame).unwrap().len(), MAX_MESSAGE_BYTES);
        assert_eq!(host.open(&vec![0u8; MAX_FRAME_BYTES + 1]), Err(LinkError::Frame));
    }

    #[test]
    fn secrets_are_not_repeated() {
        let secrets: Vec<Secret> = (0..64).map(|_| random_secret().unwrap()).collect();
        for (i, a) in secrets.iter().enumerate() {
            assert_ne!(a, &[0u8; 32]);
            assert!(secrets[i + 1..].iter().all(|b| a != b));
        }
    }
}
