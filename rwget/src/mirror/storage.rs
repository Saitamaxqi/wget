// Path mapping utilities for mirroring: choose deterministic on-disk filenames for URLs and compute relative links for offline
use std::path::{PathBuf, Path};
use url::Url;
use pathdiff::diff_paths;
/// Root folder name = host (e.g., www.example.com)
pub fn root_dir_for(seed: &Url) -> PathBuf {
    let host = seed.host_str().unwrap_or("site");
    std::env::current_dir().unwrap_or_else(|_| ".".into()).join(host)
}

pub async fn ensure_parent(p: &Path) -> anyhow::Result<()> {
    if let Some(parent) = p.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    Ok(())
}

/// For HTML: /           -> root/index.html
///           /about      -> /about/index.html
///           /page.html  -> /page.html
pub fn map_html_path(root: &Path, url: &Url) -> PathBuf {
    let mut path = sanitized_path(url);
    if path.ends_with('/') || path.is_empty() {
        path.push_str("index.html");
    } else if !path.rsplit('/').next().unwrap_or("").contains('.') {
        path.push_str("/index.html");
    }
    root.join(path.trim_start_matches('/'))
}

/// For CSS: preserve path and filename; default to .css when needed.
pub fn map_asset_path(root: &Path, url: &Url, _kind: &str) -> PathBuf {
    let path = sanitized_path(url);
    root.join(if path.is_empty() { "asset.css" } else { path.trim_start_matches('/') })
}

/// For binaries and everything else
pub fn map_binary_path(root: &Path, url: &Url) -> PathBuf {
    let path = sanitized_path(url);
    let p = if path.is_empty() { "index.bin".to_string() } else { path };
    root.join(p.trim_start_matches('/'))
}

fn sanitized_path(url: &Url) -> String {
    let mut p = url.path().to_string();
    // deterministic query handling to avoid collisions
    if let Some(q) = url.query() {
        use sha1::{Digest, Sha1};
        let mut hasher = Sha1::new();
        hasher.update(q.as_bytes());
        let hash = hex::encode(hasher.finalize());
        if p.ends_with('/') {
            p.push_str(&format!("_q-{}.html", &hash[..8]));
        } else {
            if let Some((base, ext)) = split_ext(&p) {
                p = format!("{base}_q-{}.{}", &hash[..8], ext);
            } else {
                p.push_str(&format!("_q-{}.html", &hash[..8]));
            }
        }
    }
    // basic sanitization
    p.replace(['\\'], "/")
}

fn split_ext(p: &str) -> Option<(&str, &str)> {
    let idx = p.rfind('.')?;
    if p[idx..].contains('/') { return None; }
    Some((&p[..idx], &p[idx+1..]))
}

/// Map any URL to the on-disk path we would save to (same rules as fetch_one).
/// Heuristic: html-like if no extension or ends with `/` or ends with `.html/.htm`.
pub fn map_any_path(root: &Path, url: &Url) -> PathBuf {
    let path = url.path();
    let is_htmlish = path.ends_with('/')
        || path.rsplit('/').next().map(|b| !b.contains('.')).unwrap_or(true)
        || path.ends_with(".html")
        || path.ends_with(".htm");

    if is_htmlish {
        map_html_path(root, url)
    } else if path.ends_with(".css") {
        map_asset_path(root, url, "css")
    } else {
        map_binary_path(root, url)
    }
}

/// Build a relative path from `from_file` (the saved page) to `to_file` (target asset).
pub fn rel_from(from_file: &Path, to_file: &Path) -> String {
    let base = from_file.parent().unwrap_or_else(|| Path::new("."));
    diff_paths(to_file, base)
        .unwrap_or_else(|| to_file.to_path_buf())
        .to_string_lossy()
        .into_owned()
}