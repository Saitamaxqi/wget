use anyhow::{Context, Result};
use futures_util::stream::{FuturesUnordered, StreamExt};
use std::path::PathBuf;

use crate::{
    config::{Config, Mode},
    download::download_one,
    logging::logln,
};

/// Run multi-downloads from a list file, launching **all** URLs concurrently.
/// Returns the number of failed items.
pub async fn run_multi(base_cfg: &Config, client: &reqwest::Client, list_file: &PathBuf) -> Result<usize> {
    // Read and parse the file
    let text = tokio::fs::read_to_string(list_file)
        .await
        .with_context(|| format!("failed to read {}", list_file.display()))?;

    let mut urls: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        urls.push(line.to_string());
    }

    if urls.is_empty() {
        logln(format!("no URLs found in {}", list_file.display()));
        return Ok(0);
    }

    // Spawn ALL downloads immediately (no concurrency limit)
    let mut tasks = FuturesUnordered::new();

    for url in urls.into_iter() {
        let mut item_cfg = base_cfg.clone();
        // Suppress progress bars to avoid interleaving; core lines still logged via logln().
        item_cfg.quiet = true;
        item_cfg.suppress_core_logs = true;
        item_cfg.mode = Mode::Single { url: url.clone() };

        let client_ref = client.clone();
        tasks.push(tokio::spawn(async move {
            let u = match &item_cfg.mode {
                Mode::Single { url } => url.clone(),
                _ => unreachable!(),
            };
            logln(format!("[multi] start: {}", u));
            let res = download_one(&client_ref, &item_cfg, &u).await;
            match res {
                Ok(()) => {
                    logln(format!("[multi] done : {}", u));
                    Ok::<(), anyhow::Error>(())
                }
                Err(e) => {
                    logln(format!("[multi] FAIL: {}  ({})", u, e));
                    Err(e)
                }
            }
        }));
    }

    // Collect results
    let mut failed = 0usize;
    while let Some(res) = tasks.next().await {
        match res {
            Ok(Ok(())) => {}
            Ok(Err(_e)) => { failed += 1; }
            Err(join_err) => {
                logln(format!("[multi] task join error: {join_err}"));
                failed += 1;
            }
        }
    }

    // Summary
    if failed == 0 {
        logln("[multi] all downloads completed successfully");
    } else {
        logln(format!("[multi] completed with {failed} failed item(s)"));
    }
    Ok(failed)
}