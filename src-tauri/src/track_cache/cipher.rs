//! Block-wise authenticated encryption for cached tracks (D-019).
//!
//! A cached track is a small header followed by fixed-size blocks, each sealed on its own with
//! AES-256-GCM. Sealing per block is what lets the player seek into the file by decrypting only the
//! block it needs, and lets an interrupted download resume at the last whole block.
//!
//! Layout: `magic(4) | nonce_prefix(4) | plain_len(8, LE) | block 0 | block 1 | ...`, where every
//! block is `BLOCK` plaintext bytes (the last one may be shorter) plus a 16-byte tag. The nonce is
//! the file's random prefix and the block index, so no two blocks of one file share a nonce, and the
//! track's own key (see [`derive_key`]) keeps files apart. The plain length is authenticated as
//! additional data, so a file cut at a block boundary cannot pass as a shorter, complete one.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit, OsRng, Payload};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::{Aes256Gcm, Key, Nonce};
use sha2::{Digest, Sha256};

/// Plaintext bytes per block. A seek decrypts at most one block.
pub const BLOCK: usize = 64 * 1024;
const TAG: usize = 16;
const MAGIC: &[u8; 4] = b"VDC1";
/// Header size in bytes.
pub const HEADER: u64 = 16;

pub type TrackKey = [u8; 32];

/// The key of one cached file, derived from the master key and what the file holds, so a leaked
/// file key reveals nothing about other tracks.
pub fn derive_key(master: &[u8], video_id: &str, itag: u32) -> TrackKey {
    let mut hasher = Sha256::new();
    hasher.update(b"vibedeck-track-cache-v1");
    hasher.update((master.len() as u32).to_le_bytes());
    hasher.update(master);
    hasher.update((video_id.len() as u32).to_le_bytes());
    hasher.update(video_id.as_bytes());
    hasher.update(itag.to_le_bytes());
    hasher.finalize().into()
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn block_count(plain_len: u64) -> u64 {
    plain_len.div_ceil(BLOCK as u64)
}

/// The exact size the finished file must have for `plain_len` bytes of audio.
pub fn encrypted_len(plain_len: u64) -> u64 {
    HEADER + plain_len + block_count(plain_len) * TAG as u64
}

fn nonce_for(prefix: [u8; 4], index: u64) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(&prefix);
    nonce[4..].copy_from_slice(&index.to_be_bytes());
    nonce
}

fn cipher_for(key: &TrackKey) -> Aes256Gcm {
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key))
}

fn read_header(file: &mut File) -> io::Result<([u8; 4], u64)> {
    let mut header = [0u8; HEADER as usize];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut header)?;
    if &header[..4] != MAGIC {
        return Err(invalid("track_cache_bad_magic"));
    }
    let mut prefix = [0u8; 4];
    prefix.copy_from_slice(&header[4..8]);
    let mut len = [0u8; 8];
    len.copy_from_slice(&header[8..16]);
    Ok((prefix, u64::from_le_bytes(len)))
}

/// Writes a track in order. Bytes are pushed as they arrive; whole blocks are sealed and written,
/// the tail waits in memory until [`BlockWriter::finish`].
pub struct BlockWriter {
    file: File,
    cipher: Aes256Gcm,
    prefix: [u8; 4],
    plain_len: u64,
    next_block: u64,
    pending: Vec<u8>,
}

impl BlockWriter {
    /// Starts a new file of `plain_len` audio bytes, replacing whatever is at `path`.
    pub fn create(path: &Path, key: &TrackKey, plain_len: u64) -> io::Result<Self> {
        let mut prefix = [0u8; 4];
        OsRng.fill_bytes(&mut prefix);
        let mut file = OpenOptions::new().create(true).truncate(true).read(true).write(true).open(path)?;
        let mut header = Vec::with_capacity(HEADER as usize);
        header.extend_from_slice(MAGIC);
        header.extend_from_slice(&prefix);
        header.extend_from_slice(&plain_len.to_le_bytes());
        file.write_all(&header)?;
        Ok(Self { file, cipher: cipher_for(key), prefix, plain_len, next_block: 0, pending: Vec::with_capacity(BLOCK) })
    }

    /// Picks up a partial file where the last whole block ended. A file that does not belong to this
    /// track (other length, other key, torn header) is an error, and the caller starts over.
    pub fn resume(path: &Path, key: &TrackKey, plain_len: u64) -> io::Result<Self> {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        let (prefix, stored_len) = read_header(&mut file)?;
        if stored_len != plain_len {
            return Err(invalid("track_cache_length_changed"));
        }
        let on_disk = file.metadata()?.len().saturating_sub(HEADER);
        let mut whole = (on_disk / (BLOCK + TAG) as u64).min(block_count(plain_len));
        // The final block is shorter; it counts as whole only when the file holds all of it.
        if on_disk == encrypted_len(plain_len) - HEADER {
            whole = block_count(plain_len);
        }
        let mut writer = Self { file, cipher: cipher_for(key), prefix, plain_len, next_block: whole, pending: Vec::new() };
        let end = HEADER + whole * (BLOCK + TAG) as u64;
        let end = end.min(encrypted_len(plain_len));
        writer.file.set_len(end)?;
        writer.file.seek(SeekFrom::Start(end))?;
        // The last block already on disk must still open with this key, or the file is not ours.
        if whole > 0 {
            let mut reader = BlockReader::open_unchecked(path, key)?;
            reader.read_block(whole - 1)?;
        }
        writer.file.seek(SeekFrom::Start(end))?;
        Ok(writer)
    }

    /// Audio bytes safely on disk (whole blocks only): where a resume would continue from.
    pub fn durable(&self) -> u64 {
        (self.next_block * BLOCK as u64).min(self.plain_len)
    }

    /// Total audio bytes accepted so far, written or waiting for their block to fill.
    pub fn accepted(&self) -> u64 {
        self.durable() + self.pending.len() as u64
    }

    pub fn push(&mut self, mut data: &[u8]) -> io::Result<()> {
        if self.accepted() + data.len() as u64 > self.plain_len {
            return Err(invalid("track_cache_overrun"));
        }
        while !data.is_empty() {
            let room = BLOCK - self.pending.len();
            let take = room.min(data.len());
            self.pending.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.pending.len() == BLOCK {
                self.seal_pending()?;
            }
        }
        Ok(())
    }

    fn seal_pending(&mut self) -> io::Result<()> {
        let nonce = nonce_for(self.prefix, self.next_block);
        let sealed = self
            .cipher
            .encrypt(Nonce::from_slice(&nonce), Payload { msg: &self.pending, aad: &self.plain_len.to_le_bytes() })
            .map_err(|_| invalid("track_cache_seal_failed"))?;
        self.file.write_all(&sealed)?;
        self.pending.clear();
        self.next_block += 1;
        Ok(())
    }

    /// Seals the tail and syncs. Fails unless exactly `plain_len` bytes were pushed.
    pub fn finish(mut self) -> io::Result<()> {
        if self.accepted() != self.plain_len {
            return Err(invalid("track_cache_incomplete"));
        }
        if !self.pending.is_empty() {
            self.seal_pending()?;
        }
        self.file.sync_all()
    }

    /// Writes out what is whole and syncs, so a pause or a crash loses at most one block of progress.
    pub fn checkpoint(&mut self) -> io::Result<()> {
        self.file.sync_data()
    }
}

/// Reads a finished file as plain audio, decrypting one block at a time. It is `Read + Seek`, so the
/// decoder uses it like any file.
pub struct BlockReader {
    file: File,
    cipher: Aes256Gcm,
    prefix: [u8; 4],
    plain_len: u64,
    position: u64,
    cached: Option<(u64, Vec<u8>)>,
}

impl BlockReader {
    /// Opens a **complete** file: one whose size is exactly what its header promises.
    pub fn open(path: &Path, key: &TrackKey) -> io::Result<Self> {
        let reader = Self::open_unchecked(path, key)?;
        if reader.file.metadata()?.len() != encrypted_len(reader.plain_len) {
            return Err(invalid("track_cache_not_complete"));
        }
        Ok(reader)
    }

    fn open_unchecked(path: &Path, key: &TrackKey) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let (prefix, plain_len) = read_header(&mut file)?;
        Ok(Self { file, cipher: cipher_for(key), prefix, plain_len, position: 0, cached: None })
    }

    pub fn len(&self) -> u64 {
        self.plain_len
    }

    pub fn is_empty(&self) -> bool {
        self.plain_len == 0
    }

    fn read_block(&mut self, index: u64) -> io::Result<&[u8]> {
        if self.cached.as_ref().map(|(i, _)| *i) != Some(index) {
            let start = index * BLOCK as u64;
            let plain = (self.plain_len - start).min(BLOCK as u64) as usize;
            let mut sealed = vec![0u8; plain + TAG];
            self.file.seek(SeekFrom::Start(HEADER + index * (BLOCK + TAG) as u64))?;
            self.file.read_exact(&mut sealed)?;
            let nonce = nonce_for(self.prefix, index);
            let opened = self
                .cipher
                .decrypt(Nonce::from_slice(&nonce), Payload { msg: &sealed, aad: &self.plain_len.to_le_bytes() })
                .map_err(|_| invalid("track_cache_block_rejected"))?;
            self.cached = Some((index, opened));
        }
        Ok(&self.cached.as_ref().expect("block was just loaded").1)
    }
}

impl Read for BlockReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.plain_len || out.is_empty() {
            return Ok(0);
        }
        let index = self.position / BLOCK as u64;
        let offset = (self.position % BLOCK as u64) as usize;
        let block = self.read_block(index)?;
        let n = (block.len() - offset).min(out.len());
        out[..n].copy_from_slice(&block[offset..offset + n]);
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for BlockReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(n) => self.plain_len as i128 + n as i128,
            SeekFrom::Current(n) => self.position as i128 + n as i128,
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"));
        }
        self.position = (target as u64).min(self.plain_len);
        Ok(self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vibedeck-cipher-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        dir
    }

    fn audio(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 % 251) as u8).collect()
    }

    fn write_all(path: &Path, key: &TrackKey, data: &[u8], chunk: usize) {
        let mut writer = BlockWriter::create(path, key, data.len() as u64).unwrap();
        for piece in data.chunks(chunk) {
            writer.push(piece).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn round_trips_across_block_boundaries() {
        let key = derive_key(b"master", "abc", 140);
        for len in [0usize, 1, BLOCK - 1, BLOCK, BLOCK + 1, BLOCK * 3 + 17] {
            let path = scratch(&format!("rt-{len}"));
            let data = audio(len);
            write_all(&path, &key, &data, 7919);
            assert_eq!(std::fs::metadata(&path).unwrap().len(), encrypted_len(len as u64));
            let mut out = Vec::new();
            BlockReader::open(&path, &key).unwrap().read_to_end(&mut out).unwrap();
            assert_eq!(out, data, "length {len}");
            let _ = std::fs::remove_file(&path);
        }
    }

    #[test]
    fn seeks_decrypt_only_what_is_asked() {
        let key = derive_key(b"master", "abc", 140);
        let path = scratch("seek");
        let data = audio(BLOCK * 3 + 100);
        write_all(&path, &key, &data, BLOCK);
        let mut reader = BlockReader::open(&path, &key).unwrap();
        reader.seek(SeekFrom::Start(BLOCK as u64 * 2 - 5)).unwrap();
        let mut got = vec![0u8; 20];
        reader.read_exact(&mut got).unwrap();
        assert_eq!(got, data[BLOCK * 2 - 5..BLOCK * 2 + 15]);
        assert_eq!(reader.seek(SeekFrom::End(-10)).unwrap(), data.len() as u64 - 10);
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, data[data.len() - 10..]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_tampered_or_foreign_file_is_rejected() {
        let key = derive_key(b"master", "abc", 140);
        let path = scratch("tamper");
        let data = audio(BLOCK + 50);
        write_all(&path, &key, &data, 4096);
        let other = derive_key(b"master", "other", 140);
        let mut wrong = Vec::new();
        assert!(BlockReader::open(&path, &other).unwrap().read_to_end(&mut wrong).is_err());
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[HEADER as usize + 10] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        let mut out = Vec::new();
        assert!(BlockReader::open(&path, &key).unwrap().read_to_end(&mut out).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_cut_file_is_not_complete() {
        let key = derive_key(b"master", "abc", 140);
        let path = scratch("cut");
        write_all(&path, &key, &audio(BLOCK * 2 + 9), BLOCK);
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(HEADER + (BLOCK + TAG) as u64).unwrap();
        assert!(BlockReader::open(&path, &key).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_partial_file_resumes_at_the_last_whole_block() {
        let key = derive_key(b"master", "abc", 140);
        let path = scratch("resume");
        let data = audio(BLOCK * 3 + 321);
        let mut writer = BlockWriter::create(&path, &key, data.len() as u64).unwrap();
        writer.push(&data[..BLOCK * 2 + 1000]).unwrap();
        assert_eq!(writer.durable(), BLOCK as u64 * 2);
        writer.checkpoint().unwrap();
        drop(writer);

        let mut writer = BlockWriter::resume(&path, &key, data.len() as u64).unwrap();
        assert_eq!(writer.durable(), BLOCK as u64 * 2);
        writer.push(&data[BLOCK * 2..]).unwrap();
        writer.finish().unwrap();
        let mut out = Vec::new();
        BlockReader::open(&path, &key).unwrap().read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resume_refuses_a_file_that_is_not_this_one() {
        let key = derive_key(b"master", "abc", 140);
        let path = scratch("resume-refuse");
        let data = audio(BLOCK * 2);
        let mut writer = BlockWriter::create(&path, &key, data.len() as u64).unwrap();
        writer.push(&data[..BLOCK]).unwrap();
        drop(writer);
        assert!(BlockWriter::resume(&path, &key, data.len() as u64 + 1).is_err(), "other length");
        assert!(BlockWriter::resume(&path, &derive_key(b"master", "zzz", 140), data.len() as u64).is_err(), "other key");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn writing_more_or_less_than_promised_fails() {
        let key = derive_key(b"master", "abc", 140);
        let path = scratch("overrun");
        let mut writer = BlockWriter::create(&path, &key, 10).unwrap();
        assert!(writer.push(&[0; 11]).is_err());
        writer.push(&[0; 4]).unwrap();
        assert!(writer.finish().is_err());
        let _ = std::fs::remove_file(&path);
    }
}
