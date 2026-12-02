//! Frames on a TCP stream: four bytes of length (big endian), then that many bytes. The length is checked
//! against a limit before anything is allocated, so a peer cannot make the host reserve memory by lying.

use std::io::{self, ErrorKind, Read, Write};

/// The first byte of a connection: which handshake follows.
pub const MODE_PAIR: u8 = 1;
pub const MODE_RECONNECT: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// Nothing arrived before the read timeout; the connection is fine.
    Timeout,
    Closed,
    TooLarge,
    Io,
}

fn is_timeout(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

pub fn write_frame(writer: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let length = u32::try_from(bytes.len()).map_err(|_| io::Error::from(ErrorKind::InvalidInput))?;
    let mut frame = Vec::with_capacity(4 + bytes.len());
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(bytes);
    writer.write_all(&frame)?;
    writer.flush()
}

pub fn read_frame(reader: &mut impl Read, max: usize) -> Result<Vec<u8>, WireError> {
    let mut header = [0u8; 4];
    let mut filled = 0;
    while filled < 4 {
        match reader.read(&mut header[filled..]) {
            Ok(0) => return Err(WireError::Closed),
            Ok(n) => filled += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            // A timeout between frames is only quiet; in the middle of one the peer is stalling.
            Err(e) if is_timeout(&e) => return Err(if filled == 0 { WireError::Timeout } else { WireError::Io }),
            Err(_) => return Err(WireError::Io),
        }
    }
    let length = u32::from_be_bytes(header) as usize;
    if length > max {
        return Err(WireError::TooLarge);
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).map_err(|e| if e.kind() == ErrorKind::UnexpectedEof { WireError::Closed } else { WireError::Io })?;
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_goes_through_and_a_lying_length_is_refused() {
        let mut wire = Vec::new();
        write_frame(&mut wire, b"abc").unwrap();
        assert_eq!(read_frame(&mut &wire[..], 10), Ok(b"abc".to_vec()));
        assert_eq!(read_frame(&mut &wire[..], 2), Err(WireError::TooLarge));
        // A length of four billion with nothing behind it is refused without allocating it.
        assert_eq!(read_frame(&mut &[0xff, 0xff, 0xff, 0xff][..], 100), Err(WireError::TooLarge));
        // A stream that ends early is a closed connection.
        assert_eq!(read_frame(&mut &[0, 0, 0, 5, 1][..], 100), Err(WireError::Closed));
        assert_eq!(read_frame(&mut &[0, 0][..], 100), Err(WireError::Closed));
        assert_eq!(read_frame(&mut &[][..], 100), Err(WireError::Closed));
    }
}
