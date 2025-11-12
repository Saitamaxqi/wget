use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Mode {
    Single { url: String },
    Multi  { list_file: PathBuf },
    Mirror { seed: String },
}

#[derive(Debug, Clone)]
pub struct Config {
    pub mode: Mode,
    pub output: Option<String>,            // -O
    pub directory_prefix: Option<PathBuf>, // -P
    pub rate: Option<String>,              // parse later in Step 6
    pub concurrency: usize,                // -c
    pub timeout_secs: u64,                 // --timeout
    pub background: bool,                  // -b
    pub quiet: bool,                       // -q (also implied by -b)
    pub convert_links: bool,
    pub reject_suffixes: Vec<String>,
    pub exclude_paths: Vec<String>,
}
