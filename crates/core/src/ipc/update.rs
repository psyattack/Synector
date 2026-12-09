//! Release metadata exchanged by the daemon, the GUI and the CLI over IPC.
//!
//! The updater that produces and consumes these values lives in `synector-platform`, but the
//! shapes travel on the wire, so they belong to the protocol crate: the daemon announces an
//! available update with [`ReleaseInfo`] and the GUI renders it without linking the downloader.

use serde::{Deserialize, Serialize};

/// One file published with a GitHub release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase SHA-256 hex digest reported by the GitHub API for the asset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// How this copy of Synector was put on disk, which decides how an update is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    /// A stand-alone executable: the update replaces the file in place.
    Portable,
    /// Files placed by the Inno Setup installer: the update runs the new setup silently.
    Installed,
}

impl InstallMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Portable => "portable",
            Self::Installed => "installed",
        }
    }
}

/// The GitHub release the updater offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub name: String,
    pub body: String,
    pub html_url: String,
    /// `Synector-v<version>-Windows-x64.zip` — used by portable copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portable: Option<UpdateAsset>,
    /// `Synector-Setup-<version>-Windows-x64.exe` — used by installed copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installer: Option<UpdateAsset>,
}

impl ReleaseInfo {
    /// Picks the asset that matches how the application is installed. An installed copy never
    /// falls back to the portable archive: replacing a single file there would leave the
    /// uninstaller metadata and shortcuts out of date.
    pub fn asset_for_mode(&self, mode: InstallMode) -> Option<&UpdateAsset> {
        match mode {
            InstallMode::Portable => self.portable.as_ref(),
            InstallMode::Installed => self.installer.as_ref(),
        }
    }
}
