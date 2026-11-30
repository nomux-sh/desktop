//! The check of a downloaded file against the `SHA256SUMS` of a release.

/// The checksum that `sums` (the text of `SHA256SUMS`) has for the file
/// `name`. A line is the checksum, a space, a space or `*`, and the name.
#[must_use]
pub fn expected_checksum<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (checksum, file) = line.split_once(' ')?;
        (file.trim_start_matches([' ', '*']) == name).then_some(checksum)
    })
}

/// `true` if `actual` and `expected` are the same SHA-256 checksum. The
/// case of the letters does not count. A text that is not 64 hexadecimal
/// digits never matches.
#[must_use]
pub fn checksum_matches(expected: &str, actual: &str) -> bool {
    let is_checksum = |text: &str| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
    is_checksum(expected) && is_checksum(actual) && expected.eq_ignore_ascii_case(actual)
}
