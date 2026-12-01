//! The extension packages that the app carries.

use std::path::PathBuf;

use nomux_client::{Client, ClientError, ExtensionPackage};

use crate::onboarding::search::bundled_package;

/// The directory of the package `package` in the app.
pub(super) fn directory(package: &str, label: &str) -> Result<PathBuf, ClientError> {
    std::env::current_exe()
        .ok()
        .and_then(|executable| bundled_package(package, &executable))
        .ok_or_else(|| {
            ClientError::Failed(format!(
                "this build has no package of the extension for {label}. Install it with \
                 `nomux ext install {package}`."
            ))
        })
}

/// What the manifest of the package asks for. The daemon installs nothing.
pub(super) async fn inspect(
    client: &mut Client,
    package: &str,
    label: &str,
) -> Result<(PathBuf, ExtensionPackage), ClientError> {
    let directory = directory(package, label)?;
    let inspected = client.inspect_extension(&directory).await?;
    Ok((directory, inspected))
}
