//! The `key = value` lines of the settings file: reading the values, and
//! changing one value without a change to any other line.

/// The key and the value of each line of `text` that has a `=`. Both are
/// trimmed. A blank line and a line without `=` give nothing.
pub(crate) fn entries(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        Some((key.trim(), value.trim()))
    })
}

/// The keys and the values of the lines of `text` that have `on` or `off`
/// as the value. A line with another value gives nothing.
pub(crate) fn switches(text: &str) -> impl Iterator<Item = (&str, bool)> {
    entries(text).filter_map(|(key, value)| match value {
        "on" => Some((key, true)),
        "off" => Some((key, false)),
        _ => None,
    })
}

/// The value of a switch in the file: `on` or `off`.
#[must_use]
pub fn switch_value(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// `text` with `value` for `key`. The reader uses the last line of a key,
/// thus this replaces the last line of `key` and keeps every other line,
/// also a comment, an unknown key and a blank line. A key that has no line
/// goes to the end.
#[must_use]
pub fn with_entry(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key} = {value}");
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let last = lines.iter().rposition(|line| {
        line.split_once('=')
            .is_some_and(|(found, _)| found.trim() == key)
    });
    let mut changed = String::with_capacity(text.len() + line.len() + 2);
    for (index, old) in lines.iter().enumerate() {
        if Some(index) == last {
            changed.push_str(&line);
            changed.push_str(&old[old.trim_end_matches(['\r', '\n']).len()..]);
        } else {
            changed.push_str(old);
        }
    }
    if last.is_none() {
        if !changed.is_empty() && !changed.ends_with('\n') {
            changed.push('\n');
        }
        changed.push_str(&line);
        changed.push('\n');
    }
    changed
}
