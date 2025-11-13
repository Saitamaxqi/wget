use anyhow::{bail, Context, Result};
use reqwest::{header, Client};
use std::path::PathBuf;
use tokio::{
    fs,
    io::AsyncWriteExt,
};

// bring StreamExt so .next() is available on the stream
use futures_util::StreamExt;

use crate::{
    config::Config,
    pathing::{filename_from_url_or_header, resolve_destination},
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

    if let Some(n) = len {
        println!("content size: {} [~{}]", n, human_size(n));
    } else {
        println!("content size: unknown");
    }

    let cd = resp
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok());

    let name = filename_from_url_or_header(url, cd, cfg.output.as_deref());
    let dest = resolve_destination(cfg.directory_prefix.as_deref(), &name);

    // Ensure parent dirs
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .await
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }

    if !cfg.quiet {
        println!("saving file to: {}", dest.display());
    }

    // Create a deterministic .part path in the same dir
    let dir = parent_dir_or_cwd(&dest);
    let part_path = dir.join(format!(".{}.part", name));

    // Open/overwrite the .part file
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .with_context(|| format!("failed to create temp {}", part_path.display()))?;

    // Stream the body
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.with_context(|| "read stream chunk failed")?;
        file.write_all(&bytes).await.context("write failed")?;
    }
    file.flush().await.ok();

    // Close handle before rename
    drop(file);

    // Remove existing destination if present
    if fs::metadata(&dest).await.is_ok() {
        fs::remove_file(&dest)
            .await
            .with_context(|| format!("failed to remove existing {}", dest.display()))?;
    }

    // Try atomic rename first (same filesystem)
    match std::fs::rename(&part_path, &dest) {
        Ok(()) => {}
        Err(e) => {
            // Fallback: copy then remove (non-atomic but reliable if cross-device)
            let copy_err = || format!("copy fallback failed {} -> {}", part_path.display(), dest.display());
            let src = std::fs::File::open(&part_path).with_context(|| copy_err())?;
            let mut dst = std::fs::File::create(&dest).with_context(|| copy_err())?;
            std::io::copy(&mut &src, &mut dst).with_context(|| copy_err())?;
            std::fs::remove_file(&part_path).ok();
            // If you want, you can log: eprintln!("rename failed ({}), used copy fallback", e);
        }
    }

    println!("\nDownloaded [{}]", url);
    println!("finished at {}", now_human());

    Ok(())
}

fn parent_dir_or_cwd(p: &PathBuf) -> PathBuf {
    p.parent()
        .map(|x| x.to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()))
}