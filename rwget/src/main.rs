mod cli;

use anyhow::Result;

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    if let Err(e) = real_main().await {
        eprintln!("error: {e:?}");
        std::process::exit(1);
    }
}

async fn real_main() -> Result<()> {
    let cfg = cli::Cli::parse();
    if cfg.show_version {
        println!("rwget {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // For Step 1 we only confirm parsing worked.
    // Step 2 will add full validation and config building.
    if cfg.urls.is_empty() && !cfg.show_help_explicit {
        // No URLs provided — show help like wget does.
        cli::Cli::command().print_help()?;
        println!();
        return Ok(());
    }

    println!("Parsed CLI OK. (Step 1 skeleton)");
    Ok(())
}