//! Share exchange files: the same payload as raw rules JSON, package JSON or a `SYN1:` code.
//!
//! The code path is the compact clipboard form; a file carries one of the JSON shapes or the
//! code text. Import never trusts the extension: [`detect_and_parse`] classifies the content and
//! hands it to the one decoder the clipboard path already uses, so a file cannot accept anything
//! a pasted code would reject.

use crate::models::{MacroPreset, OverlayDefinition};

use super::assets::strip_overlay_asset_paths;
use super::decode::validate_payload_limits;
use super::encode::{compress_and_encode, push_warning};
use super::format::{ShareError, ShareWarning, SHARE_PREFIX, SHARE_VERSION, MAX_CODE_CHARS};
use super::payload::SharePayload;

/// How a share exchange is stored in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareFileFormat {
    /// A JSON array of rules; the format `--rules-export` writes and `--rules-apply` reads.
    RulesJson,
    /// A JSON `SharePayload`: rules plus the library entries they reference (or a library only).
    PackageJson,
    /// The compact `SYN1:` text code.
    Code,
}

impl ShareFileFormat {
    /// Extension without the dot, for file dialogs and default names.
    pub fn extension(self) -> &'static str {
        match self {
            Self::RulesJson | Self::PackageJson => "json",
            Self::Code => "txt",
        }
    }

    /// Extensions the native file dialog offers for this format.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::RulesJson | Self::PackageJson => &["json"],
            Self::Code => &["txt"],
        }
    }

    /// True when the format can carry a library without rules.
    pub fn carries_library_only(self) -> bool {
        !matches!(self, Self::RulesJson)
    }
}

/// A decoded exchange item together with the format it was stored in.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedShare {
    pub payload: SharePayload,
    pub format: ShareFileFormat,
}

/// Builds a package for a hand-picked library: no rules, only the chosen overlays and presets.
/// Sender-local image paths are dropped exactly like they are for rules, with the same warning.
pub fn library_payload(
    overlays: Vec<OverlayDefinition>,
    presets: Vec<MacroPreset>,
) -> (SharePayload, Vec<ShareWarning>) {
    let mut warnings = Vec::new();
    let overlays = overlays
        .into_iter()
        .map(|mut overlay| {
            if strip_overlay_asset_paths(&mut overlay) {
                push_warning(&mut warnings, ShareWarning::OverlayAssetDropped);
            }
            overlay
        })
        .collect();
    let payload = SharePayload {
        version: SHARE_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        created_at: chrono::Local::now().to_rfc3339(),
        rules: Vec::new(),
        overlays,
        macro_presets: presets,
    };
    (payload, warnings)
}

/// Renders a payload in one file format, with the trailing newline a text file wants.
pub fn render(payload: &SharePayload, format: ShareFileFormat) -> Result<String, ShareError> {
    validate_payload_limits(payload)?;
    if payload.rules.is_empty() && payload.overlays.is_empty() && payload.macro_presets.is_empty() {
        return Err(ShareError::EmptyPayload);
    }
    let json_error = |_| ShareError::InvalidPayload;
    match format {
        ShareFileFormat::RulesJson => {
            if payload.rules.is_empty() {
                return Err(ShareError::EmptyPayload);
            }
            let json = serde_json::to_string_pretty(&payload.rules).map_err(json_error)?;
            Ok(format!("{json}\n"))
        }
        ShareFileFormat::PackageJson => {
            let json = serde_json::to_string_pretty(payload).map_err(json_error)?;
            Ok(format!("{json}\n"))
        }
        ShareFileFormat::Code => compress_and_encode(payload).map(|code| format!("{code}\n")),
    }
}

/// Detects the format of input text and decodes it into a payload. Codes, package JSON and raw
/// rules JSON are all accepted; the extension of the file does not matter.
pub fn detect_and_parse(text: &str) -> Result<ParsedShare, ShareError> {
    let clean = text.trim().trim_matches('`').trim_matches('"').trim();
    if clean.is_empty() {
        return Err(ShareError::EmptyInput);
    }
    if clean.len() > MAX_CODE_CHARS {
        return Err(ShareError::CodeTooLong);
    }
    if clean.starts_with(SHARE_PREFIX) {
        let payload = crate::sharing::decode_and_decompress(clean)?;
        return Ok(ParsedShare {
            payload,
            format: ShareFileFormat::Code,
        });
    }
    if clean.starts_with("PH1:") {
        return Err(ShareError::LegacyFormat);
    }

    let value: serde_json::Value =
        serde_json::from_str(clean).map_err(|_| ShareError::UnrecognizedFormat)?;
    let format = match &value {
        serde_json::Value::Array(_) => ShareFileFormat::RulesJson,
        serde_json::Value::Object(object) if object.contains_key("rules") => {
            ShareFileFormat::PackageJson
        }
        serde_json::Value::Object(_) => ShareFileFormat::RulesJson,
        _ => return Err(ShareError::UnrecognizedFormat),
    };
    let payload = crate::sharing::decode_and_decompress(clean)?;
    Ok(ParsedShare { payload, format })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sharing::payload::fixtures::{overlay, preset, sample_rule};
    use crate::sharing::{build_payload, ShareError};

    fn fixture_payload() -> SharePayload {
        let (payload, _) = build_payload(vec![sample_rule("file_rule")], &[overlay("hud")], &[preset("p1")]);
        payload
    }

    #[test]
    fn every_format_round_trips_through_detection() {
        let payload = fixture_payload();
        for (format, expected) in [
            (ShareFileFormat::RulesJson, ShareFileFormat::RulesJson),
            (ShareFileFormat::PackageJson, ShareFileFormat::PackageJson),
            (ShareFileFormat::Code, ShareFileFormat::Code),
        ] {
            let text = render(&payload, format).expect("render");
            let parsed = detect_and_parse(&text).expect("detect");
            assert_eq!(parsed.format, expected, "the content decides the format");
            assert_eq!(parsed.payload.rules.len(), 1);
            assert_eq!(parsed.payload.rules[0].id, "file_rule");
        }
    }

    #[test]
    fn raw_rules_json_carries_rules_only() {
        let payload = fixture_payload();
        let text = render(&payload, ShareFileFormat::RulesJson).expect("render");
        let parsed = detect_and_parse(&text).expect("detect");
        assert_eq!(parsed.format, ShareFileFormat::RulesJson);
        assert_eq!(parsed.payload.rules.len(), 1);
        assert!(parsed.payload.overlays.is_empty(), "the rules file is rules only");
        assert!(parsed.payload.macro_presets.is_empty());
    }

    #[test]
    fn a_library_package_needs_no_rules() {
        let (payload, warnings) = library_payload(vec![overlay("hud")], vec![preset("p1")]);
        assert!(payload.rules.is_empty());
        assert_eq!(payload.overlays.len(), 1);
        assert_eq!(payload.macro_presets.len(), 1);
        let text = render(&payload, ShareFileFormat::PackageJson).expect("render");
        let parsed = detect_and_parse(&text).expect("detect");
        assert_eq!(parsed.format, ShareFileFormat::PackageJson);
        assert!(parsed.payload.rules.is_empty());
        assert_eq!(parsed.payload.overlays[0].id, "hud");
        assert!(warnings.is_empty(), "fixtures carry no local asset paths");
    }

    #[test]
    fn library_export_drops_sender_local_assets() {
        let mut with_asset = overlay("asset");
        with_asset.elements = vec![crate::models::OverlayElement::Image {
            id: "img".into(),
            path: "C:\\Users\\Sender\\hud.png".into(),
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
            opacity: 1.0,
            lock_aspect: true,
            rotation: 0.0,
            on_click: None,
        }];
        let (payload, warnings) = library_payload(vec![with_asset], Vec::new());
        assert!(warnings.contains(&ShareWarning::OverlayAssetDropped));
        let crate::models::OverlayElement::Image { path, .. } = &payload.overlays[0].elements[0] else {
            panic!("the fixture element is an image");
        };
        assert!(path.is_empty(), "a sender-local path must not travel");
    }

    #[test]
    fn garbage_and_versions_are_rejected() {
        assert_eq!(detect_and_parse(""), Err(ShareError::EmptyInput));
        assert_eq!(
            detect_and_parse("just some text"),
            Err(ShareError::UnrecognizedFormat)
        );
        assert_eq!(
            detect_and_parse("PH1:abc"),
            Err(ShareError::LegacyFormat)
        );
        assert_eq!(
            detect_and_parse("[[[["),
            Err(ShareError::UnrecognizedFormat)
        );

        let newer = r#"{"version":99,"rules":[]}"#;
        assert_eq!(
            detect_and_parse(newer),
            Err(ShareError::UnsupportedVersion(99))
        );
    }

    #[test]
    fn an_empty_library_payload_is_rejected() {
        let (payload, _) = library_payload(Vec::new(), Vec::new());
        assert_eq!(
            render(&payload, ShareFileFormat::PackageJson),
            Err(ShareError::EmptyPayload)
        );
    }

    #[test]
    fn rules_json_matches_the_cli_export_shape() {
        let payload = fixture_payload();
        let text = render(&payload, ShareFileFormat::RulesJson).expect("render");
        let value: serde_json::Value = serde_json::from_str(&text).expect("a JSON array");
        let array = value.as_array().expect("the export is an array of rules");
        assert_eq!(array.len(), 1);
        assert_eq!(array[0]["id"], "file_rule");
        assert!(
            text.ends_with('\n'),
            "a text file ends with a newline"
        );
    }
}
