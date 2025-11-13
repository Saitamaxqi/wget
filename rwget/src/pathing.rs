use std::{path::{PathBuf}, ffi::OsStr};
use url::Url;

/// Very light filename resolution (full sanitization in Step 7)
pub fn filename_from_url_or_header(url: &str, content_disposition: Option<&str>, explicit: Option<&str>) -> String {
    if let Some(name) = explicit {
        return sanitize_basic(name);
    }
    if let Some(cd) = content_disposition {
        // very small parser: look for filename*= or filename=
        if let Some(fname_ext) = parse_content_disposition_filename(cd) {
            return sanitize_basic(&fname_ext);
        }
    }
    // URL basename or index.html
    if let Ok(u) = Url::parse(url) {
        if let Some(seg) = u.path_segments().and_then(|s| s.last()).filter(|s| !s.is_empty() && *s != "/") {
            return sanitize_basic(seg);
        }
    }
    "index.html".to_string()
}

fn parse_content_disposition_filename(cd: &str) -> Option<String> {
    // filename*=UTF-8''name or filename="name"
    let lower = cd.to_ascii_lowercase();
    if let Some(pos) = lower.find("filename*=") {
        // take after =
        let rhs = &cd[pos + "filename*=".len()..];
        // strip charset/lang if present
        if let Some(idx) = rhs.find("''") {
            let enc = &rhs[idx + 2..];
            return percent_decode(enc.trim_matches(';').trim_matches('"'));
        }
    }
    if let Some(pos) = lower.find("filename=") {
        let mut rhs = cd[pos + "filename=".len()..].trim();
        if rhs.starts_with('"') {
            rhs = rhs.trim_matches('"');
        } else if let Some(end) = rhs.find(';') {
            rhs = &rhs[..end];
        }
        return Some(rhs.to_string());
    }
    None
}

fn percent_decode(s: &str) -> Option<String> {
    percent_encoding::percent_decode_str(s).decode_utf8().ok().map(|b| b.to_string())
}

/// Basic cross-platform cleanup; real sanitization/collisions in Step 7
pub fn sanitize_basic(name: &str) -> String {
    let mut n = name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    if n.trim().is_empty() { n = "download".to_string(); }
    n
}

/// Resolve final path from directory prefix and filename (expand ~, create dirs later)
pub fn resolve_destination(directory_prefix: Option<&std::path::Path>, filename: &str) -> PathBuf {
    let mut base = if let Some(dir) = directory_prefix {
        expand_tilde(dir)
    } else {
        std::env::current_dir().unwrap_or_else(|_| ".".into())
    };
    base.push(filename);
    base
}

/// expand "~" at the start, else return as-is
fn expand_tilde(p: &std::path::Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    p.to_path_buf()
}