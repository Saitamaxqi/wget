mod cli;
mod config;
mod http;
mod util;
mod pathing;
mod download;
mod progress;
mod rate;
mod bg;
mod logging;
mod multi;
mod mirror;

use anyhow::Result;
use http::HttpClientFactory;
use download::download_one;

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    if let Err(e) = real_main().await {
        logging::logln(format!("error: {e}"));
        std::process::exit(1);
    }
}

async fn real_main() -> Result<()> {
    let raw = cli::Cli::parse();
    let cfg = match raw.to_config() {
        Ok(c) => c,
        Err(e) => {
            logging::logln(format!("{e}")); 
            cli::Cli::command().print_help()?;
            println!();
            std::process::exit(2);
        }
    };

    // Handle background mode: spawn quiet child and exit
    if cfg.background {
        bg::spawn_background()?;
        return Ok(());
    }

    let client = HttpClientFactory::build(cfg.timeout_secs)?;

    match &cfg.mode {
    config::Mode::Single { url } => {
            download_one(&client, &cfg, url).await?;
        }
    config::Mode::Multi { list_file } => {
        let failed = multi::run_multi(&cfg, &client, list_file).await?;
        if failed > 0 {
            // cause a non-zero exit to satisfy audit expectations
            anyhow::bail!("one or more downloads failed ({failed})");
        }
    }
    config::Mode::Mirror { seed } => {
        mirror::crawl::run_mirror(&cfg, &client, seed).await?;
    }
    }
    Ok(())
}