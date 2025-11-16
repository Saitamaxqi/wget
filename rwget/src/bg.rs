use anyhow::{Context, Result};
use std::{
    env,
    ffi::OsString,
    fs::{OpenOptions},
    io::Write,
    path::PathBuf,
    process::Command,
};

/// Re-exec the same binary quietly and tell it to log to wget-log (absolute path).
pub fn spawn_background() -> Result<()> {
    // Resolve absolute log path and create it now
    let cwd = env::current_dir().context("cannot get current dir")?;
    let log_abs: PathBuf = cwd.join("wget-log");
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_abs)
        .with_context(|| format!("failed to open {}", log_abs.display()))?;
    // Write a header so the file definitely exists
    writeln!(log, "rwget background started")?;
    log.flush()?;

    // Original argv minus -b/--background
    let mut args: Vec<OsString> = env::args_os().skip(1).collect();
    args.retain(|a| a.to_str().map(|s| s != "-b" && s != "--background").unwrap_or(true));

    // Ensure -q present to suppress progress bars (core lines go to file via logger)
    let has_q = args.iter().any(|a| a.to_str().map(|s| s == "-q" || s == "--quiet").unwrap_or(false));
    if !has_q {
        args.insert(0, OsString::from("-q"));
    }

    // Re-exec this binary with RWGET_LOG pointing to the absolute file path
    let exe = env::current_exe().context("cannot resolve current executable")?;
    Command::new(exe)
        .args(args)
        .env("RWGET_LOG", &log_abs) // absolute path avoids CWD quirks
        .spawn()
        .context("failed to spawn background process")?;

    // Parent one-liner (per audit)
    println!("Output will be written to \"wget-log\".");
    Ok(())
}