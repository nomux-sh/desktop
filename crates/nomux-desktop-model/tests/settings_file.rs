//! Changing one line of the settings file, and the readers of the values.

use nomux_desktop_model::appearance::Appearance;
use nomux_desktop_model::notification::NotificationSettings;
use nomux_desktop_model::settings_file::with_entry;
use nomux_desktop_model::update::UpdateSettings;

#[test]
fn a_change_keeps_every_other_line_also_unknown_keys_and_comments() {
    let text = "# my notes\nfuture.key = 42\n\nupdates.check = on\nnotify.done = off\n";
    let changed = with_entry(text, "updates.check", "off");
    assert_eq!(
        changed,
        "# my notes\nfuture.key = 42\n\nupdates.check = off\nnotify.done = off\n"
    );
    assert!(!UpdateSettings::from_text(&changed).check);
    assert!(!NotificationSettings::from_text(&changed).done);
}

#[test]
fn a_key_without_a_line_goes_to_the_end_of_a_file_with_or_without_a_final_newline() {
    assert_eq!(with_entry("", "appearance", "dark"), "appearance = dark\n");
    assert_eq!(
        with_entry("future.key = 1", "appearance", "dark"),
        "future.key = 1\nappearance = dark\n"
    );
    assert_eq!(
        with_entry("# updates.check = on\n", "updates.check", "off"),
        "# updates.check = on\nupdates.check = off\n",
        "a comment is not a line of the key"
    );
}

#[test]
fn the_last_line_of_a_key_is_the_one_that_changes() {
    let text = "notify.done=off\nnotify.done = maybe\n";
    let changed = with_entry(text, "notify.done", "on");
    assert_eq!(changed, "notify.done=off\nnotify.done = on\n");
    assert!(NotificationSettings::from_text(&changed).done);
}

#[test]
fn a_change_keeps_the_line_ending_of_the_line() {
    let changed = with_entry("updates.check = on\r\nx = 1\r\n", "updates.check", "off");
    assert_eq!(changed, "updates.check = off\r\nx = 1\r\n");
}

#[test]
fn the_appearance_is_the_last_valid_value_and_the_option_wins() {
    assert_eq!(Appearance::from_text(""), Appearance::System);
    assert_eq!(
        Appearance::from_text("appearance = dark\n"),
        Appearance::Dark
    );
    assert_eq!(
        Appearance::from_text("appearance = dark\nappearance = bright\n"),
        Appearance::Dark,
        "an invalid value changes nothing"
    );
    assert_eq!(
        Appearance::from_text(&with_entry("appearance = dark\n", "appearance", "light")),
        Appearance::Light
    );
    assert_eq!(
        Appearance::Dark.or_chosen(Appearance::Light),
        Appearance::Dark
    );
    assert_eq!(
        Appearance::System.or_chosen(Appearance::Light),
        Appearance::Light
    );
}
