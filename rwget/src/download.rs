use anyhow::{bail, Context, Result};
use reqwest::{header, Client};
use std::path::{Path, PathBuf};
use crate::progress::Prog;
use tokio::{
    fs,
    io::AsyncWriteExt,
};
use crate::rate::{parse_rate, RateLimiter};

// bring StreamExt so .next() is available on the stream
use futures_util::StreamExt;
use crate::pathing::{filename_from_url_or_header, resolve_destination, absolute_path_best_effort, sanitize_strong};
use std::ffi::OsStr;

use crate::{
    config::Config,
    util::{human_size, now_human},
};

pub async fn download_one(client: &Client, cfg: &Config, url: &str) -> Result<()> {
    if !cfg.quiet {
        println!("start at {}", now_human());
        println!("sending request, awaiting response...");
    }

    let resp = client.get(url).send().await.with_context(|| format!("request failed for {url}"))?;
    let status = resp.status();

    if !cfg.quiet {
        println!("status {} {}", status.as_u16(), status.canonical_reason().unwrap_or(""));
    }
    if !status.is_success() {
        bail!("non-success status for {}: {}", url, status);
    }

    let len = resp
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    if !cfg.quiet {
        if let Some(n) = len {
            println!("content size: {} [~{}]", n, human_size(n));
        } else {
            println!("content size: unknown");
        }
    }

    let cd = resp
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok());

    let mut name = filename_from_url_or_header(url, cd, cfg.output.as_deref());
    name = sanitize_strong(&name);
    let mut dest = resolve_destination(cfg.directory_prefix.as_deref(), &name);

    // Ensure parent dirs (before absolute print)
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .await
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }

    // Collision policy: file, file (1), file (2)...
    dest = next_collision_free(&dest).await?;

    // Absolute path print (friendly UX)
    if !cfg.quiet {
        let abs = absolute_path_best_effort(&dest);
        println!("saving file to: {}", abs.display());
    }

    // === Progress bar ===
    let prog = Prog::new(len, cfg.quiet);

    // Create/overwrite .part
    let dir = parent_dir_or_cwd(&dest);
    let part_path = dir.join(format!(".{}.part", name));
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .with_context(|| format!("failed to create temp {}", part_path.display()))?;

    // Optional per-download rate limiter
    let mut limiter = match &cfg.rate {
        Some(r) => Some(RateLimiter::new(parse_rate(r)?)),
        None => None,
    };

    // Stream the body with progress + optional throttle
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

    // Rename or copy fallback
    match std::fs::rename(&part_path, &dest) {
        Ok(()) => {}
        Err(_) => {
            let copy_err = || format!("copy fallback failed {} -> {}", part_path.display(), dest.display());
            let mut src = std::fs::File::open(&part_path).with_context(|| copy_err())?;
            let mut dst = std::fs::File::create(&dest).with_context(|| copy_err())?;
            std::io::copy(&mut src, &mut dst).with_context(|| copy_err())?;
            std::fs::remove_file(&part_path).ok();
        }
    }

    prog.finish("done");

    if !cfg.quiet {
        println!("\nDownloaded [{}]", url);
        println!("finished at {}", now_human());
    }

    Ok(())
}

fn parent_dir_or_cwd(p: &PathBuf) -> PathBuf {
    p.parent()
        .map(|x| x.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()))
}

async fn next_collision_free(p: &Path) -> Result<PathBuf> {
    if tokio::fs::metadata(p).await.is_err() {
        return Ok(p.to_path_buf());
    }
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