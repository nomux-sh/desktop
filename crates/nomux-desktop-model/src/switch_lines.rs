//! The `key = on` and `key = off` lines of the settings file.

/// The keys and the values of the lines of `text` that have `on` or `off`
/// as the value. A blank line, a line without `=` and a line with another
/// value give nothing.
pub(crate) fn switches(text: &str) -> impl Iterator<Item = (&str, bool)> {
    text.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        let value = match value.trim() {
            "on" => true,
            "off" => false,
            _ => return None,
        };
        Some((key.trim(), value))
    })
}
