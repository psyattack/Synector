//! Inline rule icons: capture from a file, decode for display, and materialise an `.ico` for
//! Windows shortcuts.
//!
//! A rule stores its icon inside itself (`Rule::custom_icon`), so the rule file, the daemon state
//! and a `SYN1:` share code all carry it. Every capture path funnels through here — the icon
//! picker, the daemon's automatic process icon and the shortcut writer — so they agree on the
//! size and the format. Icons are small on purpose: [`CAPTURE_ICON_SIZE`] pixels encoded as PNG,
//! which is already compressed, so no second compressor is involved.

use std::path::Path;

use base64::prelude::*;
use image::{ImageEncoder, RgbaImage};
use sha2::{Digest, Sha256};

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO, HICON};

use crate::models::{RuleIcon, MAX_RULE_ICON_PNG_BYTES};

/// Longest edge of a captured icon. The rule card draws 18–26 px and the inspector tile 38 px,
/// so 48 px also survives 150–200 % display scaling.
pub(crate) const CAPTURE_ICON_SIZE: u32 = 48;

/// Upper bound for a decoded image source. Shell containers (`exe`/`dll`/`lnk`) are exempt: only
/// their icon resource is read, so an executable's size says nothing about the work done.
const MAX_ICON_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

/// Longest source image edge the picker accepts. A larger image is not an icon source; rejecting it
/// before decoding keeps a photo from allocating a full-size bitmap on the UI thread.
const MAX_ICON_SOURCE_DIMENSION: u32 = 4096;

/// Decoder allocation ceiling for an accepted source image.
const MAX_ICON_SOURCE_ALLOC: u64 = 96 * 1024 * 1024;

/// Captures `path` into a portable icon: shell containers (`exe`/`dll`/`lnk`) are read through
/// the Win32 icon extractor, image containers (including `ico`) through the image decoder.
pub(crate) fn capture_from_path(path: &Path) -> Result<RuleIcon, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("cannot read the icon source: {error}"))?;
    if !metadata.is_file() {
        return Err("the icon source is not a file".to_string());
    }

    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let rgba = if is_shell_icon_container(&extension) {
        // A shell container may be a multi-hundred-megabyte executable; its size is irrelevant,
        // because only the icon resource is read.
        shell_icon_rgba(&path.to_string_lossy())
            .ok_or_else(|| "the file does not contain an icon".to_string())?
    } else {
        if metadata.len() > MAX_ICON_SOURCE_BYTES {
            return Err("the icon source is too large".to_string());
        }
        let mut reader = image::ImageReader::open(path)
            .map_err(|error| format!("cannot read the image: {error}"))?
            .with_guessed_format()
            .map_err(|error| format!("cannot identify the image format: {error}"))?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_ICON_SOURCE_DIMENSION);
        limits.max_image_height = Some(MAX_ICON_SOURCE_DIMENSION);
        limits.max_alloc = Some(MAX_ICON_SOURCE_ALLOC);
        reader.limits(limits);
        reader
            .decode()
            .map_err(|error| format!("cannot decode the image: {error}"))?
            .to_rgba8()
    };

    let (width, height) = rgba.dimensions();
    let thumbnail = if width > CAPTURE_ICON_SIZE || height > CAPTURE_ICON_SIZE {
        image::imageops::thumbnail(&rgba, CAPTURE_ICON_SIZE, CAPTURE_ICON_SIZE)
    } else {
        rgba
    };
    let (width, height) = thumbnail.dimensions();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            thumbnail.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| format!("cannot encode the icon: {error}"))?;
    if png.len() > MAX_RULE_ICON_PNG_BYTES {
        return Err("the icon is too large".to_string());
    }

    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(RuleIcon {
        png: BASE64_STANDARD.encode(&png),
        name,
    })
}

/// Decodes an inline icon back to pixels. The shared validator has already bounded the payload;
/// a hand-edited rule that bypassed it still fails here with `Err` instead of panicking.
pub(crate) fn decode_png(icon: &RuleIcon) -> Result<RgbaImage, String> {
    let bytes = BASE64_STANDARD
        .decode(icon.png.as_bytes())
        .map_err(|_| "the icon is not valid base64".to_string())?;
    image::load_from_memory(&bytes)
        .map(|image| image.to_rgba8())
        .map_err(|error| format!("cannot decode the icon: {error}"))
}

/// Stable content hash of an inline icon, used as the texture-cache key and as the derived
/// `.ico` file name. Content addressing means the same icon never decodes or writes twice.
pub(crate) fn content_hash(icon: &RuleIcon) -> String {
    let digest = Sha256::digest(icon.png.as_bytes());
    format!("{:016x}", u64::from_be_bytes(digest[..8].try_into().unwrap_or_default()))
}

/// Writes (once) an `.ico` for the Windows shortcut API and returns its path. Shortcuts take an
/// icon *file*, so the inline PNG is materialised in a derived cache next to the config; the
/// file is host-local and never part of the portable rule.
pub(crate) fn shortcut_icon_file(icon: &RuleIcon) -> Option<String> {
    let rgba = decode_png(icon).ok()?;
    let directory = crate::config::AppConfig::config_dir().join("shortcut_icons");
    std::fs::create_dir_all(&directory).ok()?;
    let path = directory.join(format!("{}.ico", content_hash(icon)));
    if path.exists() {
        return Some(path.to_string_lossy().to_string());
    }

    let mut bytes = Vec::new();
    image::codecs::ico::IcoEncoder::new(&mut bytes)
        .write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    crate::config::write_bytes_atomic(&path, &bytes).ok()?;
    Some(path.to_string_lossy().to_string())
}

/// True when a file is a binary icon container: the shell extractor owns these and the file
/// bytes are never fed to the image decoder.
pub(crate) fn is_shell_icon_container(extension: &str) -> bool {
    matches!(extension, "exe" | "dll" | "lnk")
}

// ---------------------------------------------------------------------------
// Win32 extraction
// ---------------------------------------------------------------------------

/// Extracts the first icon of a shell container as RGBA pixels.
pub(crate) fn shell_icon_rgba(path: &str) -> Option<RgbaImage> {
    unsafe {
        let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut large_icon = HICON::default();
        let mut small_icon = HICON::default();
        let count = ExtractIconExW(
            PCWSTR(path_w.as_ptr()),
            0,
            Some(&mut large_icon),
            Some(&mut small_icon),
            1,
        );
        if count > 0 {
            let hicon = if !large_icon.is_invalid() {
                if !small_icon.is_invalid() {
                    let _ = DestroyIcon(small_icon);
                }
                large_icon
            } else if !small_icon.is_invalid() {
                small_icon
            } else {
                return None;
            };

            let result = hicon_to_rgba(hicon);
            let _ = DestroyIcon(hicon);
            return result;
        }
    }
    None
}

/// Converts an icon handle to RGBA pixels. The caller keeps ownership of `hicon`.
///
/// # Safety
/// `hicon` must be a valid icon handle for the duration of the call.
pub(crate) unsafe fn hicon_to_rgba(hicon: HICON) -> Option<RgbaImage> {
    let mut icon_info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut icon_info).is_err() {
        return None;
    }

    let hdc_screen = GetDC(None);
    let hdc_mem = CreateCompatibleDC(Some(hdc_screen));

    let hbm = if !icon_info.hbmColor.is_invalid() {
        icon_info.hbmColor
    } else {
        icon_info.hbmMask
    };

    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(
        hbm.into(),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut _),
    ) == 0
    {
        release_icon_bitmaps(&icon_info);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        return None;
    }

    let width = bm.bmWidth;
    let height = if icon_info.hbmColor.is_invalid() {
        bm.bmHeight / 2
    } else {
        bm.bmHeight
    };

    if width <= 0 || height <= 0 {
        release_icon_bitmaps(&icon_info);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        return None;
    }

    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = width;
    bmi.bmiHeader.biHeight = -height; // Top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;

    let mut buf = vec![0u8; (width * height * 4) as usize];

    let lines = GetDIBits(
        hdc_mem,
        hbm,
        0,
        height as u32,
        Some(buf.as_mut_ptr() as *mut _),
        &mut bmi,
        DIB_RGB_COLORS,
    );

    if lines == 0 {
        release_icon_bitmaps(&icon_info);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        return None;
    }

    // Convert BGRA to RGBA.
    for pixel in buf.as_chunks_mut::<4>().0 {
        let b = pixel[0];
        let r = pixel[2];
        pixel[0] = r;
        pixel[2] = b;
    }

    // 24-bit and 16-bit Win32 icons carry an all-zero alpha channel; the AND mask is the only
    // transparency they have, so it must be applied when the colour bitmap has no alpha.
    let has_alpha = buf.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
    if !has_alpha {
        let mut mask_applied = false;
        if !icon_info.hbmMask.is_invalid() {
            let mut mask_bmi: BITMAPINFO = std::mem::zeroed();
            mask_bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            mask_bmi.bmiHeader.biWidth = width;
            mask_bmi.bmiHeader.biHeight = -height;
            mask_bmi.bmiHeader.biPlanes = 1;
            mask_bmi.bmiHeader.biBitCount = 32;
            mask_bmi.bmiHeader.biCompression = BI_RGB.0;
            let mut mask_buf = vec![0u8; (width * height * 4) as usize];
            let mask_lines = GetDIBits(
                hdc_mem,
                icon_info.hbmMask,
                0,
                height as u32,
                Some(mask_buf.as_mut_ptr() as *mut _),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            );
            if mask_lines > 0 {
                for (pixel, mask_pixel) in buf
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(mask_buf.as_chunks::<4>().0.iter())
                {
                    // AND mask bit is 0 for opaque content, non-zero for transparent.
                    pixel[3] = if mask_pixel[0] == 0 { 255 } else { 0 };
                }
                mask_applied = true;
            }
        }
        if !mask_applied {
            for pixel in buf.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
        }
    }

    release_icon_bitmaps(&icon_info);
    let _ = DeleteDC(hdc_mem);
    ReleaseDC(None, hdc_screen);

    RgbaImage::from_raw(width as u32, height as u32, buf)
}

/// Frees the colour and mask bitmaps created by `GetIconInfo`.
///
/// # Safety
/// Must only be called for `icon_info` returned by `GetIconInfo` and only once.
unsafe fn release_icon_bitmaps(icon_info: &ICONINFO) {
    if !icon_info.hbmColor.is_invalid() {
        let _ = DeleteObject(icon_info.hbmColor.into());
    }
    if !icon_info.hbmMask.is_invalid() {
        let _ = DeleteObject(icon_info.hbmMask.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::rule_icon_errors;

    /// A valid 1×1 PNG produced by an image encoder; enough for the format checks.
    const SAMPLE_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAANSURBVBhXY0ibeeY/AAX/Ast5DvLLAAAAAElFTkSuQmCC";

    fn sample_icon() -> RuleIcon {
        RuleIcon {
            png: SAMPLE_PNG.into(),
            name: "probe.ico".into(),
        }
    }

    fn capture_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "synector-rule-icon-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn capture_resizes_and_stays_within_the_validator() {
        let dir = capture_dir("capture");
        let path = dir.join("probe.png");
        image::RgbaImage::from_pixel(96, 64, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .expect("save source image");

        let icon = capture_from_path(&path).expect("capture");
        assert_eq!(icon.name, "probe.png");
        assert!(
            rule_icon_errors(&icon).is_empty(),
            "{:?}",
            rule_icon_errors(&icon)
        );
        let rgba = decode_png(&icon).expect("decode the capture");
        assert!(rgba.width() <= CAPTURE_ICON_SIZE);
        assert!(rgba.height() <= CAPTURE_ICON_SIZE);
        assert_eq!(content_hash(&icon), content_hash(&icon.clone()));
        assert_eq!(icon, capture_from_path(&path).expect("a repeated capture is stable"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_rejects_a_missing_source() {
        let missing = std::env::temp_dir().join("synector-rule-icon-missing.png");
        let _ = std::fs::remove_file(&missing);
        assert!(capture_from_path(&missing).is_err());
    }

    #[test]
    fn validation_rejects_bad_icon_payloads() {
        let mut icon = sample_icon();
        assert!(rule_icon_errors(&icon).is_empty());

        icon.png = "not base64!!".into();
        assert!(rule_icon_errors(&icon).iter().any(|error| error.contains("base64")));

        icon.png = BASE64_STANDARD.encode(b"GIF89a not a png");
        assert!(rule_icon_errors(&icon).iter().any(|error| error.contains("PNG")));

        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &vec![0u8; 65 * 4],
                65,
                1,
                image::ExtendedColorType::Rgba8,
            )
            .expect("encode a wide PNG");
        icon.png = BASE64_STANDARD.encode(&png);
        assert!(rule_icon_errors(&icon).iter().any(|error| error.contains("64x64")));

        icon.png = "A".repeat(20_000);
        assert!(rule_icon_errors(&icon).iter().any(|error| error.contains("limit")));
    }

    #[test]
    fn shortcut_icon_file_is_written_once_and_reused() {
        let icon = sample_icon();
        let first = shortcut_icon_file(&icon).expect("write the shortcut icon");
        assert!(first.ends_with(".ico"), "{first}");
        let size = std::fs::metadata(&first).expect("written icon").len();
        assert!(size > 0);

        let second = shortcut_icon_file(&icon).expect("reuse the shortcut icon");
        assert_eq!(second, first);
        assert_eq!(std::fs::metadata(&second).expect("reused icon").len(), size);
    }

    #[test]
    fn shell_icon_containers_are_extracted_not_decoded() {
        for extension in ["exe", "dll", "lnk"] {
            assert!(is_shell_icon_container(extension), "{extension}");
        }
        for extension in ["png", "ico", "bmp", "jpg"] {
            assert!(!is_shell_icon_container(extension), "{extension}");
        }
    }
}
