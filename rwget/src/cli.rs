use anyhow::{bail, Result};
use clap::{CommandFactory, Parser};
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "rwget",
    about = "Focused wget-like tool",
    author, version,
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Positional URLs (0+)
    pub urls: Vec<String>,

    /// Output file name (only with exactly one URL; not with -i or --mirror)
    #[arg(short = 'O', long)]
    pub output: Option<String>,

    /// Directory prefix to place outputs
    #[arg(short = 'P', long)]
    pub directory_prefix: Option<PathBuf>,

    /// Read multiple URLs from file (one per line, # comments)
    #[arg(short = 'i', long)]
    pub input: Option<PathBuf>,

    /// Enable website mirroring (same-origin crawl)
    #[arg(long)]
    pub mirror: bool,

    /// Convert links in saved HTML/CSS for offline use (requires --mirror)
    #[arg(long)]
    pub convert_links: bool,

    /// Reject file suffixes during mirror (comma-separated, e.g., "jpg,gif,mp4")
    #[arg(short = 'R', long = "reject")]
    pub reject_suffixes: Option<String>,

    /// Exclude paths during mirror (comma-separated, e.g., "/img,/assets")
    #[arg(short = 'X', long = "exclude")]
    pub exclude_paths: Option<String>,

    /// Concurrency for multi/mirror
    #[arg(short = 'c', long, default_value_t = 4)]
    pub concurrency: usize,

    /// Per-download rate limit (e.g., "200k", "2M")
    #[arg(long = "rate-limit")]
    pub rate: Option<String>,

    /// HTTP timeout (seconds)
    #[arg(long, default_value_t = 30)]
    pub timeout: u64,

    /// Background mode: detach and log (implies --quiet)
    #[arg(short = 'b', long)]
    pub background: bool,

    /// Quiet mode: suppress progress bars and chatter
    #[arg(short = 'q', long)]
    pub quiet: bool,
}

impl Cli {
    pub fn parse() -> Self {
        <Self as Parser>::parse()
    }
    pub fn command() -> clap::Command {
        <Self as CommandFactory>::command()
    }
}

use crate::config::{Config, Mode};

impl Cli {
    pub fn to_config(self) -> Result<Config> {
        // Background implies quiet
        let quiet = self.quiet || self.background;

        // Decide mode
        let mode = if self.mirror {
            if self.urls.len() != 1 {
                bail!("--mirror requires exactly one seed URL (no -i).");
            }
            Mode::Mirror { seed: self.urls[0].clone() }
        } else if let Some(list) = self.input.clone() {
            Mode::Multi { list_file: list }
        } else {
            match self.urls.len() {
                0 => bail!("No URL provided. See --help."),
                1 => Mode::Single { url: self.urls[0].clone() },
                _ => bail!("Multiple URLs provided without -i. Use -i <file> for batch downloads."),
            }
        };

        if self.convert_links && !self.mirror {
            bail!("--convert-links requires --mirror.");
        }
        if self.output.is_some() && (matches!(mode, Mode::Multi { .. }) || matches!(mode, Mode::Mirror { .. })) {
            bail!("-O/--output is only valid with exactly one URL (not with -i or --mirror).");
        }
        if self.concurrency == 0 {
            bail!("--concurrency must be >= 1.");
        }

        let reject_suffixes = self
            .reject_suffixes
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .collect::<Vec<_>>();

        let exclude_paths = self
            .exclude_paths
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.trim().to_string())
            .collect::<Vec<_>>();

        Ok(Config {
            mode,
            output: self.output,
            directory_prefix: self.directory_prefix,
            rate: self.rate,
            concurrency: self.concurrency,
            timeout_secs: self.timeout,
            background: self.background,
            quiet,
            convert_links: self.convert_links,
            reject_suffixes,
            exclude_paths,
        })
    }
}