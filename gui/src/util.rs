//! Small shared helpers: time parsing/formatting, version munging.

use chrono::{DateTime, FixedOffset, Utc};

pub use proton_core::time::parse_iso;

/// "1234567" -> "1,234,567" (grouped thousands, for stat readouts).
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// "just now" / "3 min ago" / "2 h ago" / "1 d ago" - PyQt `rel_time`.
pub fn rel_time(dt: Option<DateTime<FixedOffset>>) -> String {
    let Some(dt) = dt else { return String::new() };
    let now = Utc::now().with_timezone(&dt.timezone());
    let secs = (now - dt).num_seconds().max(0);
    if secs < 45 {
        crate::i18n::tr("just now", "sebentar tadi").into()
    } else if secs < 3600 {
        format!(
            "{} {}",
            (secs / 60).max(1),
            crate::i18n::tr("min ago", "minit lalu")
        )
    } else if secs < 86400 {
        format!("{} {}", secs / 3600, crate::i18n::tr("h ago", "jam lalu"))
    } else {
        format!("{} {}", secs / 86400, crate::i18n::tr("d ago", "hari lalu"))
    }
}

/// CLI `--version` first line, with the `+build` suffix stripped (Qt did
/// `re.sub(r"\+\w+$", ...)` for the About line).
pub fn strip_build_suffix(v: &str) -> String {
    match v.rsplit_once('+') {
        Some((base, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_alphanumeric()) => {
            base.to_string()
        }
        _ => v.to_string(),
    }
}

/// Parse a version like "0.9.0" into (major, minor, patch), tolerant of a
/// leading "v" and trailing junk.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    // A tag may carry a suffix ("3.16.27-rust"), so only the leading digits
    // of each component count.
    fn num(s: &str) -> Option<u64> {
        s.trim()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    }
    let s = s.trim().trim_start_matches('v');
    let mut it = s.split('.');
    let major = num(it.next()?)?;
    let minor = it.next().and_then(num).unwrap_or(0);
    let patch = it.next().and_then(num).unwrap_or(0);
    Some((major, minor, patch))
}

/// True when `other` is a strictly newer version than `current`.
pub fn is_newer(current: &str, other: &str) -> bool {
    match (parse_version(current), parse_version(other)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    #[test]
    fn rel_time_buckets() {
        let now = Utc::now().fixed_offset();
        let mk = |secs: i64| Some(now - chrono::Duration::seconds(secs));
        assert_eq!(rel_time(mk(10)), "just now");
        assert_eq!(rel_time(mk(60)), "1 min ago");
        assert_eq!(rel_time(mk(3600)), "1 h ago");
        assert_eq!(rel_time(mk(90_000)), "1 d ago");
        assert_eq!(rel_time(None), "");
    }

    #[test]
    fn iso_parse_of_journal_stamp() {
        let dt = parse_iso("2026-10-19T23:22:01+08:00").unwrap();
        assert_eq!(dt.offset().local_minus_utc(), 8 * 3600);
        assert_eq!(dt.hour(), 23);
    }

    #[test]
    fn build_suffix_stripped() {
        assert_eq!(
            strip_build_suffix("proton-drive 0.9.0+official"),
            "proton-drive 0.9.0"
        );
        assert_eq!(strip_build_suffix("0.9.0"), "0.9.0");
    }

    #[test]
    fn newer_version_logic() {
        assert!(is_newer("3.13.2", "3.14.0"));
        assert!(!is_newer("3.14.0", "3.13.2"));
        assert!(!is_newer("3.14.0", "3.14.0"));
        assert!(is_newer("0.9.0", "0.10.0"));
    }

    #[test]
    fn version_suffix_is_ignored() {
        assert_eq!(parse_version("3.16.27-rust"), Some((3, 16, 27)));
        assert!(is_newer("3.16.26", "3.16.27-rust"));
        assert!(!is_newer("3.16.27-rust", "3.16.26"));
        assert_eq!(parse_version("3.16.27"), parse_version("3.16.27-rust"));
    }
    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1037), "1,037");
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
