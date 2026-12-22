use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, Default)]
pub struct DirSize {
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub file_count: u64,
    pub truncated: bool,
}

/// Calculates logical and allocated disk usage for a path while deduplicating hardlinks
/// via `(st_dev, st_ino)` and staying on the root filesystem boundary.
pub fn measure_path(root: &Path, max_entries: usize, cancel: Option<&AtomicBool>) -> DirSize {
    let mut size = DirSize::default();
    let root_meta = match std::fs::symlink_metadata(root) {
        Ok(m) => m,
        Err(_) => return size,
    };

    if root_meta.file_type().is_file() {
        size.logical_bytes = root_meta.len();
        size.allocated_bytes = root_meta.blocks().saturating_mul(512);
        size.file_count = 1;
        return size;
    }

    if !root_meta.file_type().is_dir() {
        return size;
    }

    let root_dev = root_meta.dev();
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();

    for entry in WalkDir::new(root)
        .follow_links(false)
        .same_file_system(true)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if let Some(flag) = cancel
            && flag.load(Ordering::Relaxed)
        {
            size.truncated = true;
            break;
        }
        if size.file_count as usize >= max_entries {
            size.truncated = true;
            break;
        }
        let path = entry.path();
        if lu_safety::is_virtual_fs_path(path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.dev() != root_dev {
            continue;
        }
        if meta.file_type().is_file() {
            size.file_count += 1;
            let key = (meta.dev(), meta.ino());
            if meta.nlink() > 1 && !seen_inodes.insert(key) {
                // Hardlink already counted.
                continue;
            }
            size.logical_bytes = size.logical_bytes.saturating_add(meta.len());
            size.allocated_bytes = size
                .allocated_bytes
                .saturating_add(meta.blocks().saturating_mul(512));
        }
    }

    size
}

/// Discovers mounted external user storage roots (e.g. `/media/<user>`, `/run/media/<user>`, `/mnt`).
pub fn discover_external_mounts() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let candidates = [
        std::env::var("USER")
            .ok()
            .map(|u| PathBuf::from(format!("/run/media/{u}"))),
        std::env::var("USER")
            .ok()
            .map(|u| PathBuf::from(format!("/media/{u}"))),
        Some(PathBuf::from("/mnt")),
    ];

    for base in candidates.into_iter().flatten() {
        if let Ok(read_dir) = std::fs::read_dir(&base) {
            for entry in read_dir.flatten() {
                let p = entry.path();
                if p.is_dir() && !lu_safety::is_virtual_fs_path(&p) {
                    roots.push(p);
                }
            }
        }
    }
    roots
}

/// Scans immediate directory for broken symlinks (non-recursive up to `max_depth`).
pub fn find_broken_symlinks(dir: &Path, max_depth: usize) -> Vec<PathBuf> {
    if !dir.is_dir() || lu_safety::is_virtual_fs_path(dir) {
        return Vec::new();
    }
    let mut broken = Vec::new();
    for entry in WalkDir::new(dir)
        .max_depth(max_depth)
        .follow_links(false)
        .same_file_system(true)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_symlink() {
            let p = entry.path();
            if std::fs::metadata(p).is_err() {
                broken.push(p.to_path_buf());
            }
        }
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_tmp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("lu-scanner-test-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn deduplicates_hardlinks() {
        let dir = unique_tmp_dir("hardlink");
        let a = dir.join("a.bin");
        let b = dir.join("b.bin");
        fs::write(&a, vec![42u8; 4096]).unwrap();
        fs::hard_link(&a, &b).unwrap();

        let size = measure_path(&dir, 1000, None);
        assert_eq!(size.logical_bytes, 4096);
        assert_eq!(size.file_count, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_broken_symlink() {
        let dir = unique_tmp_dir("symlink");
        let link = dir.join("dangling");
        std::os::unix::fs::symlink(dir.join("does-not-exist"), &link).unwrap();

        let broken = find_broken_symlinks(&dir, 2);
        assert_eq!(broken, vec![link]);
        let _ = fs::remove_dir_all(&dir);
    }
}
