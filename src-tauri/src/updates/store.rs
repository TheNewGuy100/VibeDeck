//! The `updates` folder and the rules for what may live in it. At rest it holds at most one verified
//! installer and the record that describes it. Everything here works on that one folder and needs no
//! network; the signature check comes from outside (`Verify`), so the rules can be tested.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use semver::Version;
use serde::{Deserialize, Serialize};

const RECORD: &str = "pending.json";
const RECORD_TEMP: &str = "pending.json.tmp";
const PART_SUFFIX: &str = ".part";
/// Nothing we publish comes close; a bigger download is refused.
pub const MAX_BYTES: u64 = 512 << 20;

/// What a channel announces (`beta.json`, `stable.json`).
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    /// Versions withdrawn after being announced: a downloaded one is thrown away.
    #[serde(default)]
    pub blocked: Vec<String>,
    pub platforms: BTreeMap<String, Asset>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Asset {
    pub url: String,
    pub size: u64,
    /// The `.sig` that `tauri signer sign` writes.
    pub signature: String,
}

/// The installer that is ready. It is a claim, not a proof: the file is verified again every time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Record {
    pub version: String,
    pub file: String,
    pub size: u64,
    pub signature: String,
    #[serde(default)]
    pub notes: String,
}

/// Whether the file at the path carries a valid signature made for this version.
pub trait Verify {
    fn verify(&self, path: &Path, signature: &str, version: &str) -> bool;
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    BadManifest,
    NoSpace,
    /// The connection or the disk failed in the middle.
    Interrupted,
    WrongSize,
    BadSignature,
}

impl Failure {
    pub fn code(&self) -> &'static str {
        match self {
            Failure::BadManifest => "bad-manifest",
            Failure::NoSpace => "no-space",
            Failure::Interrupted => "interrupted",
            Failure::WrongSize => "wrong-size",
            Failure::BadSignature => "bad-signature",
        }
    }
}

/// `a` is a later release than `b` by semantic versioning (`beta.10` after `beta.2`, `0.1.0` after
/// its betas). Anything unreadable is never newer.
pub fn newer(a: &str, b: &str) -> bool {
    matches!((Version::parse(a), Version::parse(b)), (Ok(a), Ok(b)) if a > b)
}

/// What the channel's answer asks for, given what is installed and what is already downloaded.
#[derive(Debug, PartialEq)]
pub enum Plan {
    /// Nothing newer than what runs.
    UpToDate,
    /// The downloaded installer is still the one to offer (also when the answer is older than it:
    /// a stale copy of the manifest must not erase anything; only `blocked` does).
    Keep,
    Download,
}

pub fn plan(installed: &str, pending: Option<&Record>, manifest: &Manifest) -> Plan {
    let pending = pending.filter(|record| !manifest.blocked.contains(&record.version));
    let offered = newer(&manifest.version, installed) && !manifest.blocked.contains(&manifest.version);
    match pending {
        Some(record) if !offered || !newer(&manifest.version, &record.version) => Plan::Keep,
        _ if offered => Plan::Download,
        _ => Plan::UpToDate,
    }
}

pub struct Store {
    dir: PathBuf,
    /// `exe` or `apk`.
    extension: &'static str,
}

impl Store {
    pub fn new(dir: PathBuf, extension: &'static str) -> Self {
        Self { dir, extension }
    }

    pub fn path(&self, record: &Record) -> PathBuf {
        self.dir.join(&record.file)
    }

    fn file_name(&self, version: &str) -> String {
        format!("VibeDeck-{version}.{}", self.extension)
    }

    /// The record, if it is newer than what runs and its file is whole and signed.
    fn valid_record(&self, installed: &str, verify: &dyn Verify) -> Option<Record> {
        let text = fs::read(self.dir.join(RECORD)).ok()?;
        let record: Record = serde_json::from_slice(&text).ok()?;
        // The name is rebuilt from the version, so a tampered record cannot point elsewhere.
        if !newer(&record.version, installed) || record.file != self.file_name(&record.version) {
            return None;
        }
        let path = self.path(&record);
        let size = fs::metadata(&path).ok().filter(|meta| meta.is_file())?.len();
        (size == record.size && verify.verify(&path, &record.signature, &record.version)).then_some(record)
    }

    /// Brings the folder to its resting state and says what is ready. Runs without a network.
    pub fn cleanup(&self, installed: &str, verify: &dyn Verify) -> Option<Record> {
        let record = self.valid_record(installed, verify);
        self.remove_all_but(record.as_ref());
        record
    }

    pub fn discard(&self) {
        self.remove_all_but(None);
    }

    /// Only plain files directly inside the folder are ever removed.
    fn remove_all_but(&self, keep: Option<&Record>) {
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let kept = keep.is_some_and(|record| name.to_str() == Some(record.file.as_str()) || name.to_str() == Some(RECORD));
            if !kept && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Downloads into a `.part`, verifies it, records it, and only then removes the previous one. On
    /// any failure what was ready before stays ready. `free` is the free space, if the system tells.
    pub fn download(
        &self,
        version: &str,
        notes: &str,
        asset: &Asset,
        source: &mut dyn Read,
        free: Option<u64>,
        verify: &dyn Verify,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Record, Failure> {
        // The version goes into a file name: only a well-formed one gets that far.
        if Version::parse(version).is_err() || asset.size == 0 || asset.size > MAX_BYTES {
            return Err(Failure::BadManifest);
        }
        if free.is_some_and(|free| free < asset.size.saturating_add(64 << 20)) {
            return Err(Failure::NoSpace);
        }
        fs::create_dir_all(&self.dir).map_err(|_| Failure::Interrupted)?;
        let record = Record {
            version: version.into(),
            file: self.file_name(version),
            size: asset.size,
            signature: asset.signature.clone(),
            notes: notes.into(),
        };
        let part = self.dir.join(format!("{}{PART_SUFFIX}", record.file));
        let result = self.fill(&part, &record, source, verify, progress);
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result.map(|()| {
            self.remove_all_but(Some(&record));
            record
        })
    }

    fn fill(&self, part: &Path, record: &Record, source: &mut dyn Read, verify: &dyn Verify, progress: &mut dyn FnMut(u64)) -> Result<(), Failure> {
        let written = write_capped(part, source, record.size, progress)?;
        if written != record.size {
            return Err(Failure::WrongSize);
        }
        if !verify.verify(part, &record.signature, &record.version) {
            return Err(Failure::BadSignature);
        }
        let json = serde_json::to_vec(record).map_err(|_| Failure::Interrupted)?;
        let temp = self.dir.join(RECORD_TEMP);
        fs::write(&temp, json).map_err(|_| Failure::Interrupted)?;
        fs::rename(part, self.dir.join(&record.file)).map_err(|_| Failure::Interrupted)?;
        // Last step: until the record is in place the previous one still describes the previous file.
        fs::rename(&temp, self.dir.join(RECORD)).map_err(|_| Failure::Interrupted)
    }
}

/// Writes at most `size` bytes; one more means the source is not what was announced.
fn write_capped(path: &Path, source: &mut dyn Read, size: u64, progress: &mut dyn FnMut(u64)) -> Result<u64, Failure> {
    let mut file = fs::File::create(path).map_err(|_| Failure::Interrupted)?;
    let mut buffer = vec![0u8; 128 * 1024];
    let mut written = 0u64;
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Failure::Interrupted),
        };
        written += read as u64;
        if written > size {
            return Err(Failure::WrongSize);
        }
        file.write_all(&buffer[..read]).map_err(|_| Failure::Interrupted)?;
        progress(written);
    }
    file.sync_all().map_err(|_| Failure::Interrupted)?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file is "signed" when its content is the signature followed by the version.
    struct Fake;
    impl Verify for Fake {
        fn verify(&self, path: &Path, signature: &str, version: &str) -> bool {
            fs::read_to_string(path).is_ok_and(|text| text == format!("{signature}:{version}"))
        }
    }

    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::ConnectionReset))
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vibedeck-updates-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn asset(version: &str) -> Asset {
        Asset { url: String::new(), size: format!("ok:{version}").len() as u64, signature: "ok".into() }
    }

    fn fetch(store: &Store, version: &str, body: &str, free: Option<u64>) -> Result<Record, Failure> {
        store.download(version, "", &asset(version), &mut body.as_bytes(), free, &Fake, &mut |_| {})
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn manifest(version: &str, blocked: &[&str]) -> Manifest {
        Manifest { version: version.into(), notes: String::new(), blocked: blocked.iter().map(|v| v.to_string()).collect(), platforms: BTreeMap::new() }
    }

    #[test]
    fn versions_are_compared_as_versions() {
        assert!(newer("0.1.0-beta.10", "0.1.0-beta.2"));
        assert!(newer("0.1.0", "0.1.0-rc.1"));
        assert!(!newer("0.1.0-beta.2", "0.1.0-beta.2"));
        assert!(!newer("not a version", "0.1.0"));
    }

    #[test]
    fn a_newer_download_replaces_the_older_one() {
        let dir = folder("replace");
        let store = Store::new(dir.clone(), "apk");
        fetch(&store, "0.1.0-beta.3", "ok:0.1.0-beta.3", None).unwrap();
        fetch(&store, "0.1.0-beta.4", "ok:0.1.0-beta.4", None).unwrap();
        assert_eq!(names(&dir), ["VibeDeck-0.1.0-beta.4.apk", "pending.json"]);
        assert_eq!(store.cleanup("0.1.0-beta.2", &Fake).unwrap().version, "0.1.0-beta.4");
    }

    #[test]
    fn a_failed_download_keeps_what_was_ready() {
        let dir = folder("failed");
        let store = Store::new(dir.clone(), "apk");
        fetch(&store, "0.1.0-beta.3", "ok:0.1.0-beta.3", None).unwrap();
        let next = "0.1.0-beta.4";
        assert_eq!(fetch(&store, next, "ok:", None), Err(Failure::WrongSize));
        assert_eq!(fetch(&store, next, "ok:0.1.0-beta.4 and more", None), Err(Failure::WrongSize));
        assert_eq!(fetch(&store, next, "no:0.1.0-beta.4", None), Err(Failure::BadSignature));
        assert_eq!(fetch(&store, next, "ok:0.1.0-beta.4", Some(1)), Err(Failure::NoSpace));
        let broken = store.download(next, "", &asset(next), &mut Broken, None, &Fake, &mut |_| {});
        assert_eq!(broken, Err(Failure::Interrupted));
        assert_eq!(names(&dir), ["VibeDeck-0.1.0-beta.3.apk", "pending.json"]);
        assert_eq!(store.cleanup("0.1.0-beta.2", &Fake).unwrap().version, "0.1.0-beta.3");
    }

    #[test]
    fn after_updating_the_used_installer_is_removed() {
        let dir = folder("used");
        let store = Store::new(dir.clone(), "exe");
        fetch(&store, "0.1.0-beta.3", "ok:0.1.0-beta.3", None).unwrap();
        assert!(store.cleanup("0.1.0-beta.3", &Fake).is_none());
        assert!(names(&dir).is_empty());
    }

    #[test]
    fn cleanup_removes_leftovers_and_invalid_files() {
        let dir = folder("leftovers");
        let store = Store::new(dir.clone(), "apk");
        fs::create_dir(dir.join("folder")).unwrap();
        for orphan in ["VibeDeck-0.2.0.apk.part", "VibeDeck-0.2.0.apk", "pending.json.tmp"] {
            fs::write(dir.join(orphan), "x").unwrap();
        }
        assert!(store.cleanup("0.1.0", &Fake).is_none());
        assert_eq!(names(&dir), ["folder"]);

        fetch(&store, "0.2.0", "ok:0.2.0", None).unwrap();
        fs::write(dir.join("VibeDeck-0.2.0.apk"), "ok:9.9.9").unwrap(); // same size, other content
        assert!(store.cleanup("0.1.0", &Fake).is_none());
        assert_eq!(names(&dir), ["folder"]);

        fs::write(dir.join("pending.json"), "{ broken").unwrap();
        assert!(store.cleanup("0.1.0", &Fake).is_none());
        assert_eq!(names(&dir), ["folder"]);
    }

    #[test]
    fn a_record_cannot_point_outside_the_folder() {
        let dir = folder("outside");
        let store = Store::new(dir.join("updates"), "apk");
        fs::create_dir_all(dir.join("updates")).unwrap();
        fs::write(dir.join("other"), "ok:0.2.0").unwrap();
        let record = Record { version: "0.2.0".into(), file: "../other".into(), size: 8, signature: "ok".into(), notes: String::new() };
        fs::write(dir.join("updates/pending.json"), serde_json::to_vec(&record).unwrap()).unwrap();
        assert!(store.cleanup("0.1.0", &Fake).is_none());
        assert!(dir.join("other").exists());
    }

    #[test]
    fn the_plan_follows_the_channel_without_trusting_a_stale_answer() {
        let ready = Record { version: "0.1.0-beta.3".into(), file: String::new(), size: 0, signature: String::new(), notes: String::new() };
        let installed = "0.1.0-beta.2";
        assert_eq!(plan(installed, None, &manifest("0.1.0-beta.2", &[])), Plan::UpToDate);
        assert_eq!(plan(installed, None, &manifest("0.1.0-beta.3", &[])), Plan::Download);
        assert_eq!(plan(installed, Some(&ready), &manifest("0.1.0-beta.3", &[])), Plan::Keep);
        assert_eq!(plan(installed, Some(&ready), &manifest("0.1.0-beta.4", &[])), Plan::Download);
        assert_eq!(plan(installed, Some(&ready), &manifest("0.1.0-beta.2", &[])), Plan::Keep);
        assert_eq!(plan(installed, Some(&ready), &manifest("0.1.0-beta.2", &["0.1.0-beta.3"])), Plan::UpToDate);
        assert_eq!(plan(installed, None, &manifest("0.1.0-beta.4", &["0.1.0-beta.4"])), Plan::UpToDate);
    }
}
