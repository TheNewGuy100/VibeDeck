//! The controller side of a connection. Blocking, one connection, no thread of its own: the caller decides when
//! to read. Used by the tests now and by the command line controller of the lab next.

use super::protocol::{decode_outgoing, encode_hello, encode_ping, encode_request, Command, Outgoing};
use super::session::{Channel, Handshake, Identity, LinkError, PublicKey, Secret, MAX_FRAME_BYTES};
use super::wire::{read_frame, write_frame, WireError, MODE_PAIR, MODE_RECONNECT};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub struct Client {
    stream: TcpStream,
    channel: Channel,
    next_id: u64,
    next_seq: u64,
}

impl Client {
    /// Pairs with a host that has a window open. Returns once the host's owner has said yes.
    /// `device_name` is what this device calls itself; the host lists it as "<name> VibeDeck".
    pub fn pair(addr: SocketAddr, identity: &Identity, secret: &Secret, device_name: &str, timeout: Duration) -> Result<(Client, PublicKey), LinkError> {
        let handshake = Handshake::pairing(identity, secret, true)?;
        let (mut client, host_key) = Self::connect(addr, MODE_PAIR, handshake, timeout)?;
        client.send(&encode_hello(device_name))?;
        // The host answers with an acceptance once its owner confirmed; a refusal is a closed connection.
        match client.next_message()? {
            Outgoing::Response { accepted: true, .. } => Ok((client, host_key)),
            _ => Err(LinkError::Handshake),
        }
    }

    pub fn reconnect(addr: SocketAddr, identity: &Identity, timeout: Duration) -> Result<(Client, PublicKey), LinkError> {
        Self::connect(addr, MODE_RECONNECT, Handshake::reconnect(identity, true)?, timeout)
    }

    fn connect(addr: SocketAddr, mode: u8, mut handshake: Handshake, timeout: Duration) -> Result<(Client, PublicKey), LinkError> {
        let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|_| LinkError::Io)?;
        stream.set_read_timeout(Some(timeout)).and_then(|_| stream.set_write_timeout(Some(timeout))).map_err(|_| LinkError::Io)?;
        let _ = stream.set_nodelay(true);
        stream.write_all(&[mode]).map_err(|_| LinkError::Io)?;
        write_frame(&mut stream, &handshake.write()?).map_err(|_| LinkError::Io)?;
        handshake.read(&read_frame(&mut stream, 512).map_err(|_| LinkError::Handshake)?)?;
        write_frame(&mut stream, &handshake.write()?).map_err(|_| LinkError::Io)?;
        let (channel, host_key) = handshake.finish()?;
        Ok((Client { stream, channel, next_id: 1, next_seq: 1 }, host_key))
    }

    fn send(&mut self, message: &[u8]) -> Result<(), LinkError> {
        let frame = self.channel.seal(message)?;
        write_frame(&mut self.stream, &frame).map_err(|_| LinkError::Io)
    }

    /// The next message from the host, whatever it is (a state, an answer, a pong).
    pub fn next_message(&mut self) -> Result<Outgoing, LinkError> {
        let frame = read_frame(&mut self.stream, MAX_FRAME_BYTES).map_err(|e| match e {
            WireError::Closed => LinkError::Closed,
            _ => LinkError::Io,
        })?;
        let message = self.channel.open(&frame)?;
        decode_outgoing(&message).ok_or(LinkError::Frame)
    }

    /// Sends a command and waits for its answer; states that arrive meanwhile are skipped.
    pub fn request(&mut self, command: &Command) -> Result<Outgoing, LinkError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&encode_request(id, command))?;
        loop {
            match self.next_message()? {
                answer @ Outgoing::Response { id: answered, .. } if answered == id => return Ok(answer),
                _ => {}
            }
        }
    }

    pub fn ping(&mut self) -> Result<(), LinkError> {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.send(&encode_ping(seq))?;
        loop {
            if let Outgoing::Pong { seq: answered } = self.next_message()? {
                if answered == seq {
                    return Ok(());
                }
            }
        }
    }

    /// Sends bytes as they are, sealed: for the tests that play the part of a misbehaving controller.
    #[cfg(test)]
    pub fn send_raw(&mut self, message: &[u8]) -> Result<(), LinkError> {
        self.send(message)
    }
}
