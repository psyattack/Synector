//! Win32 process icon extraction and GPU texture caching.
//!
//! Extraction (OpenProcess / ExtractIconExW / GDI conversion) runs on a worker thread
//! so the first paint of a long process list does not stall the UI thread. Requested
//! keys are queued once, the queue is bounded, and a failed load is cached as `None`
//! so a permanent failure (icon-less binary, inaccessible process) is never retried.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::ExtractIconExW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

/// Extractions kept in flight at once: the picker fills its list over a few frames
/// instead of queueing every visible row's Win32 work in one paint.
const MAX_ICON_LOADS_IN_FLIGHT: usize = 8;

/// Hard bound on the worker request channel.
const ICON_REQUEST_QUEUE: usize = 16;

/// Decoded inline rule icons kept in GPU memory. Icons are content-addressed, so an entry
/// survives edits until the rule's icon actually changes; the cap bounds a long editing session.
const RULE_ICON_CACHE_LIMIT: usize = 256;

struct IconLoadResult {
    key: String,
    texture_name: String,
    image: Option<ColorImage>,
}

enum IconLoadRequest {
    Process {
        key: String,
        texture_name: String,
        pid: u32,
        name: String,
    },
    Path {
        key: String,
        texture_name: String,
        path: String,
    },
}

impl IconLoadRequest {
    fn key(&self) -> &str {
        match self {
            Self::Process { key, .. } | Self::Path { key, .. } => key,
        }
    }
}

pub struct ProcessIconCache {
    cache: HashMap<String, Option<TextureHandle>>,
    /// Inline rule icons, keyed by content hash: the same icon is decoded and uploaded once.
    rule_icons: HashMap<String, Option<TextureHandle>>,
    pending: HashSet<String>,
    requests: SyncSender<IconLoadRequest>,
    results: Receiver<IconLoadResult>,
}

impl Default for ProcessIconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessIconCache {
    pub fn new() -> Self {
        let (requests, request_rx) = mpsc::sync_channel::<IconLoadRequest>(ICON_REQUEST_QUEUE);
        let (result_tx, results) = mpsc::channel::<IconLoadResult>();
        let _ = std::thread::Builder::new()
            .name("synector-icon-loader".to_owned())
            .spawn(move || icon_worker(request_rx, result_tx));
        Self {
            cache: HashMap::new(),
            rule_icons: HashMap::new(),
            pending: HashSet::new(),
            requests,
            results,
        }
    }

    pub fn get_icon(&mut self, ctx: &Context, pid: u32, name: &str) -> Option<&TextureHandle> {
        let key = name.to_lowercase();
        self.collect_ready(ctx);
        if !self.cache.contains_key(&key) && !self.pending.contains(&key) {
            self.enqueue(IconLoadRequest::Process {
                texture_name: format!("proc_icon_{}", name),
                key: key.clone(),
                pid,
                name: name.to_owned(),
            });
        }
        self.cache.get(&key).and_then(|opt| opt.as_ref())
    }

    pub fn get_icon_from_path(&mut self, ctx: &Context, path: &str) -> Option<&TextureHandle> {
        let key = format!("path:{}", path.to_lowercase());
        self.collect_ready(ctx);
        if !self.cache.contains_key(&key) && !self.pending.contains(&key) {
            self.enqueue(IconLoadRequest::Path {
                texture_name: format!("path_icon_{}", path),
                key: key.clone(),
                path: path.to_owned(),
            });
        }
        self.cache.get(&key).and_then(|opt| opt.as_ref())
    }

    pub fn get_app_icon(&mut self, ctx: &Context) -> Option<&TextureHandle> {
        let key = "__app_logo_icon__".to_string();
        self.collect_ready(ctx);
        if !self.cache.contains_key(&key) {
            let loaded = load_embedded_app_icon(ctx);
            self.cache.insert(key.clone(), loaded);
        }
        self.cache.get(&key).and_then(|opt| opt.as_ref())
    }

    /// Texture for an inline rule icon. The key is the icon's content hash, so the same icon is
    /// decoded and uploaded once even while the user edits the rule. A failed decode is cached as
    /// `None` so a broken icon paints the default glyph instead of retrying every frame.
    pub fn get_rule_icon(
        &mut self,
        ctx: &Context,
        icon: &synector_core::models::RuleIcon,
    ) -> Option<&TextureHandle> {
        let key = synector_platform::rule_icon::content_hash(icon);
        if !self.rule_icons.contains_key(&key) {
            if self.rule_icons.len() >= RULE_ICON_CACHE_LIMIT {
                self.rule_icons.clear();
            }
            let texture = synector_platform::rule_icon::decode_png(icon)
                .ok()
                .map(|rgba| ctx.load_texture(format!("rule_icon_{key}"), color_image(rgba), TextureOptions::LINEAR));
            self.rule_icons.insert(key.clone(), texture);
        }
        self.rule_icons.get(&key).and_then(|opt| opt.as_ref())
    }

    /// Moves finished worker results into GPU textures. A failed load is stored as
    /// `None`, which both hides the placeholder and marks the key as permanently done.
    fn collect_ready(&mut self, ctx: &Context) {
        while let Ok(result) = self.results.try_recv() {
            self.pending.remove(&result.key);
            let texture = result
                .image
                .map(|image| ctx.load_texture(result.texture_name, image, TextureOptions::LINEAR));
            self.cache.insert(result.key, texture);
        }
    }

    fn enqueue(&mut self, request: IconLoadRequest) {
        let key = request.key().to_owned();
        if self.pending.len() >= MAX_ICON_LOADS_IN_FLIGHT || self.pending.contains(&key) {
            return;
        }
        match self.requests.try_send(request) {
            Ok(()) => {
                self.pending.insert(key);
            }
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

fn icon_worker(requests: Receiver<IconLoadRequest>, results: mpsc::Sender<IconLoadResult>) {
    while let Ok(request) = requests.recv() {
        let result = match request {
            IconLoadRequest::Process {
                key,
                texture_name,
                pid,
                name,
            } => IconLoadResult {
                key,
                texture_name,
                image: load_process_image(pid, &name),
            },
            IconLoadRequest::Path {
                key,
                texture_name,
                path,
            } => IconLoadResult {
                key,
                texture_name,
                image: load_path_image(&path),
            },
        };
        if results.send(result).is_err() {
            break;
        }
    }
}

fn load_embedded_app_icon(ctx: &Context) -> Option<TextureHandle> {
    const APP_PNG: &[u8] = include_bytes!("../../../../assets/logo.png");
    if let Ok(img) = image::load_from_memory(APP_PNG) {
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let pixels = rgba.into_raw();
        let color_image = ColorImage::from_rgba_unmultiplied(size, &pixels);
        Some(ctx.load_texture("app_logo_icon", color_image, TextureOptions::LINEAR))
    } else {
        None
    }
}

fn load_process_image(pid: u32, name: &str) -> Option<ColorImage> {
    #[cfg(windows)]
    {
        extract_process_icon(pid, name)
    }
}

/// Loads a display texture source from a file: shell containers and `.ico` go through the
/// shared Win32 extractor, image containers through the decoder, with one shell fallback.
fn load_path_image(path: &str) -> Option<ColorImage> {
    let path_buf = Path::new(path);
    if !path_buf.exists() {
        return None;
    }

    let ext = path_buf
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let shell_only = synector_platform::rule_icon::is_shell_icon_container(&ext);

    if shell_only || ext == "ico" {
        if let Some(rgba) = synector_platform::rule_icon::shell_icon_rgba(path) {
            return Some(color_image(rgba));
        }
        if shell_only {
            return None;
        }
    }

    if let Ok(img) = image::open(path_buf) {
        return Some(color_image(img.to_rgba8()));
    }

    // A single shell extraction fallback for non-container paths whose image decoding failed;
    // there is deliberately no second attempt.
    if !shell_only && ext != "ico" {
        return synector_platform::rule_icon::shell_icon_rgba(path).map(color_image);
    }

    None
}

/// The 64 px display texture shared by every icon source; larger bitmaps are thumbnailed once.
fn color_image(rgba: image::RgbaImage) -> ColorImage {
    let final_img = if rgba.width() > 64 || rgba.height() > 64 {
        image::imageops::thumbnail(&rgba, 64, 64)
    } else {
        rgba
    };
    let (width, height) = final_img.dimensions();
    ColorImage::from_rgba_unmultiplied([width as usize, height as usize], final_img.as_raw())
}

#[cfg(windows)]
fn extract_process_icon(pid: u32, name: &str) -> Option<ColorImage> {
    unsafe {
        let hicon = get_process_hicon(pid, name)?;
        let rgba = synector_platform::rule_icon::hicon_to_rgba(hicon);
        let _ = DestroyIcon(hicon);
        rgba.map(color_image)
    }
}

#[cfg(windows)]
unsafe fn get_process_hicon(pid: u32, name: &str) -> Option<HICON> {
    // 1. Try to query full executable path from PID
    let mut exe_path: Option<String> = None;
    if let Ok(h_proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        if QueryFullProcessImageNameW(
            h_proc,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok()
        {
            exe_path = Some(String::from_utf16_lossy(&buf[..size as usize]));
        }
        let _ = CloseHandle(h_proc);
    }

    // 2. Extract 16x16 icon from path
    if let Some(path) = exe_path {
        let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut small_icon = HICON::default();
        let count = ExtractIconExW(PCWSTR(path_w.as_ptr()), 0, None, Some(&mut small_icon), 1);
        if count > 0 && !small_icon.is_invalid() {
            return Some(small_icon);
        }
    }

    // 3. Fallback: Check System32
    let sys_root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"));
    let sys32_candidate = sys_root.join("System32").join(name);
    if sys32_candidate.exists() {
        let path_w: Vec<u16> = sys32_candidate.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let mut small_icon = HICON::default();
        let count = ExtractIconExW(PCWSTR(path_w.as_ptr()), 0, None, Some(&mut small_icon), 1);
        if count > 0 && !small_icon.is_invalid() {
            return Some(small_icon);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inline_rule_icon_is_decoded_once_and_failures_are_cached() {
        let ctx = Context::default();
        let mut cache = ProcessIconCache::new();
        let icon = synector_core::models::RuleIcon {
            png: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAANSURBVBhXY0ibeeY/AAX/Ast5DvLLAAAAAElFTkSuQmCC".into(),
            name: "probe.ico".into(),
        };

        assert!(
            cache.get_rule_icon(&ctx, &icon).is_some(),
            "a valid inline icon must decode"
        );
        assert_eq!(cache.rule_icons.len(), 1);
        let _ = cache.get_rule_icon(&ctx, &icon);
        assert_eq!(cache.rule_icons.len(), 1, "the same icon must not decode twice");

        let broken = synector_core::models::RuleIcon {
            png: "not base64".into(),
            ..icon
        };
        assert!(cache.get_rule_icon(&ctx, &broken).is_none());
        assert!(
            cache
                .rule_icons
                .contains_key(&synector_platform::rule_icon::content_hash(&broken)),
            "a failed decode must be cached as None"
        );
    }

    #[test]
    fn test_icon_request_queue_is_bounded_and_deduplicated() {
        let mut cache = ProcessIconCache::new();
        let missing = |index: usize| {
            format!(
                "{}synector-icon-test-{}-{}.png",
                std::env::temp_dir().display(),
                std::process::id(),
                index
            )
        };
        let enqueue_missing = |cache: &mut ProcessIconCache, index: usize| {
            let path = missing(index);
            cache.enqueue(IconLoadRequest::Path {
                key: format!("path:{}", path),
                texture_name: format!("path_icon_{}", path),
                path,
            });
        };

        enqueue_missing(&mut cache, 0);
        assert_eq!(cache.pending.len(), 1);
        enqueue_missing(&mut cache, 0);
        assert_eq!(cache.pending.len(), 1, "the same key must not be queued twice");

        for index in 1..(MAX_ICON_LOADS_IN_FLIGHT * 3) {
            enqueue_missing(&mut cache, index);
        }
        assert_eq!(cache.pending.len(), MAX_ICON_LOADS_IN_FLIGHT);
        assert!(cache.cache.is_empty());
    }

    #[test]
    fn test_failed_icon_load_is_cached_and_not_retried() {
        let ctx = Context::default();
        let mut cache = ProcessIconCache::new();
        let path = format!(
            "{}synector-icon-test-missing-{}.png",
            std::env::temp_dir().display(),
            std::process::id()
        );
        let key = format!("path:{}", path.to_lowercase());

        assert!(cache.get_icon_from_path(&ctx, &path).is_none());
        assert!(cache.pending.contains(&key));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while cache.pending.contains(&key) && std::time::Instant::now() < deadline {
            cache.collect_ready(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!cache.pending.contains(&key), "worker did not finish the load");
        assert!(
            matches!(cache.cache.get(&key), Some(None)),
            "a failed load must be cached as None"
        );

        assert!(cache.get_icon_from_path(&ctx, &path).is_none());
        assert!(
            !cache.pending.contains(&key),
            "a cached failure must not be retried"
        );
    }
}
