use clap::{ArgAction, CommandFactory, Parser};

#[derive(Parser, Debug, Clone)]
#[command(
    name = "rwget",
    about = "Focused wget-like tool (skeleton)",
    author, version,
    disable_help_subcommand = true,
    disable_version_flag = true,
    disable_help_flag = true
)]
pub struct Cli {
    /// Positional URLs (0+)
    pub urls: Vec<String>,

    /// Quiet mode (placeholder; wired in Step 2)
    #[arg(short = 'q', long)]
    pub quiet: bool,

    /// Print version and exit
    #[arg(long = "version", action = ArgAction::SetTrue)]
    pub show_version: bool,

    /// Internal: track explicit --help (to mimic wget behavior when no args)
    #[arg(long = "help", short = 'h', action = ArgAction::SetTrue, global = true)]
    pub show_help_explicit: bool,
}

impl Cli {
    pub fn parse() -> Self {
        <Self as Parser>::parse()
    }

    pub fn command() -> clap::Command {
        <Self as CommandFactory>::command()
    }
}