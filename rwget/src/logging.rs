use once_cell::sync::Lazy;
use std::{
    fs::OpenOptions,
    io::Write,
    sync::Mutex,
};

static LOG_FILE: Lazy<Mutex<Option<std::fs::File>>> = Lazy::new(|| {
    if let Ok(path) = std::env::var("RWGET_LOG") {
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok();
        Mutex::new(f)
    } else {
        Mutex::new(None)
    }
});

/// Print one line either to stdout (interactive) or to the RWGET_LOG file (background).
pub fn logln(line: impl AsRef<str>) {
    let line = line.as_ref();
    if let Some(f) = LOG_FILE.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{}", line);
        let _ = f.flush();
    } else {
        println!("{}", line);
        let _ = std::io::stdout().flush();
    }
}