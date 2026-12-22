use crate::error::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Parsed representation of a freedesktop `.desktop` file.
/// Never executes `Exec=` lines or expands shell syntax.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopEntry {
    pub path: PathBuf,
    pub desktop_id: String,
    pub entry_type: String,
    pub name: String,
    pub generic_name: Option<String>,
    pub comment: Option<String>,
    pub icon: Option<String>,
    pub exec_raw: Option<String>,
    pub exec_tokens: Vec<String>,
    pub try_exec: Option<String>,
    pub working_dir: Option<PathBuf>,
    pub categories: Vec<String>,
    pub startup_wm_class: Option<String>,
    pub no_display: bool,
    pub hidden: bool,
    pub flatpak_id: Option<String>,
    pub snap_name: Option<String>,
    pub is_broken: bool,
    pub broken_reason: Option<String>,
}

impl DesktopEntry {
    /// Returns the candidate executable path from `TryExec` or the first real command token of `Exec`.
    /// Skips leading `env VAR=VAL` wrappers safely without invoking a shell.
    pub fn primary_executable(&self) -> Option<&str> {
        if let Some(try_exec) = self.try_exec.as_deref()
            && !try_exec.trim().is_empty()
        {
            return Some(try_exec.trim());
        }
        let iter = self.exec_tokens.iter().map(|s| s.as_str());
        for tok in iter {
            if tok == "env" || tok == "/usr/bin/env" {
                continue;
            }
            if tok.contains('=') && !tok.starts_with('/') && !tok.starts_with('.') {
                // Environment assignment prefix inside `env FOO=bar cmd`
                continue;
            }
            if tok.starts_with('%') {
                continue;
            }
            return Some(tok);
        }
        None
    }
}

/// Tokenizes a freedesktop `Exec=` value without invoking a shell or expanding variables.
/// Field codes like `%f`, `%F`, `%u`, `%U` are stripped safely from the returned tokens.
pub fn parse_exec_tokens(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = exec.chars().peekable();
    let mut has_content = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            match ch {
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                '"' => {
                    in_quotes = false;
                }
                _ => current.push(ch),
            }
        } else {
            match ch {
                '"' => {
                    in_quotes = true;
                    has_content = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        has_content = true;
                    }
                }
                c if c.is_ascii_whitespace() => {
                    if has_content || !current.is_empty() {
                        push_token_filtering_field_codes(&mut tokens, std::mem::take(&mut current));
                        has_content = false;
                    }
                }
                _ => {
                    current.push(ch);
                    has_content = true;
                }
            }
        }
    }

    if has_content || !current.is_empty() {
        push_token_filtering_field_codes(&mut tokens, current);
    }

    tokens
}

fn push_token_filtering_field_codes(tokens: &mut Vec<String>, token: String) {
    let is_field_code = token.len() == 2
        && token.starts_with('%')
        && matches!(
            token.as_bytes()[1],
            b'f' | b'F'
                | b'u'
                | b'U'
                | b'd'
                | b'D'
                | b'n'
                | b'N'
                | b'i'
                | b'c'
                | b'k'
                | b'v'
                | b'm'
        );
    if !is_field_code && !token.is_empty() {
        tokens.push(token);
    }
}

pub fn parse_desktop_file(path: &Path) -> Result<DesktopEntry> {
    let content = std::fs::read_to_string(path).map_err(|source| CoreError::Io {
        path: path.display().to_string(),
        source,
    })?;
    parse_desktop_str(path, &content)
}

pub fn parse_desktop_str(path: &Path, content: &str) -> Result<DesktopEntry> {
    let mut in_main_section = false;
    let mut fields: HashMap<String, String> = HashMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_main_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_main_section {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            // Prefer non-localized base keys (ignore keys with `[lang]`).
            if !key.contains('[') {
                fields.insert(key.to_string(), value.trim().to_string());
            }
        }
    }

    let name = fields
        .get("Name")
        .cloned()
        .filter(|s| !s.is_empty())
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Unknown".to_string());

    let entry_type = fields
        .get("Type")
        .cloned()
        .unwrap_or_else(|| "Application".to_string());

    let exec_raw = fields.get("Exec").cloned();
    let exec_tokens = exec_raw
        .as_deref()
        .map(parse_exec_tokens)
        .unwrap_or_default();

    let try_exec = fields.get("TryExec").cloned().filter(|s| !s.is_empty());
    let working_dir = fields
        .get("Path")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let categories = fields
        .get("Categories")
        .map(|s| {
            s.split(';')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let no_display = fields
        .get("NoDisplay")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let hidden = fields
        .get("Hidden")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let flatpak_id = fields.get("X-Flatpak").cloned().filter(|s| !s.is_empty());
    let snap_name = fields
        .get("X-SnapInstanceName")
        .cloned()
        .filter(|s| !s.is_empty());

    let desktop_id = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut entry = DesktopEntry {
        path: path.to_path_buf(),
        desktop_id,
        entry_type,
        name,
        generic_name: fields.get("GenericName").cloned().filter(|s| !s.is_empty()),
        comment: fields.get("Comment").cloned().filter(|s| !s.is_empty()),
        icon: fields.get("Icon").cloned().filter(|s| !s.is_empty()),
        exec_raw,
        exec_tokens,
        try_exec,
        working_dir,
        categories,
        startup_wm_class: fields
            .get("StartupWMClass")
            .cloned()
            .filter(|s| !s.is_empty()),
        no_display,
        hidden,
        flatpak_id,
        snap_name,
        is_broken: false,
        broken_reason: None,
    };

    if entry.entry_type == "Application"
        && let Some(exe) = entry.primary_executable().map(ToOwned::to_owned)
        && !executable_exists(&exe)
    {
        entry.is_broken = true;
        entry.broken_reason = Some(format!("Referenced executable not found: {exe}"));
    }

    Ok(entry)
}

/// Checks if an executable exists without executing it.
pub fn executable_exists(exe: &str) -> bool {
    let p = Path::new(exe);
    if p.is_absolute() {
        return p.exists();
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(exe).exists() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_exec_and_strips_field_codes() {
        let tokens = parse_exec_tokens(r#""/opt/My App/bin/app" --flag="a b" %U"#);
        assert_eq!(tokens, vec!["/opt/My App/bin/app", "--flag=a b"]);
    }

    #[test]
    fn exec_parser_treats_shell_metacharacters_as_literal_text() {
        let tokens = parse_exec_tokens(r#"/usr/bin/echo "$(id)" ; rm -rf /"#);
        assert_eq!(tokens[0], "/usr/bin/echo");
        assert_eq!(tokens[1], "$(id)");
        assert_eq!(tokens[2], ";");
    }

    #[test]
    fn parses_audiorelay_style_desktop_entry() {
        let sample = r#"
[Desktop Entry]
Name=AudioRelay
Comment="AudioRelay: Stream your PC audio to your phone"
Exec=/opt/audiorelay/bin/AudioRelay
Icon=/opt/audiorelay/lib/AudioRelay.png
Type=Application
Categories=AudioVideo;Audio;
"#;
        let entry = parse_desktop_str(Path::new("/tmp/audiorelay-AudioRelay.desktop"), sample)
            .expect("valid desktop entry");
        assert_eq!(entry.name, "AudioRelay");
        assert_eq!(
            entry.primary_executable(),
            Some("/opt/audiorelay/bin/AudioRelay")
        );
        assert_eq!(
            entry.icon.as_deref(),
            Some("/opt/audiorelay/lib/AudioRelay.png")
        );
        assert_eq!(entry.categories, vec!["AudioVideo", "Audio"]);
    }
}
