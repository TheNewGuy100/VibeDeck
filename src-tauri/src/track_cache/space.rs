//! Disk space for the track cache (D-019). The aim is not to nag: the user decides what to keep, even
//! thousands of tracks. It is only to make sure there is room to keep our side of the bargain, so a
//! download is never started that the disk cannot finish, and the system is never left with no room.

use std::path::Path;

/// Always left free for the system and the user's other things.
pub const MARGIN: u64 = 1 << 30;
/// What an audio track costs per second: the 128 kbit/s AAC stream measures about 15.7 KB/s.
pub const BYTES_PER_SECOND: u64 = 16_000;
/// Used for a track whose length is not known.
pub const DEFAULT_TRACK_SECONDS: u64 = 210;

/// About how many bytes tracks of the given lengths (seconds, if known) will take, with a little room.
pub fn estimate(durations: impl IntoIterator<Item = Option<u64>>) -> u64 {
    let raw: u64 = durations
        .into_iter()
        .map(|seconds| seconds.unwrap_or(DEFAULT_TRACK_SECONDS).saturating_mul(BYTES_PER_SECOND))
        .fold(0u64, u64::saturating_add);
    raw.saturating_mul(115) / 100
}

/// Whether `needed` bytes fit in `free`, keeping [`MARGIN`]. An unknown amount of free space never blocks.
pub fn enough(free: Option<u64>, needed: u64) -> bool {
    free.is_none_or(|free| free >= needed.saturating_add(MARGIN))
}

/// Bytes available to this user on the volume that holds `path` (which must exist).
#[cfg(windows)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut available = 0u64;
    // SAFETY: `wide` is NUL-terminated and outlives the call; the other two outputs are optional.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(available)
}

#[cfg(unix)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `c_path` is a valid C string and `stat` is a valid out-pointer for the call.
    let ok = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if ok != 0 {
        return None;
    }
    // SAFETY: `statvfs` returned success, so it filled the structure.
    let stat = unsafe { stat.assume_init() };
    Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(not(any(windows, unix)))]
pub fn free_bytes(_path: &Path) -> Option<u64> {
    None
}

/// A byte count the way the interface shows it ("2,0 GB").
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]).replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_of_629_tracks_is_about_two_gigabytes() {
        let bytes = estimate(std::iter::repeat(Some(215)).take(629));
        assert!((1_900_000_000..2_700_000_000).contains(&bytes), "{bytes}");
    }

    #[test]
    fn unknown_lengths_use_a_typical_track() {
        assert_eq!(estimate([None]), estimate([Some(DEFAULT_TRACK_SECONDS)]));
        assert_eq!(estimate(std::iter::empty()), 0);
    }

    #[test]
    fn the_margin_is_kept_free_and_unknown_space_never_blocks() {
        assert!(enough(Some(MARGIN + 100), 100));
        assert!(!enough(Some(MARGIN + 99), 100));
        assert!(!enough(Some(0), 1));
        assert!(enough(None, u64::MAX));
    }

    #[test]
    fn the_real_volume_reports_some_free_space() {
        let free = free_bytes(&std::env::temp_dir()).expect("the temp volume answers");
        assert!(free > 0);
    }

    #[test]
    fn sizes_read_the_way_the_interface_shows_them() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(2_000_000_000), "2,0 GB");
        assert_eq!(human(3_300_000), "3,3 MB");
    }
}
