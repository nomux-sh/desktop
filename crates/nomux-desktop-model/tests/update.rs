//! The rules of the update: which release is newer, when to check, the
//! checksum and what the update tells about the sessions.

use std::time::Duration;

use nomux_desktop_model::Version;
use nomux_desktop_model::update::{
    CHECK_INTERVAL, CheckSchedule, Release, UpdateSettings, checksum_matches, confirmation_text,
    expected_checksum, image_name, newest, session_effect,
};

fn version(text: &str) -> Version {
    Version::parse(text).expect("a test version")
}

fn release(text: &str, prerelease: bool) -> Release {
    Release {
        version: version(text),
        notes_url: format!("https://example.test/{text}"),
        prerelease,
        assets: Vec::new(),
    }
}

#[test]
fn a_newer_release_is_an_update_and_the_same_or_older_one_is_not() {
    let releases = [release("0.1.0", true), release("0.1.1", true)];
    let found = newest(&releases, version("0.1.0"));
    assert_eq!(found.map(|found| found.version), Some(version("0.1.1")));
    assert_eq!(newest(&releases, version("0.1.1")), None);
    assert_eq!(newest(&releases, version("0.2.0")), None);
}

#[test]
fn the_newest_release_wins_by_its_numbers() {
    let releases = [
        release("0.9.0", true),
        release("0.10.0", true),
        release("0.2.0", true),
    ];
    let found = newest(&releases, version("0.1.0"));
    assert_eq!(found.map(|found| found.version), Some(version("0.10.0")));
}

#[test]
fn a_pre_release_counts_only_while_the_app_is_a_0_version() {
    let releases = [release("1.1.0", true), release("1.0.5", false)];
    assert_eq!(
        newest(&releases, version("0.9.0")).map(|found| found.version),
        Some(version("1.1.0"))
    );
    assert_eq!(
        newest(&releases, version("1.0.0")).map(|found| found.version),
        Some(version("1.0.5"))
    );
}

#[test]
fn the_check_is_due_at_the_start_and_then_after_24_hours() {
    const HOUR_MS: u64 = 3_600_000;
    let mut schedule = CheckSchedule::new();
    assert_eq!(schedule.wait(5 * HOUR_MS), Duration::ZERO);
    schedule.record(5 * HOUR_MS);
    assert_eq!(schedule.wait(5 * HOUR_MS), CHECK_INTERVAL);
    assert_eq!(
        schedule.wait(20 * HOUR_MS),
        CHECK_INTERVAL - Duration::from_secs(15 * 3600)
    );
    assert_eq!(schedule.wait(29 * HOUR_MS), Duration::ZERO);
    assert_eq!(schedule.wait(100 * HOUR_MS), Duration::ZERO);
}

#[test]
fn a_clock_that_goes_back_does_not_stretch_the_wait() {
    let mut schedule = CheckSchedule::new();
    schedule.record(10_000_000);
    assert_eq!(schedule.wait(1_000), CHECK_INTERVAL);
}

#[test]
fn the_setting_turns_the_check_off() {
    assert!(UpdateSettings::from_text("").check);
    assert!(UpdateSettings::from_text("notify.done = off\n").check);
    assert!(!UpdateSettings::from_text("updates.check = off\n").check);
    assert!(UpdateSettings::from_text("updates.check = on\n").check);
    // A value that is not on or off changes nothing: the check stays on.
    assert!(UpdateSettings::from_text("updates.check = never\n").check);
}

const CHECKSUM: &str = "6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d";

#[test]
fn the_checksum_of_a_file_is_read_from_the_sums_file() {
    let sums = format!(
        "{CHECKSUM}  nomux-0.1.1-macos-arm64.dmg\n{} *nomux-0.1.1-linux-x86_64.tar.gz\n",
        "a".repeat(64)
    );
    assert_eq!(
        expected_checksum(&sums, "nomux-0.1.1-macos-arm64.dmg"),
        Some(CHECKSUM)
    );
    assert_eq!(
        expected_checksum(&sums, "nomux-0.1.1-linux-x86_64.tar.gz"),
        Some("a".repeat(64).as_str())
    );
    // A name that is only the end of another name is not the file.
    assert_eq!(expected_checksum(&sums, "arm64.dmg"), None);
}

#[test]
fn a_wrong_or_malformed_checksum_does_not_match() {
    assert!(checksum_matches(CHECKSUM, CHECKSUM));
    assert!(checksum_matches(CHECKSUM, &CHECKSUM.to_uppercase()));
    assert!(!checksum_matches(CHECKSUM, &"0".repeat(64)));
    assert!(!checksum_matches("", ""));
    assert!(!checksum_matches("abc", "abc"));
}

#[test]
fn the_image_has_the_name_that_the_packaging_writes() {
    assert_eq!(
        image_name(version("0.1.1"), "arm64"),
        "nomux-0.1.1-macos-arm64.dmg"
    );
}

#[test]
fn the_text_before_the_update_says_that_the_sessions_keep_running() {
    assert_eq!(session_effect(Some(7)), "All 7 sessions keep running.");
    assert_eq!(session_effect(Some(1)), "Your session keeps running.");
    assert_eq!(session_effect(Some(0)), "No session is running.");
    assert_eq!(
        session_effect(None),
        "The number of sessions is not known. Your sessions keep running."
    );
    let text = confirmation_text(version("0.1.1"), Some(2));
    assert!(text.contains("nomux 0.1.1"));
    assert!(text.ends_with("All 2 sessions keep running."));
}
