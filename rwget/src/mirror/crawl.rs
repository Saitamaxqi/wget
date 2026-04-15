// Mirrors a site by crawling same-origin URLs, downloading content, and optionally rewriting links for offline use.
use anyhow::{Context, Result};
use futures_util::stream::{FuturesUnordered, StreamExt};
use std::{
    collections::{HashSet, VecDeque},
};
use url::Url;

use crate::{
    config::Config,
    logging::logln,
    mirror::{parse, storage},
};
use once_cell::sync::Lazy;
use tokio::sync::Mutex;

/// Internal parallelism guard for mirroring. Not user-configurable.
const MIRROR_PAR: usize = 32;

/// Mirror entry point
pub async fn run_mirror(cfg: &Config, client: &reqwest::Client, seed: &str) -> Result<()> {
    let seed = Url::parse(seed).context("invalid seed URL")?;
    let origin = Origin::of(&seed);

    // Root directory: ./<domain>
    let root = storage::root_dir_for(&seed);
    tokio::fs::create_dir_all(&root)
        .await
        .with_context(|| format!("failed to create mirror root {}", root.display()))?;

    // Initialize global queue/seen with seed
    enqueue_many(cfg, &origin, vec![seed.clone()]).await;

    // Run until no queued URLs and no in-flight tasks
    let mut tasks: FuturesUnordered<tokio::task::JoinHandle<()>> = FuturesUnordered::new();

    loop {
        // Spawn up to MIRROR_PAR tasks
        while tasks.len() < MIRROR_PAR {
            if let Some(url) = pop_next().await {
                let client = client.clone();
                let cfg = cfg.clone();
                let root = root.clone();
                let origin = origin.clone();
                tasks.push(tokio::spawn(async move {
                    if let Err(e) = fetch_one(&cfg, &client, &root, &origin, &url).await {
                        logln(format!("[mirror] FAIL: {} ({e})", url));
                    }
                }));
            } else {
                break; // queue empty for now
            }
        }

        if tasks.is_empty() {
            // nothing queued and nothing running
            break;
        }

        // Wait for at least one task to finish, which may enqueue more work
        let _ = tasks.next().await;
    }

    logln("[mirror] done");
    Ok(())
}

/// Download one URL, save it, parse outgoing links, enqueue same-origin ones
async fn fetch_one(
    cfg: &Config,
    client: &reqwest::Client,
    root: &std::path::Path,
    origin: &Origin,
    url: &Url,
) -> Result<()> {
    logln(format!("[mirror] GET {}", url));

    let resp = client
        .get(url.clone())
        .send()
        .await
        .with_context(|| format!("request failed for {}", url))?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("status {}", status);
    }

    // Clone Content-Type into an owned String so we can read the body later.
    let ctype: String = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    // Read the body (consumes resp)
    let bytes = resp.bytes().await.context("read body failed")?;
    let mut discovered: Vec<Url> = Vec::new();

    if ctype.starts_with("text/html") {
        // Save HTML
    let path = storage::map_html_path(root, url);
    storage::ensure_parent(&path).await?;
    tokio::fs::write(&path, &bytes)
        .await
        .with_context(|| format!("write {}", path.display()))?;

    // OPTIONAL: rewrite on-disk HTML links for offline use
    if cfg.convert_links {
        if let Ok(html) = std::str::from_utf8(&bytes) {
            let rewritten = parse::rewrite_links_html(html, url, root, &path);
            let rewritten = parse::rewrite_inline_css_urls_html(&rewritten, url, root, &path);
            tokio::fs::write(&path, rewritten.as_bytes())
                .await
                .with_context(|| format!("rewrite {}", path.display()))?;
        }
    }

    // Parse links and CSS hrefs from the ORIGINAL bytes
    if let Ok(html) = std::str::from_utf8(&bytes) {
        let (links, css_urls) = parse::extract_links_html(html, url);
        let inline_css_urls = parse::extract_inline_css_urls_html(html, url);
        for u in links
            .into_iter()
            .chain(css_urls.into_iter())
            .chain(inline_css_urls.into_iter())
        {
            if should_enqueue(cfg, origin, &u, url) {
                discovered.push(u);
            }
        }
    }
    } else if ctype.starts_with("text/css") {
        // Save CSS
    let path = storage::map_asset_path(root, url, "css");
    storage::ensure_parent(&path).await?;
    tokio::fs::write(&path, &bytes)
        .await
        .with_context(|| format!("write {}", path.display()))?;

    // Rewrite url(...) to local relative paths when requested
    if cfg.convert_links {
        if let Ok(css) = std::str::from_utf8(&bytes) {
            let rewritten = parse::rewrite_urls_in_css(css, url, root, &path);
            tokio::fs::write(&path, rewritten.as_bytes())
                .await
                .with_context(|| format!("rewrite {}", path.display()))?;
        }
    }

    // Discover referenced assets for enqueueing
    if let Ok(css) = std::str::from_utf8(&bytes) {
        for u in parse::extract_urls_from_css(css, url) {
            if should_enqueue(cfg, origin, &u, url) {
                discovered.push(u);
            }
        }
    }
    } else {
        // Binary or other text asset
        let path = storage::map_binary_path(root, url);
        storage::ensure_parent(&path).await?;
        tokio::fs::write(&path, &bytes)
            .await
            .with_context(|| format!("write {}", path.display()))?;
    }

    // Enqueue newly discovered URLs
    enqueue_many(cfg, origin, discovered).await;

    Ok(())
}

// ---- shared global queue/seen ----

static GLOBAL_Q: Lazy<Mutex<VecDeque<Url>>> = Lazy::new(|| Mutex::new(VecDeque::new()));
static GLOBAL_SEEN: Lazy<Mutex<HashSet<String>>> = Lazy::new(|| Mutex::new(HashSet::new()));

async fn enqueue_many(cfg: &Config, origin: &Origin, urls: Vec<Url>) {
    let mut q = GLOBAL_Q.lock().await;
    let mut seen = GLOBAL_SEEN.lock().await;

    for u in urls {
        if Origin::of(&u) != *origin {
            continue;
        }
        let key = normalize_url(&u);
        if seen.contains(&key) {
            continue;
        }
        if filtered(cfg, &u) {
            continue;
        }
        q.push_back(u.clone());
        seen.insert(key);
    }
}

/// Pop next URL for fetching (called by run_mirror loop)
async fn pop_next() -> Option<Url> {
    GLOBAL_Q.lock().await.pop_front()
}

// ---- helpers ----

#[derive(Clone, PartialEq, Eq)]
struct Origin {
    scheme: String,
    host: String,
    port: Option<u16>,
}
impl Origin {
    fn of(u: &Url) -> Self {
        Origin {
            scheme: u.scheme().to_string(),
            host: u.host_str().unwrap_or("").to_string(),
            port: u.port(),
        }
    }
}

fn normalize_url(u: &Url) -> String {
    let mut s = u.clone();
    if s.fragment().is_some() {
        s.set_fragment(None);
    }
    s.to_string()
}

fn filtered(cfg: &Config, u: &Url) -> bool {
    // Reject suffixes: -R=jpg,png,svg …
    if !cfg.reject_suffixes.is_empty() {
        let path = u.path();
        if let Some(ext) = path.rsplit('.').next() {
            if cfg
                .reject_suffixes
                .iter()
                .any(|r| r.eq_ignore_ascii_case(ext))
            {
                return true;
            }
        }
    }
    // Exclude paths: -X=/assets,/static …
    if !cfg.exclude_paths.is_empty() {
        let p = u.path();
        if cfg.exclude_paths.iter().any(|x| p.starts_with(x)) {
            return true;
        }
    }
    false
}

fn should_enqueue(cfg: &Config, origin: &Origin, u: &Url, _from: &Url) -> bool {
    Origin::of(u) == *origin && !filtered(cfg, u)
}