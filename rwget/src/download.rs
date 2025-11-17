use crate::logging::logln;
use crate::progress::Prog;
use crate::rate::{parse_rate, RateLimiter};
use crate::pathing::{
    filename_from_url_or_header, resolve_destination, absolute_path_best_effort, sanitize_strong,
};
use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use reqwest::{header, Client};
use tokio::{fs, io::AsyncWriteExt};
use std::path::PathBuf;
use crate::config::Config;
use crate::util::{human_size, now_human};

pub async fn download_one(client: &Client, cfg: &Config, url: &str) -> Result<()> {
    if !cfg.suppress_core_logs {
    logln("start at ".to_string() + &now_human());
    logln("sending request, awaiting response...");
    }

    // HEAD for status/length
    let head = client.head(url).send().await.with_context(|| format!("request failed for {url}"))?;
    let status = head.status();
    if !cfg.suppress_core_logs {
    logln(format!("status {} {}", status.as_u16(), status.canonical_reason().unwrap_or("")));
    }
    if !status.is_success() {
        bail!("non-success status for {}: {}", url, status);
    }

    let len = head
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());
    if let Some(n) = len {
        logln(format!("content size: {} [~{}]", n, human_size(n)));
    } else {
        logln("content size: unknown");
    }

    // Build GET (honor longer timeout if rate-limited & size known)
    let mut req = client.get(url);
    if let (Some(rate_s), Some(n)) = (cfg.rate.as_deref(), len) {
        if let Ok(bps) = parse_rate(rate_s) {
            use std::time::Duration;
            let est = (n as f64) / (bps as f64);
            let needed = Duration::from_secs(est.ceil() as u64 + 30);
            if needed.as_secs() > cfg.timeout_secs {
                req = req.timeout(needed);
            }
        }
    }

    let resp = req.send().await.with_context(|| format!("request failed for {url}"))?;
    let status = resp.status();
    if !status.is_success() {
        bail!("non-success status for {}: {}", url, status);
    }

    // Resolve filename & destination
    let cd = resp.headers().get(header::CONTENT_DISPOSITION).and_then(|v| v.to_str().ok());
    let mut name = filename_from_url_or_header(url, cd, cfg.output.as_deref());
    name = sanitize_strong(&name);
    let mut dest = resolve_destination(cfg.directory_prefix.as_deref(), &name);

    // Ensure parent & collision policy
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .await
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }
    dest = next_collision_free(&dest).await?;
    let abs = absolute_path_best_effort(&dest);
    if !cfg.suppress_core_logs {
    logln(format!("saving file to: {}", abs.display()));
    }
    // Progress (suppressed when -q)
    let prog = Prog::new(len, cfg.quiet);

    // .part path
    let dir = parent_dir_or_cwd(&dest);
    let part_path = dir.join(format!(".{}.part", name));
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .with_context(|| format!("failed to create temp {}", part_path.display()))?;

    // Optional limiter
    let mut limiter = match &cfg.rate {
        Some(r) => Some(RateLimiter::new(parse_rate(r)?)),
        None => None,
    };

    // Stream write
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.with_context(|| "read stream chunk failed")?;
        if let Some(l) = &mut limiter {
            l.acquire(bytes.len()).await;
        }
        file.write_all(&bytes).await.context("write failed")?;
        prog.inc(bytes.len() as u64);
    }
    file.flush().await.ok();
    drop(file);

    // Finalize: rename or copy fallback
    if fs::metadata(&dest).await.is_ok() {
        fs::remove_file(&dest).await.ok();
    }
    match std::fs::rename(&part_path, &dest) {
        Ok(()) => {}
        Err(_) => {
            let mut src = std::fs::File::open(&part_path)?;
            let mut dst = std::fs::File::create(&dest)?;
            std::io::copy(&mut src, &mut dst)?;
            let _ = std::fs::remove_file(&part_path);
        }
    }

    prog.finish("done");
    if !cfg.suppress_core_logs {
    logln(format!("\nDownloaded [{}]", url));
    logln("finished at ".to_string() + &now_human());
    }
    Ok(())
}

// helpers (keep these in the same file if you don’t already have them)
async fn next_collision_free(p: &std::path::Path) -> Result<PathBuf> {
    if tokio::fs::metadata(p).await.is_err() {
        return Ok(p.to_path_buf());
    }
    use std::ffi::OsStr;
    let parent = p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let stem = p.file_stem().and_then(OsStr::to_str).unwrap_or("download");
    let ext = p.extension().and_then(OsStr::to_str).unwrap_or("");
    for n in 1..10000 {
        let candidate = if ext.is_empty() {
            parent.join(format!("{stem} ({n})"))
        } else {
            parent.join(format!("{stem} ({n}).{ext}"))
        };
        if tokio::fs::metadata(&candidate).await.is_err() {
            return Ok(candidate);
        }
    }
    anyhow::bail!("too many filename collisions in {}", parent.display())
}

fn parent_dir_or_cwd(p: &PathBuf) -> PathBuf {
    p.parent()
        .map(|x| x.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()))
}