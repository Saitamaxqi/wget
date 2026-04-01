// Rate parsing and a lightweight token-bucket limiter for throttling downloads by bytes/sec.
use anyhow::{bail, Result};
use std::time::{Duration, Instant};
use tokio::time::sleep;

/// Parse "200k", "2M", or plain bytes into bytes/sec.
pub fn parse_rate(s: &str) -> Result<u64> {
    let t = s.trim();
    if t.is_empty() {
        bail!("empty rate");
    }
    let (num, unit) = split_num_unit(t);
    let n: f64 = num.parse().map_err(|_| anyhow::anyhow!("invalid rate number: {num}"))?;
    let mul = match unit {
        //"" => 1.0,
        "k" | "K" => 1024.0,
        "m" | "M" => 1024.0 * 1024.0,
        other => bail!("invalid rate unit: {other} (use k or M)"),
    };
    let bps = (n * mul).round();
    if bps <= 0.0 {
        bail!("rate must be > 0");
    }
    Ok(bps as u64)
}

fn split_num_unit(s: &str) -> (&str, &str) {
    let mut idx = s.len();
    for (i, ch) in s.char_indices().rev() {
        if ch.is_ascii_digit() || ch == '.' {
            idx = i + ch.len_utf8();
            break;
        }
    }
    let (num, unit) = s.split_at(idx);
    (num.trim(), unit.trim())
}

/// Simple token-bucket-style limiter. Not perfect, but smooth and fair enough.
pub struct RateLimiter {
    bps: u64,
    tokens: f64,         // bytes available
    last: Instant,       // last refill
    burst: f64,          // allow short bursts up to 1 second of budget
}

impl RateLimiter {
    pub fn new(bps: u64) -> Self {
        let now = Instant::now();
        let burst = bps as f64; // 1s burst
        Self { bps, tokens: burst, last: now, burst }
    }

    /// Acquire `n` bytes of allowance. Sleep if needed.
    pub async fn acquire(&mut self, n: usize) {
        let n = n as f64;
        loop {
            self.refill();
            if self.tokens >= n {
                self.tokens -= n;
                return;
            }
            // Need to wait for (n - tokens) / bps seconds
            let need = (n - self.tokens) / (self.bps as f64);
            let dur = Duration::from_secs_f64(need.max(0.0));
            sleep(dur).await;
        }
    }

    fn refill(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        if dt > 0.0 {
            self.tokens = (self.tokens + dt * self.bps as f64).min(self.burst);
            self.last = now;
        }
    }
}