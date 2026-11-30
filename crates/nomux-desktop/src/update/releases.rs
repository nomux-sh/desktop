//! The list of the releases from the API of GitHub.

use nomux_desktop_model::Version;
use nomux_desktop_model::update::{Asset, Release};
use serde_json::Value;

use super::curl;
use super::source::Source;

/// The published releases of the client. A draft and a release with a tag
/// that is not a version are left out.
pub(super) fn fetch(source: &Source) -> Result<Vec<Release>, String> {
    let text = curl::fetch_text(source, &source.releases_url)?;
    parse(&text)
}

fn parse(text: &str) -> Result<Vec<Release>, String> {
    let list: Value = serde_json::from_str(text)
        .map_err(|error| format!("The list of releases is not readable: {error}"))?;
    let entries = list
        .as_array()
        .ok_or("The list of releases is not a list.")?;
    Ok(entries.iter().filter_map(release).collect())
}

fn release(entry: &Value) -> Option<Release> {
    if entry["draft"].as_bool().unwrap_or(false) {
        return None;
    }
    Some(Release {
        version: Version::parse(entry["tag_name"].as_str()?)?,
        notes_url: entry["html_url"].as_str()?.to_owned(),
        prerelease: entry["prerelease"].as_bool().unwrap_or(false),
        assets: entry["assets"]
            .as_array()
            .map(|assets| assets.iter().filter_map(asset).collect())
            .unwrap_or_default(),
    })
}

fn asset(entry: &Value) -> Option<Asset> {
    Some(Asset {
        name: entry["name"].as_str()?.to_owned(),
        url: entry["browser_download_url"].as_str()?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"[
        {"tag_name": "v0.1.1", "html_url": "https://example.test/v0.1.1", "prerelease": true,
         "draft": false, "assets": [
            {"name": "SHA256SUMS", "browser_download_url": "https://example.test/sums"},
            {"name": "no-address"}]},
        {"tag_name": "v0.2.0", "html_url": "https://example.test/v0.2.0", "draft": true},
        {"tag_name": "nightly", "html_url": "https://example.test/nightly"}
    ]"#;

    #[test]
    fn the_list_has_the_releases_that_have_a_version_and_are_no_draft() {
        let releases = parse(LIST).expect("a list");
        assert_eq!(releases.len(), 1);
        let release = &releases[0];
        assert_eq!(release.version.to_string(), "0.1.1");
        assert!(release.prerelease);
        assert_eq!(release.notes_url, "https://example.test/v0.1.1");
        assert_eq!(release.assets.len(), 1);
        assert_eq!(
            release.asset("SHA256SUMS").map(|asset| asset.url.as_str()),
            Some("https://example.test/sums")
        );
    }

    #[test]
    fn an_answer_that_is_no_list_is_an_error() {
        assert!(parse("{\"message\": \"rate limit\"}").is_err());
        assert!(parse("not json").is_err());
    }
}
