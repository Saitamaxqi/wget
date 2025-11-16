use std::path::{Path, PathBuf};
use url::Url;
use percent_encoding::percent_decode_str;

/// Strong, cross-platform filename resolution:
/// priority: explicit -O > Content-Disposition > URL basename > "index.html"
pub fn filename_from_url_or_header(url: &str, content_disposition: Option<&str>, explicit: Option<&str>) -> String {
    if let Some(name) = explicit {
        return sanitize_strong(name);
    }
    if let Some(cd) = content_disposition {
        if let Some(fname) = parse_content_disposition_filename(cd) {
            return sanitize_strong(&fname);
        }
    }
    if let Ok(u) = Url::parse(url) {
        if let Some(seg) = u
            .path_segments()
            .and_then(|s| s.last())
            .filter(|s| !s.is_empty() && *s != "/")
        {
            return sanitize_strong(seg);
        }
    }
    "index.html".to_string()
}

fn parse_content_disposition_filename(cd: &str) -> Option<String> {
    let lower = cd.to_ascii_lowercase();
    if let Some(pos) = lower.find("filename*=") {
        let rhs = &cd[pos + "filename*=".len()..];
        if let Some(idx) = rhs.find("''") {
            let enc = &rhs[idx + 2..];
            return percent_decode_str(enc.trim_matches(';').trim_matches('"'))
                .decode_utf8().ok().map(|s| s.to_string());
        }
    }
    if let Some(pos) = lower.find("filename=") {
        let mut rhs = cd[pos + "filename=".len()..].trim();
        if rhs.starts_with('"') { rhs = rhs.trim_matches('"'); }
        if let Some(end) = rhs.find(';') { rhs = &rhs[..end]; }
        return Some(rhs.to_string());
    }
    None
}

/// Strong filename sanitization:
/// - strips path separators & control chars
/// - replaces Windows-illegal chars <>:"/\|?*
/// - trims trailing dots/spaces (Windows rules)
/// - rejects reserved Windows names (CON, NUL, PRN, AUX, COM1.., LPT1..)
/// - guards against traversal by never returning empty or "."/".."
pub fn sanitize_strong(name: &str) -> String {
    let mut s = name.replace(['/', '\\'], "_");

    // Remove control characters
    s.retain(|ch| ch >= ' ');

    // Replace illegal set
    for bad in ['<', '>', ':', '"', '|', '?', '*'] {
        s = s.replace(bad, "_");
    }

    // Collapse spaces
    while s.contains("  ") { s = s.replace("  ", " "); }

    // Strip leading/trailing spaces
    s = s.trim().to_string();

    // On Windows, trailing dots/spaces are invalid
    #[cfg(windows)]
    {
        while s.ends_with(['.', ' ']) { s.pop(); }
    }

    // Disallow reserved names (case-insensitive, with or without extension)
    if is_reserved_windows_name(&s) {
        s = format!("_{}", s);
    }

    if s.is_empty() || s == "." || s == ".." {
        s = "download".to_string();
    }
    s
}

fn is_reserved_windows_name(s: &str) -> bool {
    // Fast path: only care about stem
    let stem = match Path::new(s).file_stem().and_then(|x| x.to_str()) {
        Some(x) => x,
        None => s,
    };
    let t = stem.to_ascii_uppercase();
    matches!(
        t.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

/// Expand `~` and join filename; we create dirs elsewhere
pub fn resolve_destination(directory_prefix: Option<&Path>, filename: &str) -> PathBuf {
    let base = match directory_prefix {
        Some(dir) => expand_tilde(dir),
        None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    base.join(filename)
}

fn expand_tilde(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    p.to_path_buf()
}

/// Return an absolute path (best effort, without requiring the parent to exist)
pub fn absolute_path_best_effort(p: &Path) -> PathBuf {
    if p.is_absolute() {
        return p.to_path_buf();
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
}