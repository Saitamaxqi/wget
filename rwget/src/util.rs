// utils file
use time::{format_description::BorrowedFormatItem, macros::format_description, OffsetDateTime, UtcOffset};

static TS_FMT: &[BorrowedFormatItem<'_>] = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");

pub fn now_human() -> String {
    OffsetDateTime::now_utc()
        .to_offset(UtcOffset::from_hms(3, 0, 0).unwrap())
        .format(&TS_FMT)
        .unwrap_or_else(|_| "0000-00-00 00:00:00".to_string())
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1000.0;
    const MB: f64 = 1000.0 * KB;
    const GB: f64 = 1000.0 * MB;
    let b = bytes as f64;
    if b >= GB { format!("{:.2} GB", b / GB) }
    else if b >= MB { format!("{:.2} MB", b / MB) }
    else if b >= KB { format!("{:.2} KB", b / KB) }
    else { format!("{} B", bytes) }
}