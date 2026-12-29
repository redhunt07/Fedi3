/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Tables, colors and values for a terminal.
use anyhow::{bail, Result};
use serde_json::Value;
use std::io::{IsTerminal, Write};

/// Names, posts and log lines come from strangers: no control characters, which could
/// drive the terminal.
pub fn clean(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

/// Ends quietly when the reader goes away, as in `relayctl logs | head`.
pub fn print(text: &str) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

#[derive(Clone, Copy)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Dim,
    Bold,
}

pub fn paint(tone: Tone, text: &str) -> String {
    let wanted = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    if !wanted {
        return text.to_string();
    }
    let code = match tone {
        Tone::Good => "32",
        Tone::Warn => "33",
        Tone::Bad => "31",
        Tone::Dim => "2",
        Tone::Bold => "1",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

/// Columns as wide as their longest cell. A title that begins with `>` aligns to the right.
pub fn table(titles: &[&str], rows: &[Vec<String>], none: &str) -> String {
    if rows.is_empty() {
        return none.to_string();
    }
    let width = |text: &str| text.chars().count();
    let mut widths: Vec<usize> = titles
        .iter()
        .map(|t| width(t.trim_start_matches('>')))
        .collect();
    for row in rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(width(cell));
        }
    }
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let mut out = String::new();
        for (i, cell) in cells.enumerate() {
            let space = " ".repeat(widths[i] - width(cell));
            if titles[i].starts_with('>') {
                out += &format!("{space}{cell}  ");
            } else {
                out += &format!("{cell}{space}  ");
            }
        }
        out.trim_end().to_string()
    };
    let head = line(&mut titles.iter().map(|t| t.trim_start_matches('>')));
    let mut out = vec![paint(Tone::Dim, &head)];
    out.extend(
        rows.iter()
            .map(|row| line(&mut row.iter().map(String::as_str))),
    );
    out.join("\n")
}

/// `name  value` lines.
pub fn facts(rows: &[(&str, String)]) -> String {
    let widest = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    rows.iter()
        .map(|(name, value)| format!("{}  {value}", paint(Tone::Dim, &format!("{name:<widest$}"))))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn text(value: &Value) -> String {
    match value {
        Value::Null => "-".into(),
        Value::Bool(v) => if *v { "yes" } else { "no" }.into(),
        Value::String(v) if v.trim().is_empty() => "-".into(),
        Value::String(v) => clean(v),
        Value::Array(list) if list.is_empty() => "-".into(),
        Value::Array(list) => list.iter().map(text).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

pub fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let kept: String = text.chars().take(most - 1).collect();
    format!("{kept}…")
}

pub fn number(value: &Value) -> i64 {
    value.as_i64().unwrap_or(0)
}

pub fn bytes(n: i64) -> String {
    let mut n = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB"] {
        if n < 1024.0 {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.0;
    }
    format!("{n:.1} TiB")
}

pub fn span(secs: i64) -> String {
    let secs = secs.max(0);
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86_399 => format!("{}h {}m", secs / 3600, secs / 60 % 60),
        _ => format!("{}d {}h", secs / 86_400, secs / 3600 % 24),
    }
}

pub fn ago(value: &Value) -> String {
    match value.as_i64() {
        Some(ms) if ms > 0 => {
            let secs = (now_ms() - ms) / 1000;
            if secs < 0 {
                format!("in {}", span(-secs))
            } else {
                format!("{} ago", span(secs))
            }
        }
        _ => "never".into(),
    }
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

static LOCAL_OFFSET: std::sync::OnceLock<time::UtcOffset> = std::sync::OnceLock::new();

/// Reads the time zone of this computer. Call it before any thread starts:
/// on Unix the zone cannot be read safely afterwards, and times would show
/// in UTC.
pub fn read_local_offset() {
    let _ =
        LOCAL_OFFSET.set(time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC));
}

/// `format` is a `time` format description, such as `[hour]:[minute]`.
pub fn local_time(ms: i64, format: &str) -> String {
    let offset = LOCAL_OFFSET.get().copied().unwrap_or(time::UtcOffset::UTC);
    let Ok(at) = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000) else {
        return String::new();
    };
    time::format_description::parse_borrowed::<2>(format)
        .ok()
        .and_then(|format| at.to_offset(offset).format(&format).ok())
        .unwrap_or_default()
}

/// One character per value; a gap where there is no data.
pub fn sparkline(values: &[Option<i64>]) -> String {
    const LEVELS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let top = values.iter().flatten().copied().max().unwrap_or(0).max(1);
    values
        .iter()
        .map(|value| match value {
            None => ' ',
            Some(v) => LEVELS[(v.max(&0) * 7 / top) as usize],
        })
        .collect()
}

pub fn confirm(question: &str, yes: bool) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!("this needs a confirmation: add --yes");
    }
    eprint!("{question} Type yes to go on: ");
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    if answer.trim().eq_ignore_ascii_case("yes") {
        Ok(())
    } else {
        bail!("nothing was changed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strangers_cannot_drive_the_terminal() {
        assert_eq!(clean("a\x1b[2Jb\nc\u{202e}d"), "a [2Jb cd");
    }

    #[test]
    fn columns_are_aligned() {
        let rows = [
            vec!["è".to_string(), "5".to_string()],
            vec!["alice".to_string(), "1234".to_string()],
        ];
        assert_eq!(
            table(&["NAME", ">WAIT"], &rows, "none"),
            "NAME   WAIT\nè         5\nalice  1234"
        );
        assert_eq!(table(&["NAME"], &[], "none"), "none");
    }

    #[test]
    fn values_are_short() {
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(span(90_000), "1d 1h");
        assert_eq!(sparkline(&[Some(0), None, Some(7)]), "▁ █");
        assert_eq!(shorten("abcdef", 4), "abc…");
    }

    #[test]
    fn times_are_written_in_the_asked_shape() {
        // No zone was read here, so the time is shown in UTC.
        let ms = 1_798_444_800_000; // 2026-12-28 08:00:00 UTC
        assert_eq!(
            local_time(ms, "[year]-[month]-[day] [hour]:[minute]"),
            "2026-12-28 08:00"
        );
        assert_eq!(
            local_time(ms, "[month]-[day] [hour]:[minute]:[second]"),
            "12-28 08:00:00"
        );
    }
}
