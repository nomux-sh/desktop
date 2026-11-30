//! Product versions.

use nomux_desktop_model::Version;

#[test]
fn parses_the_forms_of_a_version() {
    let expected = Version::parse("0.5.0");
    assert!(expected.is_some());
    assert_eq!(Version::parse("v0.5.0"), expected);
    assert_eq!(Version::parse(" 0.5.0-rc.1+build "), expected);
    assert_eq!(Version::parse("0.5"), None);
    assert_eq!(Version::parse("0.5.0.1"), None);
    assert_eq!(Version::parse("latest"), None);
}

#[test]
fn compares_the_numbers_not_the_text() {
    let older = Version::parse("0.9.12").unwrap();
    let newer = Version::parse("0.10.2").unwrap();
    assert!(older < newer);
    assert_eq!(newer.to_string(), "0.10.2");
}
