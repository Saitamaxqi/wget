mod cli;
mod config;
mod http;
mod util;

use anyhow::{bail, Result};
use http::{probe_status_len, HttpClientFactory};
use util::{human_size, now_human};

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    if let Err(e) = real_main().await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

async fn real_main() -> Result<()> {
    let raw = cli::Cli::parse();
    let cfg = match raw.to_config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            cli::Cli::command().print_help()?;
            println!();
            std::process::exit(2);
        }
    };

    // Step 3: only handle Single mode for now; Multi/Mirror later steps.
    match &cfg.mode {
        config::Mode::Single { url } => {
            if !cfg.quiet {
                println!("start at {}", now_human());
                println!("sending request, awaiting response...");
            }

            let client = HttpClientFactory::build(cfg.timeout_secs)?;
            let (status, len) = probe_status_len(&client, url).await?;

            if !cfg.quiet {
                println!("status {} {}", status.as_u16(), status.canonical_reason().unwrap_or(""));
            }

            if !status.is_success() {
                bail!("non-success status for {}: {}", url, status);
            }

            match len {
                Some(n) => {
                    println!("content size: {} [~{}]", n, human_size(n));
                }
                None => {
                    println!("content size: unknown");
                }
            }

            // Step 4 will do: resolve name/path, save location print, stream to .part then rename, finish timestamp, etc.
        }
        config::Mode::Multi { .. } => {
            println!("(Step 3) Multi mode is not executed yet. Parsed config OK.");
        }
        config::Mode::Mirror { .. } => {
            println!("(Step 3) Mirror mode is not executed yet. Parsed config OK.");
        }
    }

    Ok(())
}