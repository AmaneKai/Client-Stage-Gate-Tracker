use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};

pub fn format_date_short(dt: DateTime<Utc>) -> String {
    dt.format("%b %-d, %Y").to_string()
}

pub fn format_date_long(dt: DateTime<Utc>) -> String {
    dt.format("%B %-d, %Y").to_string()
}

pub fn format_datetime_readable(dt: DateTime<Utc>) -> String {
    dt.format("%b %-d, %Y, %-I:%M %p").to_string()
}

pub fn format_issue_datetime(dt: DateTime<Utc>) -> String {
    dt.format("%m/%d/%Y, %H:%M").to_string()
}

pub fn to_datetime_local_input(dt: Option<DateTime<Utc>>) -> String {
    dt.map(|d| d.format("%Y-%m-%dT%H:%M").to_string())
        .unwrap_or_default()
}

pub fn from_datetime_local_input(raw: &str) -> Option<DateTime<Utc>> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M") {
        return Some(ndt.and_utc());
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return Some(ndt.and_utc());
    }
    if let Ok(nd) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return nd.and_hms_opt(0, 0, 0).map(|ndt| ndt.and_utc());
    }
    None
}

/// Exact `formatTimeLeft` from legacy `TicketsBoard.tsx`:
/// `<= 0` -> ("Overdue", true); `< 60m` -> ("Xm left", true);
/// `< 24h` -> ("Xh left", <6h); else ("Xd left", <=2d).
pub fn format_time_left(due: DateTime<Utc>) -> (String, bool) {
    let diff = due.signed_duration_since(Utc::now());
    let secs = diff.num_seconds();
    if secs <= 0 {
        return ("Overdue".to_string(), true);
    }
    let mins = secs / 60;
    if mins < 60 {
        return (format!("{mins}m left"), true);
    }
    let hours = mins / 60;
    if hours < 24 {
        return (format!("{hours}h left"), hours < 6);
    }
    let days = (hours + 23) / 24;
    (format!("{days}d left"), days <= 2)
}

pub fn truncate_label(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let head: String = chars[..max_chars.saturating_sub(1)].iter().collect();
        format!("{head}…")
    }
}
