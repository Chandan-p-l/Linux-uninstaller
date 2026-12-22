use std::path::PathBuf;
use std::process::Command;

/// Locates a binary on `PATH` without spawning a shell.
pub fn which(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Runs an external program with explicit discrete args (never through a shell).
pub fn run_capture(program: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new(program).args(args).output()
}

/// Maps a known `.desktop` file owner path via `dpkg -S` when available (best effort).
pub fn parse_size_kb(s: &str) -> Option<u64> {
    s.trim()
        .parse::<u64>()
        .ok()
        .map(|kb| kb.saturating_mul(1024))
}

/// Parses human-readable sizes like "12.3 MB", "450 kB", "1.2 GiB".
pub fn parse_human_size(s: &str) -> Option<u64> {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed == "N/A" {
        return None;
    }
    let normalized = trimmed.replace('\u{a0}', " ");
    let mut parts = normalized.split_whitespace();
    let num: f64 = parts.next()?.replace(',', ".").parse().ok()?;
    let unit = parts.next().unwrap_or("B").to_ascii_lowercase();
    let mult: f64 = match unit.as_str() {
        "b" | "bytes" => 1.0,
        "kb" => 1_000.0,
        "kib" => 1_024.0,
        "mb" => 1_000_000.0,
        "mib" => 1_048_576.0,
        "gb" => 1_000_000_000.0,
        "gib" => 1_073_741_824.0,
        _ => return None,
    };
    Some((num * mult).max(0.0) as u64)
}
