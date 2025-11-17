use std::path::{PathBuf, Path};
use url::Url;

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