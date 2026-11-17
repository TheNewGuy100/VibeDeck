//! Serving a cached track to the player as if it came from the network (D-019).
//!
//! The player asks for byte ranges of the MP4. A cached file holds the same bytes, so the cache
//! answers the same ranges and the rest of the player (index, seek, pacing) does not know the
//! difference. One thing differs: a network response is a UMP envelope the engine unwraps, while the
//! cache hands over the plain media bytes, which the engine takes through its media-receiver entry
//! (`play_media_receiver`). The envelope carries stream headers the engine needs and a file has no
//! reason to invent. What the file must tell is where the segment index (`sidx`) sits, which the
//! network path learns from the format description.

use std::io::{self, Read, Seek, SeekFrom};

/// The same ceiling the network path applies to the header (init + index).
const MAX_HEADER_END: u64 = 4 * 1024 * 1024;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Bytes `start..=end` of the plain audio.
pub fn read_range<R: Read + Seek>(source: &mut R, start: u64, end: u64) -> io::Result<Vec<u8>> {
    if end < start {
        return Err(invalid("track_cache_range_invalid"));
    }
    let mut bytes = vec![0u8; (end - start + 1) as usize];
    source.seek(SeekFrom::Start(start))?;
    source.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Where the segment index sits, as `(start, end)` with `end` inclusive: the top-level `sidx` box
/// that follows the file header (`ftyp`, `moov`). Everything up to `end` is what the player needs
/// before the first segment.
pub fn locate_index<R: Read + Seek>(source: &mut R, total: u64) -> io::Result<(u64, u64)> {
    let mut at = 0u64;
    // A handful of boxes precede the index; anything more means this is not the expected layout.
    for _ in 0..16 {
        if at + 8 > total {
            break;
        }
        let mut header = [0u8; 8];
        source.seek(SeekFrom::Start(at))?;
        source.read_exact(&mut header)?;
        let mut size = u64::from(u32::from_be_bytes([header[0], header[1], header[2], header[3]]));
        let kind = [header[4], header[5], header[6], header[7]];
        if size == 1 {
            let mut large = [0u8; 8];
            source.read_exact(&mut large)?;
            size = u64::from_be_bytes(large);
        } else if size == 0 {
            size = total - at;
        }
        if size < 8 || at + size > total {
            return Err(invalid("track_cache_box_invalid"));
        }
        if &kind == b"sidx" {
            let end = at + size - 1;
            if end > MAX_HEADER_END {
                return Err(invalid("track_cache_header_too_large"));
            }
            return Ok((at, end));
        }
        at += size;
    }
    Err(invalid("track_cache_index_not_found"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn boxed(kind: &[u8; 4], payload: usize) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&((payload + 8) as u32).to_be_bytes());
        b.extend_from_slice(kind);
        b.extend(std::iter::repeat(7u8).take(payload));
        b
    }

    #[test]
    fn reads_an_inclusive_range() {
        let mut source = Cursor::new((0u8..100).collect::<Vec<_>>());
        assert_eq!(read_range(&mut source, 10, 14).unwrap(), vec![10, 11, 12, 13, 14]);
        assert!(read_range(&mut source, 5, 4).is_err());
        assert!(read_range(&mut source, 90, 120).is_err(), "past the end");
    }

    #[test]
    fn finds_the_index_after_the_file_header() {
        let mut file = boxed(b"ftyp", 24);
        file.extend(boxed(b"moov", 900));
        let sidx_start = file.len() as u64;
        file.extend(boxed(b"sidx", 120));
        let sidx_end = file.len() as u64 - 1;
        file.extend(boxed(b"moof", 500));
        file.extend(boxed(b"mdat", 4000));
        let total = file.len() as u64;
        assert_eq!(locate_index(&mut Cursor::new(file), total).unwrap(), (sidx_start, sidx_end));
    }

    #[test]
    fn a_file_without_an_index_or_with_broken_boxes_is_refused() {
        let mut plain = boxed(b"ftyp", 24);
        plain.extend(boxed(b"moov", 100));
        let total = plain.len() as u64;
        assert!(locate_index(&mut Cursor::new(plain), total).is_err());
        let mut broken = boxed(b"ftyp", 24);
        broken[3] = 200; // claims to be larger than the file
        let total = broken.len() as u64;
        assert!(locate_index(&mut Cursor::new(broken), total).is_err());
    }
}
