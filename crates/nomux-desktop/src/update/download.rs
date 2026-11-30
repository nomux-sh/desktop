//! The disk image of a release, checked against `SHA256SUMS`.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use nomux_desktop_model::update::{Release, checksum_matches, expected_checksum, image_name};
use sha2::{Digest, Sha256};

use super::curl;
use super::source::Source;

const SUMS_NAME: &str = "SHA256SUMS";

/// Downloads the disk image of `release` for this computer into `directory`
/// and returns its path. A file that does not match its line in `SHA256SUMS`
/// is deleted and gives an error: nothing of it is used.
pub(super) fn fetch_image(
    source: &Source,
    release: &Release,
    directory: &Path,
) -> Result<PathBuf, String> {
    let name = image_name(release.version, architecture());
    let image = release
        .asset(&name)
        .ok_or_else(|| format!("The release {} has no file {name}.", release.version))?;
    let sums = release
        .asset(SUMS_NAME)
        .ok_or_else(|| format!("The release {} has no {SUMS_NAME}.", release.version))?;
    for url in [&image.url, &sums.url] {
        if !source.allows_download(url) {
            return Err(format!(
                "The address {url} is not a file of a nomux release."
            ));
        }
    }
    let sums_text = curl::fetch_text(source, &sums.url)?;
    let expected = expected_checksum(&sums_text, &name)
        .ok_or_else(|| format!("{SUMS_NAME} has no line for {name}."))?;
    let path = directory.join(&name);
    curl::download(source, &image.url, &path)?;
    let actual = sha256_hex(&path)?;
    if checksum_matches(expected, &actual) {
        return Ok(path);
    }
    let _ = std::fs::remove_file(&path);
    Err(format!(
        "The checksum of {name} does not match {SUMS_NAME}. The file was deleted. \
         The app was not changed."
    ))
}

/// The name of the architecture in the file names of the release.
fn architecture() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    }
}

fn sha256_hex(path: &Path) -> Result<String, String> {
    let read_failure = |error: std::io::Error| format!("The download cannot be read: {error}");
    let mut file = File::open(path).map_err(read_failure)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let count = file.read(&mut buffer).map_err(read_failure)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_of_a_file_is_its_sha256() {
        let path = std::env::temp_dir().join(format!("nomux-sha256-test-{}", std::process::id()));
        std::fs::write(&path, "abc").expect("a test file");
        let checksum = sha256_hex(&path);
        std::fs::remove_file(&path).expect("remove the test file");
        assert_eq!(
            checksum.as_deref(),
            Ok("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }
}
