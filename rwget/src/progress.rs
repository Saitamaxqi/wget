use indicatif::{ProgressBar, ProgressStyle};

pub struct Prog {
    pb: Option<ProgressBar>,
}

impl Prog {
    pub fn new(total: Option<u64>, quiet: bool) -> Self {
        if quiet {
            return Self { pb: None };
        }
        let pb = match total {
            Some(n) => {
                let pb = ProgressBar::new(n);
                pb.set_style(style_known());
                pb
            }
            None => {
                let pb = ProgressBar::new_spinner();
                pb.set_style(style_unknown());
                pb.enable_steady_tick(std::time::Duration::from_millis(120));
                pb
            }
        };
        Self { pb: Some(pb) }
    }

    pub fn inc(&self, n: u64) {
        if let Some(pb) = &self.pb {
            pb.inc(n);
        }
    }

    pub fn finish(&self, msg: &str) {
        if let Some(pb) = &self.pb {
            pb.finish_with_message(msg.to_string());
        }
    }
}

fn style_known() -> ProgressStyle {
    ProgressStyle::with_template(
        "{bar:40.cyan/blue} {bytes}/{total_bytes} \
         {percent:>3}% {bytes_per_sec} eta {eta}",
    )
    .unwrap()
    .progress_chars("=>-")
}

fn style_unknown() -> ProgressStyle {
    ProgressStyle::with_template(
        "{spinner} {bytes} downloaded {bytes_per_sec}",
    )
    .unwrap()
}