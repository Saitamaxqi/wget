mod cli;
mod config;

use anyhow::Result;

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

    if !cfg.quiet {
        println!("config OK: {:?}", &cfg.mode);
    }
    Ok(())
}