use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Cursor, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use cosmic::{
    Element,
    app::{Core, Task},
    applet,
    cctk::sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer},
    iced::{
        Alignment, Background, Border, Color, ContentFit, Event, Font, Length, Limits, Shadow, Size,
        Subscription,
        event::{PlatformSpecific, wayland},
        keyboard::{self, Key, Modifiers, key::Named},
        platform_specific::runtime::wayland::{
            CornerRadius,
            layer_surface::{IcedMargin, IcedOutput, SctkLayerSurfaceSettings},
        },
        stream,
        widget::{operation, scrollable::RelativeOffset},
        window,
    },
    surface, theme,
    widget::{self, button, column, icon, image as img_widget, row, scrollable, space, text, text_input},
};
use cosmic_applet_aurora::charts::{
    COL_AMBER, COL_EMERALD, COL_MUTED, COL_SAPPHIRE, COL_SKY, COL_VIOLET, ICON_CLIPBOARD,
    ICON_CLOSE, ICON_EXTERNAL, ICON_EYE, ICON_FILE, ICON_IMAGE, ICON_LINK, ICON_PAUSE, ICON_PIN,
    ICON_PLAY, ICON_SAVE, frosted_card, tinted_icon,
};
use futures::{SinkExt, StreamExt};
use image::{ImageFormat, imageops::FilterType};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const APPLET_APP_ID: &str = "io.github.aurora.ClipboardApplet";
const OVERLAY_APP_ID: &str = "io.github.aurora.ClipboardOverlay";
const MAX_UNPINNED_TOTAL: usize = 60;
const MAX_UNPINNED_IMAGES: usize = 30;
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_IMAGE_INPUT_BYTES: usize = 16 * 1024 * 1024;
const MAX_UNPINNED_IMAGE_CACHE_BYTES: u64 = 100 * 1024 * 1024;
const THUMB_MAX_W: u32 = 380;
const THUMB_MAX_H: u32 = 128;
const OVERLAY_WIDTH: u32 = 440;
const OVERLAY_HEIGHT: u32 = 548;
const POPOVER_WIDTH: f32 = 376.0;

fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let dir = base.join("aurora-controls");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn applet_sync_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("aurora-clipboard.sock")
}

fn overlay_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("aurora-clipboard-overlay.sock")
}

fn pause_flag_path() -> PathBuf {
    runtime_dir().join("clipboard_paused")
}

fn last_self_copy_path() -> PathBuf {
    runtime_dir().join("clipboard_last_copy")
}

fn state_dir() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_default();
            PathBuf::from(home).join(".local/state")
        });
    base.join("aurora-controls")
}

fn store_path() -> PathBuf {
    state_dir().join("clipboard.json")
}

fn images_dir() -> PathBuf {
    state_dir().join("clipboard-images")
}

fn image_path_for(hash: &str) -> PathBuf {
    images_dir().join(format!("{hash}.png"))
}

fn thumb_path_for(hash: &str) -> PathBuf {
    images_dir().join(format!("{hash}.thumb.png"))
}

fn is_capture_paused() -> bool {
    pause_flag_path().exists()
}

fn set_capture_paused(paused: bool) {
    let p = pause_flag_path();
    if paused {
        let _ = fs::write(&p, b"1");
        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
    } else {
        let _ = fs::remove_file(&p);
    }
}

fn record_self_copy(hash: &str) {
    let p = last_self_copy_path();
    let payload = format!("{}|{}", now_epoch(), hash);
    if fs::write(&p, payload).is_ok() {
        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
    }
}

fn is_recent_self_copy(hash: &str) -> bool {
    let p = last_self_copy_path();
    let Ok(raw) = fs::read_to_string(&p) else {
        return false;
    };
    let Some((ts_str, stored_hash)) = raw.trim().split_once('|') else {
        return false;
    };
    let Ok(ts) = ts_str.parse::<u64>() else {
        return false;
    };
    if stored_hash == hash && now_epoch().saturating_sub(ts) <= 3 {
        let _ = fs::remove_file(&p);
        true
    } else {
        false
    }
}

fn notify_applet_reload() {
    if let Ok(mut stream) = UnixStream::connect(applet_sync_socket_path()) {
        let _ = stream.write_all(b"reload");
    }
}

fn main() -> cosmic::iced::Result {
    if std::env::args().any(|a| a == "--toggle") {
        let sock = overlay_socket_path();
        if let Ok(mut stream) = UnixStream::connect(&sock) {
            let _ = stream.write_all(b"close");
            return Ok(());
        }
        let _ = fs::remove_file(&sock);
        let settings = cosmic::app::Settings::default()
            .no_main_window(true)
            .is_daemon(true)
            .transparent(true)
            .client_decorations(false);
        return cosmic::app::run::<ClipboardOverlay>(settings, ());
    }
    cosmic::applet::run::<ClipboardApplet>(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    All,
    Text,
    Images,
    Links,
    Pinned,
}

impl Category {
    const ALL: [Self; 5] = [Self::All, Self::Text, Self::Images, Self::Links, Self::Pinned];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Text => "Text",
            Self::Images => "Images",
            Self::Links => "Links",
            Self::Pinned => "Pinned",
        }
    }

    fn cycle(self, delta: isize) -> Self {
        let idx = Self::ALL.iter().position(|&c| c == self).unwrap_or(0) as isize;
        let next = (idx + delta).rem_euclid(Self::ALL.len() as isize) as usize;
        Self::ALL[next]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ClipKind {
    Text {
        text: String,
    },
    Link {
        url: String,
        domain: String,
    },
    Color {
        raw: String,
        r: u8,
        g: u8,
        b: u8,
    },
    Files {
        uris: Vec<String>,
        names: Vec<String>,
    },
    Image {
        width: u32,
        height: u32,
        bytes: u64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ClipEntry {
    id: u64,
    #[serde(flatten)]
    kind: ClipKind,
    #[serde(default)]
    hash: String,
    pinned: bool,
    ts: u64,
}

#[derive(Debug, Clone)]
enum CapturedClip {
    Typed { kind: ClipKind, hash: String },
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sha256_short(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn parse_color_token(raw: &str) -> Option<(u8, u8, u8)> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 3 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some((r, g, b));
        }
        if (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some((r, g, b));
        }
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgb(")
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let r = parts[0].parse::<u8>().ok()?;
            let g = parts[1].parse::<u8>().ok()?;
            let b = parts[2].parse::<u8>().ok()?;
            return Some((r, g, b));
        }
    }
    None
}

fn extract_link_domain(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.contains(char::is_whitespace) || trimmed.len() > 2048 {
        return None;
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let host_port = rest.split(['/', '?', '#']).next()?;
    let host = host_port.split('@').next_back()?.split(':').next()?;
    if host.is_empty() || (!host.contains('.') && host != "localhost") {
        return None;
    }
    Some(host.strip_prefix("www.").unwrap_or(host).to_string())
}

fn classify_text(text: String) -> (ClipKind, String) {
    let hash = sha256_short(text.as_bytes());
    let trimmed = text.trim();
    if let Some((r, g, b)) = parse_color_token(trimmed) {
        return (
            ClipKind::Color {
                raw: trimmed.to_string(),
                r,
                g,
                b,
            },
            hash,
        );
    }
    if let Some(domain) = extract_link_domain(trimmed) {
        return (
            ClipKind::Link {
                url: trimmed.to_string(),
                domain,
            },
            hash,
        );
    }
    (ClipKind::Text { text }, hash)
}

fn decode_percent(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_file_uris(raw: &str) -> Option<(Vec<String>, Vec<String>)> {
    let mut uris = Vec::new();
    let mut names = Vec::new();
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(rest) = l.strip_prefix("file://") {
            let decoded = decode_percent(rest);
            let name = Path::new(&decoded)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(decoded);
            uris.push(l.to_string());
            names.push(name);
        }
    }
    if uris.is_empty() {
        None
    } else {
        Some((uris, names))
    }
}

fn entry_primary_text(entry: &ClipEntry) -> String {
    match &entry.kind {
        ClipKind::Text { text } => text.clone(),
        ClipKind::Link { url, .. } => url.clone(),
        ClipKind::Color { raw, .. } => raw.clone(),
        ClipKind::Files { uris, .. } => uris
            .iter()
            .map(|u| decode_percent(u.strip_prefix("file://").unwrap_or(u)))
            .collect::<Vec<_>>()
            .join("\n"),
        ClipKind::Image { .. } => image_path_for(&entry.hash).to_string_lossy().into_owned(),
    }
}

fn load_entries_from(path: &Path) -> Vec<ClipEntry> {
    let Ok(data) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut entries: Vec<ClipEntry> = match serde_json::from_str::<Vec<ClipEntry>>(&data) {
        Ok(mut list) => {
            for e in &mut list {
                if e.hash.is_empty() {
                    e.hash = sha256_short(entry_primary_text(e).as_bytes());
                }
            }
            list
        }
        Err(_) => {
            // Backward-compatible migration from v1 clipboard.json (`{id, text, pinned, ts}`)
            let Ok(raw_items) = serde_json::from_str::<Vec<serde_json::Value>>(&data) else {
                return Vec::new();
            };
            raw_items
                .into_iter()
                .filter_map(|v| {
                    if let Ok(mut parsed) = serde_json::from_value::<ClipEntry>(v.clone()) {
                        if parsed.hash.is_empty() {
                            parsed.hash = sha256_short(entry_primary_text(&parsed).as_bytes());
                        }
                        return Some(parsed);
                    }
                    let id = v.get("id")?.as_u64()?;
                    let text = v.get("text")?.as_str()?.to_string();
                    let pinned = v.get("pinned").and_then(|b| b.as_bool()).unwrap_or(false);
                    let ts = v.get("ts").and_then(|n| n.as_u64()).unwrap_or(0);
                    let (kind, hash) = classify_text(text);
                    Some(ClipEntry {
                        id,
                        kind,
                        hash,
                        pinned,
                        ts,
                    })
                })
                .collect()
        }
    };

    // Drop any Image entries whose backing PNG was manually deleted externally
    entries.retain(|e| match &e.kind {
        ClipKind::Image { .. } => image_path_for(&e.hash).exists(),
        _ => true,
    });

    sort_and_trim_entries(&mut entries);
    entries
}

fn load_entries() -> Vec<ClipEntry> {
    load_entries_from(&store_path())
}

fn sort_and_trim_entries(entries: &mut Vec<ClipEntry>) {
    entries.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.ts.cmp(&a.ts)));

    let mut unpinned_total = 0usize;
    let mut unpinned_images = 0usize;
    let mut unpinned_image_bytes = 0u64;

    entries.retain(|e| {
        if e.pinned {
            return true;
        }
        unpinned_total += 1;
        if unpinned_total > MAX_UNPINNED_TOTAL {
            return false;
        }
        if let ClipKind::Image { bytes, .. } = e.kind {
            unpinned_images += 1;
            unpinned_image_bytes = unpinned_image_bytes.saturating_add(bytes);
            if unpinned_images > MAX_UNPINNED_IMAGES
                || unpinned_image_bytes > MAX_UNPINNED_IMAGE_CACHE_BYTES
            {
                return false;
            }
        }
        true
    });
}

fn gc_image_cache_in(dir: &Path, entries: &[ClipEntry]) {
    let live_hashes: HashSet<&str> = entries
        .iter()
        .filter_map(|e| match e.kind {
            ClipKind::Image { .. } => Some(e.hash.as_str()),
            _ => None,
        })
        .collect();

    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let hash = fname
            .strip_suffix(".thumb.png")
            .or_else(|| fname.strip_suffix(".png"));
        if let Some(h) = hash
            && !live_hashes.contains(h)
        {
            let _ = fs::remove_file(&path);
        }
    }
}

fn save_entries(entries: &[ClipEntry]) {
    let path = store_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if let Ok(json) = serde_json::to_string(entries)
        && fs::write(&tmp, json).is_ok()
    {
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        let _ = fs::rename(&tmp, &path);
    }
    gc_image_cache_in(&images_dir(), entries);
}

fn store_image_blob(raw_bytes: &[u8]) -> Option<CapturedClip> {
    if raw_bytes.is_empty() || raw_bytes.len() > MAX_IMAGE_INPUT_BYTES {
        return None;
    }
    let decoded = image::load_from_memory(raw_bytes).ok()?;
    let width = decoded.width();
    let height = decoded.height();
    if width == 0 || height == 0 {
        return None;
    }

    // Re-encode to lossless PNG only if the input isn't already PNG, saving CPU on screenshots!
    let is_png = raw_bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let png_bytes: Vec<u8> = if is_png {
        raw_bytes.to_vec()
    } else {
        let mut buf = Cursor::new(Vec::new());
        decoded.write_to(&mut buf, ImageFormat::Png).ok()?;
        buf.into_inner()
    };

    let hash = sha256_short(&png_bytes);
    if is_recent_self_copy(&hash) {
        return None;
    }

    let dir = images_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));

    let full_path = dir.join(format!("{hash}.png"));
    if !full_path.exists() {
        let tmp = dir.join(format!("{hash}.png.tmp.{}", std::process::id()));
        fs::write(&tmp, &png_bytes).ok()?;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        fs::rename(&tmp, &full_path).ok()?;
    }

    let thumb_path = dir.join(format!("{hash}.thumb.png"));
    if !thumb_path.exists() {
        let thumb = if width > THUMB_MAX_W || height > THUMB_MAX_H {
            decoded.resize(THUMB_MAX_W, THUMB_MAX_H, FilterType::Triangle)
        } else {
            decoded
        };
        let mut tbuf = Cursor::new(Vec::new());
        if thumb.write_to(&mut tbuf, ImageFormat::Png).is_ok() {
            let tmp = dir.join(format!("{hash}.thumb.tmp.{}", std::process::id()));
            if fs::write(&tmp, tbuf.into_inner()).is_ok() {
                let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
                let _ = fs::rename(&tmp, &thumb_path);
            }
        }
    }

    Some(CapturedClip::Typed {
        kind: ClipKind::Image {
            width,
            height,
            bytes: png_bytes.len() as u64,
        },
        hash,
    })
}

fn copy_bytes_to_wayland(mime: &str, data: &[u8]) {
    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(data);
        }
        let _ = child.wait();
    }
}

fn copy_entry_to_wayland(entry: &ClipEntry, plain_only: bool) {
    if plain_only {
        let plain = entry_primary_text(entry).trim().to_string();
        let h = sha256_short(plain.as_bytes());
        record_self_copy(&h);
        copy_bytes_to_wayland("text/plain;charset=utf-8", plain.as_bytes());
        return;
    }

    record_self_copy(&entry.hash);
    match &entry.kind {
        ClipKind::Image { .. } => {
            if let Ok(bytes) = fs::read(image_path_for(&entry.hash)) {
                copy_bytes_to_wayland("image/png", &bytes);
            }
        }
        ClipKind::Files { uris, .. } => {
            let payload = format!("{}\r\n", uris.join("\r\n"));
            copy_bytes_to_wayland("text/uri-list", payload.as_bytes());
        }
        ClipKind::Text { text } => {
            copy_bytes_to_wayland("text/plain;charset=utf-8", text.as_bytes());
        }
        ClipKind::Link { url, .. } => {
            copy_bytes_to_wayland("text/plain;charset=utf-8", url.as_bytes());
        }
        ClipKind::Color { raw, .. } => {
            copy_bytes_to_wayland("text/plain;charset=utf-8", raw.as_bytes());
        }
    }
}

fn open_external(target: &str) {
    let _ = Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn save_image_to_pictures(hash: &str) -> Option<PathBuf> {
    let src = image_path_for(hash);
    if !src.exists() {
        return None;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let out_dir = home.join("Pictures").join("Clipboard");
    fs::create_dir_all(&out_dir).ok()?;
    let dest = out_dir.join(format!("clip-{}-{}.png", now_epoch(), &hash[..8.min(hash.len())]));
    fs::copy(&src, &dest).ok()?;
    let _ = Command::new("notify-send")
        .args([
            "-a",
            "Clipboard",
            "Image Saved",
            &dest.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    Some(dest)
}

fn capture_safe_clipboard() -> Option<CapturedClip> {
    if is_capture_paused() {
        return None;
    }

    let types_out = Command::new("wl-paste")
        .arg("--list-types")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !types_out.status.success() {
        return None;
    }

    let raw_types = String::from_utf8_lossy(&types_out.stdout);
    let types_vec: Vec<String> = raw_types
        .lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty())
        .collect();

    // Password-manager protection: ignore Bitwarden, KeePassXC, and any sensitive hints
    if types_vec.iter().any(|t| {
        t.contains("x-kde-passwordmanagerhint")
            || t.contains("password")
            || t.contains("bitwarden")
            || t.contains("keepass")
            || t.contains("sensitive")
    }) {
        return None;
    }

    let preferred_img_mime = ["image/png", "image/webp", "image/jpeg", "image/bmp"]
        .into_iter()
        .find(|m| types_vec.iter().any(|t| t == m));
    let has_uri_list = types_vec.iter().any(|t| t == "text/uri-list");
    let has_plain_text = types_vec
        .iter()
        .any(|t| t.starts_with("text/plain") || t == "utf8_string");

    // 1. Files copied from COSMIC Files (or any Wayland file manager)
    if has_uri_list && preferred_img_mime.is_none() {
        if let Ok(out) = Command::new("wl-paste")
            .args(["--no-newline", "--type", "text/uri-list"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            && out.status.success()
            && !out.stdout.is_empty()
            && out.stdout.len() <= MAX_TEXT_BYTES
            && let Ok(raw) = String::from_utf8(out.stdout)
            && let Some((uris, names)) = parse_file_uris(&raw)
        {
            let hash = sha256_short(uris.join("\n").as_bytes());
            if is_recent_self_copy(&hash) {
                return None;
            }
            return Some(CapturedClip::Typed {
                kind: ClipKind::Files { uris, names },
                hash,
            });
        }
    }

    // 2. Images (screenshots, browser "Copy Image", image editors, Figma, etc.)
    if let Some(img_mime) = preferred_img_mime {
        let should_capture_image = if !has_plain_text {
            true
        } else {
            // Some browsers offer both image/png AND a single URL/empty string as text/plain on Copy Image
            let txt = Command::new("wl-paste")
                .args(["--no-newline", "--type", "text/plain;charset=utf-8"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .unwrap_or_default();
            txt.trim().is_empty()
        };

        if should_capture_image {
            if let Ok(out) = Command::new("wl-paste")
                .args(["--type", img_mime])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                && out.status.success()
                && !out.stdout.is_empty()
                && out.stdout.len() <= MAX_IMAGE_INPUT_BYTES
            {
                return store_image_blob(&out.stdout);
            }
        }
    }

    // 3. Plain text (auto-classified into Color / Link / Text)
    if !has_plain_text {
        return None;
    }

    let out = Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .or_else(|| {
            Command::new("wl-paste")
                .arg("--no-newline")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()
        })?;

    if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > MAX_TEXT_BYTES {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    if s.trim().is_empty() {
        return None;
    }

    let (kind, hash) = classify_text(s);
    if is_recent_self_copy(&hash) {
        return None;
    }
    Some(CapturedClip::Typed { kind, hash })
}

/// Pure event-driven Wayland clipboard watcher (`wl-paste --watch`, 0 polling, 0.0 cs/s idle).
/// Uses `wl-clipboard 2.3+`'s `CLIPBOARD_STATE` so sensitive/clear/nil selections are skipped immediately.
fn clipboard_subscription() -> Subscription<CapturedClip> {
    Subscription::run(|| {
        stream::channel(
            16,
            |mut output: futures::channel::mpsc::Sender<CapturedClip>| async move {
                let (mut tx, mut rx) = futures::channel::mpsc::channel::<CapturedClip>(16);

                thread::spawn(move || {
                    loop {
                        let mut child = match Command::new("wl-paste")
                            .args([
                                "--watch",
                                "sh",
                                "-c",
                                r#"printf '%s\n' "${CLIPBOARD_STATE:-data}""#,
                            ])
                            .stdin(Stdio::null())
                            .stdout(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn()
                        {
                            Ok(c) => c,
                            Err(_) => {
                                thread::sleep(Duration::from_secs(5));
                                continue;
                            }
                        };

                        let Some(stdout) = child.stdout.take() else {
                            let _ = child.kill();
                            let _ = child.wait();
                            thread::sleep(Duration::from_secs(5));
                            continue;
                        };

                        let reader = BufReader::new(stdout);
                        for line in reader.lines() {
                            let Ok(state) = line else {
                                break;
                            };
                            if state.trim() != "data" {
                                continue;
                            }
                            if let Some(clip) = capture_safe_clipboard()
                                && futures::executor::block_on(tx.send(clip)).is_err()
                            {
                                let _ = child.kill();
                                let _ = child.wait();
                                return;
                            }
                        }

                        let _ = child.kill();
                        let _ = child.wait();
                        thread::sleep(Duration::from_secs(2));
                    }
                });

                while let Some(clip) = rx.next().await {
                    if output.send(clip).await.is_err() {
                        break;
                    }
                }
            },
        )
    })
}

/// Event-driven Unix socket listener (0% idle CPU) for reload / close pings.
fn socket_signal_subscription(path: PathBuf) -> Subscription<()> {
    Subscription::run_with(path, |path| {
        let path = path.clone();
        stream::channel(
            8,
            move |mut output: futures::channel::mpsc::Sender<()>| async move {
                let (mut tx, mut rx) = futures::channel::mpsc::channel::<()>(8);

                thread::spawn(move || {
                    let _ = fs::remove_file(&path);
                    let Ok(listener) = UnixListener::bind(&path) else {
                        return;
                    };
                    let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));

                    for conn in listener.incoming() {
                        let Ok(mut stream) = conn else {
                            continue;
                        };
                        let mut buf = [0u8; 16];
                        let _ = stream.read(&mut buf);
                        if futures::executor::block_on(tx.send(())).is_err() {
                            let _ = fs::remove_file(&path);
                            return;
                        }
                    }
                });

                while rx.next().await.is_some() {
                    if output.send(()).await.is_err() {
                        break;
                    }
                }
            },
        )
    })
}

fn snippet_preview(s: &str, max_chars: usize) -> String {
    let lines: Vec<&str> = s
        .trim()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(2)
        .collect();
    let joined = lines.join("\n");
    let mut out = String::new();
    for (idx, ch) in joined.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn format_size_short(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{bytes} B")
    }
}

fn format_age(ts: u64) -> String {
    let diff = now_epoch().saturating_sub(ts);
    if diff < 60 {
        "now".into()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86_400)
    }
}

fn matches_category(entry: &ClipEntry, category: Category) -> bool {
    match category {
        Category::All => true,
        Category::Text => matches!(
            entry.kind,
            ClipKind::Text { .. } | ClipKind::Color { .. } | ClipKind::Files { .. }
        ),
        Category::Images => matches!(entry.kind, ClipKind::Image { .. }),
        Category::Links => matches!(entry.kind, ClipKind::Link { .. }),
        Category::Pinned => entry.pinned,
    }
}

fn matches_query(entry: &ClipEntry, q_lower: &str) -> bool {
    if q_lower.is_empty() {
        return true;
    }
    match &entry.kind {
        ClipKind::Text { text } => text.to_lowercase().contains(q_lower),
        ClipKind::Link { url, domain } => {
            url.to_lowercase().contains(q_lower) || domain.to_lowercase().contains(q_lower)
        }
        ClipKind::Color { raw, .. } => {
            raw.to_lowercase().contains(q_lower) || "color".contains(q_lower)
        }
        ClipKind::Files { uris, names } => {
            names.iter().any(|n| n.to_lowercase().contains(q_lower))
                || uris.iter().any(|u| u.to_lowercase().contains(q_lower))
                || "file".contains(q_lower)
        }
        ClipKind::Image { width, height, .. } => {
            let meta = format!("image png screenshot {width}x{height}");
            meta.contains(q_lower)
        }
    }
}

fn filter_entries<'a>(
    entries: &'a [ClipEntry],
    category: Category,
    query: &str,
) -> Vec<&'a ClipEntry> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| matches_category(e, category) && matches_query(e, &q))
        .collect()
}

fn clip_card<'a, M: 'a>(content: Element<'a, M>, selected: bool) -> Element<'a, M> {
    if !selected {
        return frosted_card(content);
    }
    widget::container(content)
        .padding([8, 11])
        .width(Length::Fill)
        .class(theme::Container::custom(|_| widget::container::Style {
            background: Some(
                Color {
                    a: 0.16,
                    ..COL_SAPPHIRE
                }
                .into(),
            ),
            border: Border {
                radius: 10.0.into(),
                width: 1.0,
                color: Color {
                    a: 0.50,
                    ..COL_SAPPHIRE
                },
            },
            ..Default::default()
        }))
        .into()
}

fn color_swatch<'a, M: 'a>(r: u8, g: u8, b: u8) -> Element<'a, M> {
    let col = Color::from_rgb8(r, g, b);
    widget::container(space::horizontal().width(24.0).height(24.0))
        .class(theme::Container::custom(move |_| widget::container::Style {
            background: Some(Background::Color(col)),
            border: Border {
                radius: 6.0.into(),
                width: 1.0,
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.25),
            },
            ..Default::default()
        }))
        .into()
}

fn scroll_snap_task<M: 'static>(
    scroll_id: widget::Id,
    selected: usize,
    total: usize,
) -> Task<M> {
    if total <= 1 {
        return Task::none();
    }
    let y = (selected as f32 / (total - 1) as f32).clamp(0.0, 1.0);
    operation::snap_to(scroll_id, RelativeOffset { x: None, y: Some(y) })
}

#[allow(clippy::too_many_arguments)]
fn build_clipboard_body<'a, M: Clone + 'static>(
    entries: &'a [ClipEntry],
    category: Category,
    query: &'a str,
    paused: bool,
    status_toast: Option<&'a str>,
    search_id: widget::Id,
    scroll_id: widget::Id,
    selected_idx: Option<usize>,
    list_height: Length,
    preview_chars: usize,
    show_footer: bool,
    on_query: impl Fn(String) -> M + 'static,
    on_submit: impl Fn(String) -> M + 'static,
    on_category: impl Fn(Category) -> M + Copy + 'static,
    on_toggle_pause: M,
    on_copy: impl Fn(u64) -> M + Copy + 'static,
    on_pin: impl Fn(u64) -> M + Copy + 'static,
    on_delete: impl Fn(u64) -> M + Copy + 'static,
    on_view_image: impl Fn(String) -> M + Copy + 'static,
    on_save_image: impl Fn(String) -> M + Copy + 'static,
    on_open_url: impl Fn(String) -> M + Copy + 'static,
    on_clear: M,
) -> Element<'a, M> {
    let filtered = filter_entries(entries, category, query);
    let unpinned_count = entries.iter().filter(|e| !e.pinned).count();

    // Header: Title + Count + Pause/Incognito + Clear
    let pause_btn = button::custom(
        row![
            tinted_icon(
                if paused { ICON_PLAY } else { ICON_PAUSE },
                11.0,
                if paused { Color::BLACK } else { COL_MUTED },
            ),
            text::caption(if paused { "Paused" } else { "Pause" }),
        ]
        .align_y(Alignment::Center)
        .spacing(4),
    )
    .padding([3, 8])
    .class(if paused {
        theme::Button::Suggested
    } else {
        theme::Button::Standard
    })
    .on_press(on_toggle_pause.clone());

    let mut header = row![
        tinted_icon(
            ICON_CLIPBOARD,
            14.0,
            if paused { COL_AMBER } else { COL_SAPPHIRE }
        ),
        text::body("Clipboard"),
        text::caption(format!("{}", entries.len()))
            .font(Font::MONOSPACE)
            .class(theme::Text::Color(COL_MUTED)),
        space::horizontal(),
        pause_btn,
    ]
    .align_y(Alignment::Center)
    .spacing(6);

    if unpinned_count > 0 {
        header = header.push(
            button::custom(text::caption("Clear"))
                .padding([3, 8])
                .class(theme::Button::Standard)
                .on_press(on_clear),
        );
    }

    // Search input
    let search = text_input::search_input("Search text, links, images…", query)
        .id(search_id)
        .on_input(on_query)
        .on_submit(on_submit);

    // Category filter pills
    let mut tabs = row![].spacing(4).align_y(Alignment::Center);
    for cat in Category::ALL {
        let active = category == cat;
        let count = match cat {
            Category::All => entries.len(),
            _ => entries.iter().filter(|e| matches_category(e, cat)).count(),
        };
        let label = if cat == Category::All || count == 0 {
            cat.label().to_string()
        } else {
            format!("{} {count}", cat.label())
        };
        tabs = tabs.push(
            button::custom(
                text::caption(label)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([3, 4])
            .class(if active {
                theme::Button::Suggested
            } else {
                theme::Button::Standard
            })
            .on_press(on_category(cat)),
        );
    }

    // Main list
    let list_view: Element<'a, M> = if filtered.is_empty() {
        let empty_msg = if entries.is_empty() {
            "Copy text, links, colors, files, or screenshots to build history.\nPasswords from Bitwarden are automatically ignored."
        } else if category == Category::Images && query.is_empty() {
            "No copied images yet.\nTake a screenshot (Super+Shift+3/4) or copy any image."
        } else if category == Category::Pinned && query.is_empty() {
            "No pinned clips yet.\nClick the pin icon or press Ctrl+P to keep items permanently."
        } else {
            "No matching clips."
        };
        widget::container(frosted_card(
            column![text::caption(empty_msg).class(theme::Text::Color(COL_MUTED))]
                .padding([14, 4])
                .into(),
        ))
        .height(list_height)
        .into()
    } else {
        let mut items = column![].spacing(6);
        for (idx, entry) in filtered.iter().enumerate() {
            let is_selected = selected_idx == Some(idx);
            let pin_col = if entry.pinned { COL_AMBER } else { COL_MUTED };
            let age = format_age(entry.ts);
            let shortcut_badge: Option<String> = (idx < 9).then(|| format!("⌥{}", idx + 1));

            let pin_btn = button::custom(tinted_icon(ICON_PIN, 12.0, pin_col))
                .padding([4, 4])
                .class(theme::Button::Icon)
                .on_press(on_pin(entry.id));

            let del_btn = button::custom(tinted_icon(ICON_CLOSE, 12.0, COL_MUTED))
                .padding([4, 4])
                .class(theme::Button::Icon)
                .on_press(on_delete(entry.id));

            let card_inner: Element<'a, M> = match &entry.kind {
                ClipKind::Image {
                    width,
                    height,
                    bytes,
                } => {
                    let thumb = thumb_path_for(&entry.hash);
                    let display_path = if thumb.exists() {
                        thumb
                    } else {
                        image_path_for(&entry.hash)
                    };
                    let handle = img_widget::Handle::from_path(display_path);
                    let preview_img = widget::container(
                        img_widget::Image::new(handle)
                            .width(Length::Fill)
                            .height(Length::Fixed(86.0))
                            .content_fit(ContentFit::Contain)
                            .border_radius(6.0),
                    )
                    .width(Length::Fill)
                    .padding(3)
                    .class(theme::Container::custom(|_| widget::container::Style {
                        background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.25).into()),
                        border: Border {
                            radius: 7.0.into(),
                            width: 1.0,
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
                        },
                        ..Default::default()
                    }));

                    let img_btn = button::custom(preview_img)
                        .width(Length::Fill)
                        .padding(0)
                        .class(theme::Button::MenuItem)
                        .on_press(on_copy(entry.id));

                    let view_btn = button::custom(tinted_icon(ICON_EYE, 12.0, COL_SKY))
                        .padding([4, 4])
                        .class(theme::Button::Icon)
                        .on_press(on_view_image(entry.hash.clone()));

                    let save_btn = button::custom(tinted_icon(ICON_SAVE, 12.0, COL_EMERALD))
                        .padding([4, 4])
                        .class(theme::Button::Icon)
                        .on_press(on_save_image(entry.hash.clone()));

                    let mut meta_row = row![
                        tinted_icon(ICON_IMAGE, 12.0, COL_VIOLET),
                        text::caption(format!(
                            "{width}×{height} · {} · {age}",
                            format_size_short(*bytes)
                        ))
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(COL_MUTED)),
                        space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4);

                    if let Some(b) = shortcut_badge {
                        meta_row = meta_row.push(
                            text::caption(b)
                                .font(Font::MONOSPACE)
                                .class(theme::Text::Color(COL_MUTED)),
                        );
                    }
                    meta_row = meta_row
                        .push(view_btn)
                        .push(save_btn)
                        .push(pin_btn)
                        .push(del_btn);

                    column![img_btn, meta_row].spacing(5).into()
                }
                ClipKind::Link { url, domain } => {
                    let preview = snippet_preview(url, preview_chars);
                    let mut meta_row = row![
                        tinted_icon(ICON_LINK, 11.0, COL_SKY),
                        text::caption(domain.clone()).class(theme::Text::Color(COL_SKY)),
                        text::caption(format!("· {age}")).class(theme::Text::Color(COL_MUTED)),
                        space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4);
                    if let Some(b) = shortcut_badge {
                        meta_row = meta_row.push(
                            text::caption(b)
                                .font(Font::MONOSPACE)
                                .class(theme::Text::Color(COL_MUTED)),
                        );
                    }

                    let main_btn = button::custom(
                        column![text::caption(preview), meta_row]
                            .spacing(3)
                            .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([2, 3])
                    .class(theme::Button::MenuItem)
                    .on_press(on_copy(entry.id));

                    let open_btn = button::custom(tinted_icon(ICON_EXTERNAL, 12.0, COL_SKY))
                        .padding([4, 4])
                        .class(theme::Button::Icon)
                        .on_press(on_open_url(url.clone()));

                    row![main_btn, open_btn, pin_btn, del_btn]
                        .align_y(Alignment::Center)
                        .spacing(2)
                        .into()
                }
                ClipKind::Color { raw, r, g, b } => {
                    let mut meta_row = row![
                        text::caption(format!("RGB({r}, {g}, {b}) · {age}"))
                            .font(Font::MONOSPACE)
                            .class(theme::Text::Color(COL_MUTED)),
                        space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4);
                    if let Some(b) = shortcut_badge {
                        meta_row = meta_row.push(
                            text::caption(b)
                                .font(Font::MONOSPACE)
                                .class(theme::Text::Color(COL_MUTED)),
                        );
                    }

                    let main_btn = button::custom(
                        row![
                            color_swatch(*r, *g, *b),
                            column![text::caption(raw.clone()).font(Font::MONOSPACE), meta_row]
                                .spacing(2)
                                .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8)
                        .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([2, 3])
                    .class(theme::Button::MenuItem)
                    .on_press(on_copy(entry.id));

                    row![main_btn, pin_btn, del_btn]
                        .align_y(Alignment::Center)
                        .spacing(2)
                        .into()
                }
                ClipKind::Files { names, .. } => {
                    let summary = if names.len() == 1 {
                        names[0].clone()
                    } else {
                        let shown: String = names.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
                        if names.len() > 2 {
                            format!("{shown} +{} more", names.len() - 2)
                        } else {
                            shown
                        }
                    };
                    let mut meta_row = row![
                        tinted_icon(ICON_FILE, 11.0, COL_AMBER),
                        text::caption(format!(
                            "{} {} · {age}",
                            names.len(),
                            if names.len() == 1 { "file" } else { "files" }
                        ))
                        .class(theme::Text::Color(COL_MUTED)),
                        space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4);
                    if let Some(b) = shortcut_badge {
                        meta_row = meta_row.push(
                            text::caption(b)
                                .font(Font::MONOSPACE)
                                .class(theme::Text::Color(COL_MUTED)),
                        );
                    }

                    let main_btn = button::custom(
                        column![text::caption(summary), meta_row]
                            .spacing(3)
                            .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([2, 3])
                    .class(theme::Button::MenuItem)
                    .on_press(on_copy(entry.id));

                    row![main_btn, pin_btn, del_btn]
                        .align_y(Alignment::Center)
                        .spacing(2)
                        .into()
                }
                ClipKind::Text { text: txt } => {
                    let preview = snippet_preview(txt, preview_chars);
                    let lines_cnt = txt.lines().count().max(1);
                    let chars_cnt = txt.chars().count();
                    let meta_str = if lines_cnt > 1 {
                        format!("{age} · {lines_cnt} lines · {chars_cnt} chars")
                    } else {
                        format!("{age} · {chars_cnt} chars")
                    };

                    let mut meta_row = row![
                        text::caption(meta_str).class(theme::Text::Color(COL_MUTED)),
                        space::horizontal(),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4);
                    if let Some(b) = shortcut_badge {
                        meta_row = meta_row.push(
                            text::caption(b)
                                .font(Font::MONOSPACE)
                                .class(theme::Text::Color(COL_MUTED)),
                        );
                    }

                    let main_btn = button::custom(
                        column![text::caption(preview), meta_row]
                            .spacing(3)
                            .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([2, 3])
                    .class(theme::Button::MenuItem)
                    .on_press(on_copy(entry.id));

                    row![main_btn, pin_btn, del_btn]
                        .align_y(Alignment::Center)
                        .spacing(2)
                        .into()
                }
            };

            items = items.push(clip_card(card_inner, is_selected));
        }

        scrollable(items)
            .id(scroll_id)
            .height(list_height)
            .into()
    };

    let mut body = column![
        widget::container(header).padding([0, 12]).width(Length::Fill),
        widget::container(search).padding([0, 12]).width(Length::Fill),
        widget::container(tabs).padding([0, 12]).width(Length::Fill),
    ]
    .spacing(7)
    .padding([11, 0]);

    if paused {
        let banner = widget::container(
            row![
                tinted_icon(ICON_PAUSE, 11.0, COL_AMBER),
                text::caption("Capture paused — new copies won't be recorded")
                    .class(theme::Text::Color(COL_AMBER)),
                space::horizontal(),
                button::custom(text::caption("Resume"))
                    .padding([2, 7])
                    .class(theme::Button::Standard)
                    .on_press(on_toggle_pause),
            ]
            .align_y(Alignment::Center)
            .spacing(6),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .class(theme::Container::custom(|_| widget::container::Style {
            background: Some(Color { a: 0.14, ..COL_AMBER }.into()),
            border: Border {
                radius: 8.0.into(),
                width: 1.0,
                color: Color { a: 0.35, ..COL_AMBER },
            },
            ..Default::default()
        }));
        body = body.push(widget::container(banner).padding([0, 12]).width(Length::Fill));
    }

    if let Some(toast) = status_toast {
        body = body.push(
            widget::container(
                text::caption(toast).class(theme::Text::Color(COL_EMERALD)),
            )
            .padding([0, 14])
            .width(Length::Fill),
        );
    }

    body = body.push(
        widget::container(list_view)
            .padding([0, 12])
            .width(Length::Fill)
            .height(list_height),
    );

    if show_footer {
        let footer = row![
            text::caption("↑↓ Move · ↵ Copy · ⇧↵ Plain · Tab Filter · ^P Pin · ⌥1-9 Quick")
                .class(theme::Text::Color(COL_MUTED)),
            space::horizontal(),
            text::caption("Esc").class(theme::Text::Color(COL_MUTED)),
        ]
        .align_y(Alignment::Center);
        body = body.push(widget::container(footer).padding([2, 14]).width(Length::Fill));
    }

    body.into()
}

// ---------------------------------------------------------------------------
// Shared keyboard shortcut translation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum KeyCommand {
    Escape,
    Move(isize),
    CycleCategory(isize),
    CopyPlainSelected,
    PinSelected,
    DeleteSelected { force: bool },
    QuickCopy(usize),
}

fn translate_key(key: &Key, modifiers: Modifiers) -> Option<KeyCommand> {
    if modifiers.alt()
        && let Key::Character(ch) = key
        && let Some(d) = ch.chars().next().and_then(|c| c.to_digit(10))
        && (1..=9).contains(&d)
    {
        return Some(KeyCommand::QuickCopy((d - 1) as usize));
    }

    if modifiers.control() {
        match key {
            Key::Character(ch) if ch.eq_ignore_ascii_case("p") => {
                return Some(KeyCommand::PinSelected);
            }
            Key::Named(Named::Delete | Named::Backspace) => {
                return Some(KeyCommand::DeleteSelected { force: true });
            }
            _ => {}
        }
    }

    match key {
        Key::Named(Named::Escape) => Some(KeyCommand::Escape),
        Key::Named(Named::ArrowDown) => Some(KeyCommand::Move(1)),
        Key::Named(Named::ArrowUp) => Some(KeyCommand::Move(-1)),
        Key::Named(Named::Tab) => Some(KeyCommand::CycleCategory(if modifiers.shift() {
            -1
        } else {
            1
        })),
        Key::Named(Named::Enter) if modifiers.shift() => Some(KeyCommand::CopyPlainSelected),
        Key::Named(Named::Delete) => Some(KeyCommand::DeleteSelected { force: false }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 1. Panel Applet (top-bar icon + resident wl-paste --watch history daemon)
// ---------------------------------------------------------------------------

struct ClipboardApplet {
    core: Core,
    popup: Option<window::Id>,
    size: Size,
    entries: Vec<ClipEntry>,
    category: Category,
    query: String,
    paused: bool,
    status_toast: Option<String>,
    search_id: widget::Id,
    scroll_id: widget::Id,
    selected: usize,
    next_id: u64,
}

#[derive(Debug, Clone)]
enum AppletMsg {
    TogglePopup,
    PopupOpened(window::Id),
    PopupClosed(window::Id),
    Size(Size),
    ClipboardCaptured(CapturedClip),
    ReloadFromDisk,
    QueryChanged(String),
    SelectCategory(Category),
    TogglePause,
    KeyCmd(KeyCommand),
    CopySelected { plain: bool },
    CopyEntry { id: u64, plain: bool },
    TogglePin(u64),
    DeleteEntry(u64),
    ViewImage(String),
    SaveImage(String),
    OpenUrl(String),
    ClearUnpinned,
}

fn applet_event_mapper(
    event: Event,
    _status: cosmic::iced::event::Status,
    id: window::Id,
) -> Option<AppletMsg> {
    match event {
        Event::Window(window::Event::Resized(size)) if id == window::Id::RESERVED => {
            Some(AppletMsg::Size(size))
        }
        Event::Window(window::Event::Opened { size, .. }) => {
            if id == window::Id::RESERVED {
                Some(AppletMsg::Size(size))
            } else {
                Some(AppletMsg::PopupOpened(id))
            }
        }
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
            if id != window::Id::RESERVED =>
        {
            translate_key(&key, modifiers).map(AppletMsg::KeyCmd)
        }
        _ => None,
    }
}

impl cosmic::Application for ClipboardApplet {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = AppletMsg;

    const APP_ID: &'static str = APPLET_APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        core.set_app_type(cosmic::core::AppType::System);

        let entries = load_entries();
        gc_image_cache_in(&images_dir(), &entries);
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        (
            Self {
                core,
                popup: None,
                size: Size::new(24.0, 24.0),
                entries,
                category: Category::All,
                query: String::new(),
                paused: is_capture_paused(),
                status_toast: None,
                search_id: widget::Id::unique(),
                scroll_id: widget::Id::unique(),
                selected: 0,
                next_id,
            },
            Task::none(),
        )
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        Subscription::batch([
            clipboard_subscription().map(AppletMsg::ClipboardCaptured),
            socket_signal_subscription(applet_sync_socket_path())
                .map(|()| AppletMsg::ReloadFromDisk),
            cosmic::iced::event::listen_with(applet_event_mapper),
        ])
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet::style())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Self::Message> {
        Some(AppletMsg::PopupClosed(id))
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            AppletMsg::Size(size) => self.size = size,
            AppletMsg::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
                self.query.clear();
                self.category = Category::All;
                self.status_toast = None;
                self.paused = is_capture_paused();
                self.selected = 0;
                let new_id = window::Id::unique();
                self.popup = Some(new_id);
                return cosmic::task::message(cosmic::Action::Surface(
                    surface::action::app_popup::<Self>(
                        |_| Default::default(),
                        move |state| {
                            let mut popup_settings = state.core.applet.get_popup_settings(
                                state
                                    .core
                                    .main_window_id()
                                    .expect("applet main window"),
                                new_id,
                                None,
                                None,
                                None,
                            );
                            popup_settings.positioner.anchor_rect =
                                cosmic::iced::Rectangle::<i32> {
                                    x: 0,
                                    y: 0,
                                    width: state.size.width as i32,
                                    height: state.size.height as i32,
                                };
                            popup_settings
                        },
                        None,
                    ),
                ));
            }
            AppletMsg::PopupOpened(id) => {
                if self.popup == Some(id) {
                    return text_input::focus(self.search_id.clone());
                }
            }
            AppletMsg::PopupClosed(id) => {
                self.popup.take_if(|stored| stored == &id);
            }
            AppletMsg::ReloadFromDisk => {
                self.entries = load_entries();
                self.paused = is_capture_paused();
                self.next_id = self
                    .entries
                    .iter()
                    .map(|e| e.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
            }
            AppletMsg::ClipboardCaptured(CapturedClip::Typed { kind, hash }) => {
                if self.paused {
                    return Task::none();
                }
                let ts = now_epoch();
                if let Some(existing) = self.entries.iter_mut().find(|e| e.hash == hash) {
                    existing.ts = ts;
                } else {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.entries.push(ClipEntry {
                        id,
                        kind,
                        hash,
                        pinned: false,
                        ts,
                    });
                }
                sort_and_trim_entries(&mut self.entries);
                save_entries(&self.entries);
            }
            AppletMsg::QueryChanged(q) => {
                self.query = q;
                self.selected = 0;
            }
            AppletMsg::SelectCategory(cat) => {
                self.category = cat;
                self.selected = 0;
            }
            AppletMsg::TogglePause => {
                self.paused = !self.paused;
                set_capture_paused(self.paused);
            }
            AppletMsg::KeyCmd(cmd) => match cmd {
                KeyCommand::Escape => {
                    if !self.query.is_empty() || self.category != Category::All {
                        self.query.clear();
                        self.category = Category::All;
                        self.selected = 0;
                    } else if let Some(id) = self.popup.take() {
                        return cosmic::task::message(cosmic::Action::Surface(
                            surface::action::destroy_popup(id),
                        ));
                    }
                }
                KeyCommand::Move(delta) => {
                    let len = filter_entries(&self.entries, self.category, &self.query).len();
                    if len > 0 {
                        let next = (self.selected as isize + delta).rem_euclid(len as isize);
                        self.selected = next as usize;
                        return scroll_snap_task(self.scroll_id.clone(), self.selected, len);
                    }
                }
                KeyCommand::CycleCategory(delta) => {
                    self.category = self.category.cycle(delta);
                    self.selected = 0;
                }
                KeyCommand::CopyPlainSelected => {
                    return self.update(AppletMsg::CopySelected { plain: true });
                }
                KeyCommand::PinSelected => {
                    if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                        .get(self.selected)
                        .map(|e| e.id)
                    {
                        return self.update(AppletMsg::TogglePin(id));
                    }
                }
                KeyCommand::DeleteSelected { force } => {
                    if force || self.query.is_empty() {
                        if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                            .get(self.selected)
                            .map(|e| e.id)
                        {
                            return self.update(AppletMsg::DeleteEntry(id));
                        }
                    }
                }
                KeyCommand::QuickCopy(idx) => {
                    if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                        .get(idx)
                        .map(|e| e.id)
                    {
                        return self.update(AppletMsg::CopyEntry { id, plain: false });
                    }
                }
            },
            AppletMsg::CopySelected { plain } => {
                if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                    .get(self.selected)
                    .map(|e| e.id)
                {
                    return self.update(AppletMsg::CopyEntry { id, plain });
                }
            }
            AppletMsg::CopyEntry { id, plain } => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                    entry.ts = now_epoch();
                    let cloned = entry.clone();
                    copy_entry_to_wayland(&cloned, plain);
                    sort_and_trim_entries(&mut self.entries);
                    save_entries(&self.entries);
                }
                if let Some(pid) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(pid),
                    ));
                }
            }
            AppletMsg::TogglePin(id) => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                    entry.pinned = !entry.pinned;
                    sort_and_trim_entries(&mut self.entries);
                    save_entries(&self.entries);
                }
            }
            AppletMsg::DeleteEntry(id) => {
                self.entries.retain(|e| e.id != id);
                save_entries(&self.entries);
                let len = filter_entries(&self.entries, self.category, &self.query).len();
                if self.selected >= len && len > 0 {
                    self.selected = len - 1;
                }
            }
            AppletMsg::ViewImage(hash) => {
                let p = image_path_for(&hash);
                if p.exists() {
                    open_external(&p.to_string_lossy());
                }
            }
            AppletMsg::SaveImage(hash) => {
                if save_image_to_pictures(&hash).is_some() {
                    self.status_toast = Some("Saved image to ~/Pictures/Clipboard".into());
                }
            }
            AppletMsg::OpenUrl(url) => {
                open_external(&url);
                if let Some(pid) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(pid),
                    ));
                }
            }
            AppletMsg::ClearUnpinned => {
                self.entries.retain(|e| e.pinned);
                save_entries(&self.entries);
                self.selected = 0;
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let btn = if self.paused {
            let (icon_w, icon_h) = self.core.applet.suggested_size(true);
            let (pad_major, pad_minor) = self.core.applet.suggested_padding(true);
            button::custom(
                widget::container(tinted_icon(
                    ICON_CLIPBOARD,
                    f32::from(icon_w.min(icon_h)),
                    COL_AMBER,
                ))
                .padding([pad_minor, pad_major]),
            )
            .class(theme::Button::AppletIcon)
            .on_press_down(AppletMsg::TogglePopup)
        } else {
            let handle = icon::from_svg_bytes(ICON_CLIPBOARD).symbolic(true);
            self.core
                .applet
                .icon_button_from_handle(handle)
                .on_press_down(AppletMsg::TogglePopup)
        };

        widget::autosize::autosize(btn, widget::Id::unique()).into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Self::Message> {
        let body = widget::container(build_clipboard_body(
            &self.entries,
            self.category,
            &self.query,
            self.paused,
            self.status_toast.as_deref(),
            self.search_id.clone(),
            self.scroll_id.clone(),
            Some(self.selected),
            Length::Fixed(372.0),
            116,
            false,
            AppletMsg::QueryChanged,
            |_| AppletMsg::CopySelected { plain: false },
            AppletMsg::SelectCategory,
            AppletMsg::TogglePause,
            |id| AppletMsg::CopyEntry { id, plain: false },
            AppletMsg::TogglePin,
            AppletMsg::DeleteEntry,
            AppletMsg::ViewImage,
            AppletMsg::SaveImage,
            AppletMsg::OpenUrl,
            AppletMsg::ClearUnpinned,
        ))
        .width(Length::Fixed(POPOVER_WIDTH));

        self.core.applet.popup_container(body).into()
    }
}

// ---------------------------------------------------------------------------
// 2. Super+V Native Layer-Shell Overlay (direct cosmic-comp frosted glass +
//    exclusive keyboard focus, Maccy / Raycast style)
// ---------------------------------------------------------------------------

struct ClipboardOverlay {
    core: Core,
    surface_id: Option<window::Id>,
    has_focus: bool,
    entries: Vec<ClipEntry>,
    category: Category,
    query: String,
    paused: bool,
    status_toast: Option<String>,
    search_id: widget::Id,
    scroll_id: widget::Id,
    selected: usize,
}

#[derive(Debug, Clone)]
enum OverlayMsg {
    Opened(window::Id),
    Focused(window::Id),
    Unfocused(window::Id),
    Close,
    QueryChanged(String),
    SelectCategory(Category),
    TogglePause,
    KeyCmd(KeyCommand),
    CopySelected { plain: bool },
    CopyEntry { id: u64, plain: bool },
    TogglePin(u64),
    DeleteEntry(u64),
    ViewImage(String),
    SaveImage(String),
    OpenUrl(String),
    ClearUnpinned,
}

fn overlay_event_mapper(
    event: Event,
    _status: cosmic::iced::event::Status,
    id: window::Id,
) -> Option<OverlayMsg> {
    match event {
        Event::Window(window::Event::Opened { .. }) => Some(OverlayMsg::Opened(id)),
        Event::Window(window::Event::Focused) => Some(OverlayMsg::Focused(id)),
        Event::Window(window::Event::Unfocused) => Some(OverlayMsg::Unfocused(id)),
        Event::PlatformSpecific(PlatformSpecific::Wayland(wayland::Event::Layer(
            wayland::LayerEvent::Focused,
            _,
            layer_id,
        ))) => Some(OverlayMsg::Focused(layer_id)),
        Event::PlatformSpecific(PlatformSpecific::Wayland(wayland::Event::Layer(
            wayland::LayerEvent::Unfocused | wayland::LayerEvent::Done,
            _,
            layer_id,
        ))) => Some(OverlayMsg::Unfocused(layer_id)),
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            translate_key(&key, modifiers).map(OverlayMsg::KeyCmd)
        }
        _ => None,
    }
}

impl ClipboardOverlay {
    fn close_and_exit(&mut self) -> Task<OverlayMsg> {
        let _ = fs::remove_file(overlay_socket_path());
        if let Some(id) = self.surface_id.take() {
            Task::batch([
                cosmic::task::message(cosmic::Action::Surface(
                    surface::action::destroy_layer_shell(id),
                )),
                cosmic::iced::exit(),
            ])
        } else {
            cosmic::iced::exit()
        }
    }
}

impl cosmic::Application for ClipboardOverlay {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = OverlayMsg;

    const APP_ID: &'static str = OVERLAY_APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        core.set_app_type(cosmic::core::AppType::System);

        let entries = load_entries();
        let paused = is_capture_paused();
        let surface_id = window::Id::unique();
        let open_task = cosmic::task::message(cosmic::Action::Surface(
            surface::action::app_layer_shell::<Self>(
                |state| {
                    let r = state.core.system_theme().cosmic().corner_radii.radius_m[0] as u32;
                    surface::action::LiveSettings {
                        blur: Some(true),
                        corners: Some(CornerRadius {
                            top_left: r,
                            top_right: r,
                            bottom_left: r,
                            bottom_right: r,
                        }),
                        ..Default::default()
                    }
                },
                move |_| SctkLayerSurfaceSettings {
                    id: surface_id,
                    layer: Layer::Overlay,
                    keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    anchor: Anchor::empty(),
                    output: IcedOutput::Active,
                    namespace: "aurora-clipboard".to_string(),
                    margin: IcedMargin::default(),
                    size: Some((Some(OVERLAY_WIDTH), Some(OVERLAY_HEIGHT))),
                    exclusive_zone: -1,
                    size_limits: Limits::NONE
                        .min_width(OVERLAY_WIDTH as f32)
                        .max_width(OVERLAY_WIDTH as f32)
                        .min_height(OVERLAY_HEIGHT as f32)
                        .max_height(OVERLAY_HEIGHT as f32),
                    ..Default::default()
                },
                None,
            ),
        ));

        (
            Self {
                core,
                surface_id: Some(surface_id),
                has_focus: false,
                entries,
                category: Category::All,
                query: String::new(),
                paused,
                status_toast: None,
                search_id: widget::Id::unique(),
                scroll_id: widget::Id::unique(),
                selected: 0,
            },
            open_task,
        )
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        Subscription::batch([
            socket_signal_subscription(overlay_socket_path()).map(|()| OverlayMsg::Close),
            cosmic::iced::event::listen_with(overlay_event_mapper),
        ])
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet::style())
    }

    fn on_close_requested(&self, _id: window::Id) -> Option<Self::Message> {
        Some(OverlayMsg::Close)
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            OverlayMsg::Opened(id) => {
                if self.surface_id == Some(id) {
                    return text_input::focus(self.search_id.clone());
                }
            }
            OverlayMsg::Focused(id) => {
                if self.surface_id == Some(id) {
                    self.has_focus = true;
                    return text_input::focus(self.search_id.clone());
                }
            }
            OverlayMsg::Unfocused(id) => {
                if self.surface_id == Some(id) && self.has_focus {
                    return self.close_and_exit();
                }
            }
            OverlayMsg::Close => return self.close_and_exit(),
            OverlayMsg::QueryChanged(q) => {
                self.query = q;
                self.selected = 0;
            }
            OverlayMsg::SelectCategory(cat) => {
                self.category = cat;
                self.selected = 0;
            }
            OverlayMsg::TogglePause => {
                self.paused = !self.paused;
                set_capture_paused(self.paused);
                notify_applet_reload();
            }
            OverlayMsg::KeyCmd(cmd) => match cmd {
                KeyCommand::Escape => {
                    if !self.query.is_empty() || self.category != Category::All {
                        self.query.clear();
                        self.category = Category::All;
                        self.selected = 0;
                    } else {
                        return self.close_and_exit();
                    }
                }
                KeyCommand::Move(delta) => {
                    let len = filter_entries(&self.entries, self.category, &self.query).len();
                    if len > 0 {
                        let next = (self.selected as isize + delta).rem_euclid(len as isize);
                        self.selected = next as usize;
                        return scroll_snap_task(self.scroll_id.clone(), self.selected, len);
                    }
                }
                KeyCommand::CycleCategory(delta) => {
                    self.category = self.category.cycle(delta);
                    self.selected = 0;
                }
                KeyCommand::CopyPlainSelected => {
                    return self.update(OverlayMsg::CopySelected { plain: true });
                }
                KeyCommand::PinSelected => {
                    if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                        .get(self.selected)
                        .map(|e| e.id)
                    {
                        return self.update(OverlayMsg::TogglePin(id));
                    }
                }
                KeyCommand::DeleteSelected { force } => {
                    if force || self.query.is_empty() {
                        if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                            .get(self.selected)
                            .map(|e| e.id)
                        {
                            return self.update(OverlayMsg::DeleteEntry(id));
                        }
                    }
                }
                KeyCommand::QuickCopy(idx) => {
                    if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                        .get(idx)
                        .map(|e| e.id)
                    {
                        return self.update(OverlayMsg::CopyEntry { id, plain: false });
                    }
                }
            },
            OverlayMsg::CopySelected { plain } => {
                if let Some(id) = filter_entries(&self.entries, self.category, &self.query)
                    .get(self.selected)
                    .map(|e| e.id)
                {
                    return self.update(OverlayMsg::CopyEntry { id, plain });
                }
            }
            OverlayMsg::CopyEntry { id, plain } => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                    entry.ts = now_epoch();
                    let cloned = entry.clone();
                    copy_entry_to_wayland(&cloned, plain);
                    sort_and_trim_entries(&mut self.entries);
                    save_entries(&self.entries);
                    notify_applet_reload();
                }
                return self.close_and_exit();
            }
            OverlayMsg::TogglePin(id) => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                    entry.pinned = !entry.pinned;
                    sort_and_trim_entries(&mut self.entries);
                    save_entries(&self.entries);
                    notify_applet_reload();
                }
            }
            OverlayMsg::DeleteEntry(id) => {
                self.entries.retain(|e| e.id != id);
                save_entries(&self.entries);
                notify_applet_reload();
                let len = filter_entries(&self.entries, self.category, &self.query).len();
                if self.selected >= len && len > 0 {
                    self.selected = len - 1;
                }
            }
            OverlayMsg::ViewImage(hash) => {
                let p = image_path_for(&hash);
                if p.exists() {
                    open_external(&p.to_string_lossy());
                    return self.close_and_exit();
                }
            }
            OverlayMsg::SaveImage(hash) => {
                if save_image_to_pictures(&hash).is_some() {
                    self.status_toast = Some("Saved image to ~/Pictures/Clipboard".into());
                }
            }
            OverlayMsg::OpenUrl(url) => {
                open_external(&url);
                return self.close_and_exit();
            }
            OverlayMsg::ClearUnpinned => {
                self.entries.retain(|e| e.pinned);
                save_entries(&self.entries);
                notify_applet_reload();
                self.selected = 0;
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        space::horizontal().into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Self::Message> {
        let body = build_clipboard_body(
            &self.entries,
            self.category,
            &self.query,
            self.paused,
            self.status_toast.as_deref(),
            self.search_id.clone(),
            self.scroll_id.clone(),
            Some(self.selected),
            Length::Fill,
            132,
            true,
            OverlayMsg::QueryChanged,
            |_| OverlayMsg::CopySelected { plain: false },
            OverlayMsg::SelectCategory,
            OverlayMsg::TogglePause,
            |id| OverlayMsg::CopyEntry { id, plain: false },
            OverlayMsg::TogglePin,
            OverlayMsg::DeleteEntry,
            OverlayMsg::ViewImage,
            OverlayMsg::SaveImage,
            OverlayMsg::OpenUrl,
            OverlayMsg::ClearUnpinned,
        );

        widget::container(body)
            .width(Length::Fixed(OVERLAY_WIDTH as f32))
            .height(Length::Fixed(OVERLAY_HEIGHT as f32))
            .class(theme::Container::custom(|theme| {
                let cosmic = theme.cosmic();
                let corners = cosmic.corner_radii;
                let mut bg = Color::from(cosmic.background(theme.transparent).base);
                if theme.transparent {
                    bg.a = bg.a.max(0.86);
                }
                widget::container::Style {
                    text_color: Some(cosmic.background(theme.transparent).on.into()),
                    background: Some(bg.into()),
                    border: Border {
                        radius: corners.radius_m.into(),
                        width: 1.0,
                        color: cosmic.background(theme.transparent).divider.into(),
                    },
                    shadow: Shadow::default(),
                    icon_color: Some(cosmic.background(theme.transparent).on.into()),
                    snap: true,
                }
            }))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_colors_links_and_text() {
        let (k1, _) = classify_text("#8AB4F8".into());
        assert_eq!(
            k1,
            ClipKind::Color {
                raw: "#8AB4F8".into(),
                r: 0x8a,
                g: 0xb4,
                b: 0xf8
            }
        );

        let (k2, _) = classify_text("rgb(16, 32, 48)".into());
        assert_eq!(
            k2,
            ClipKind::Color {
                raw: "rgb(16, 32, 48)".into(),
                r: 16,
                g: 32,
                b: 48
            }
        );

        let (k3, _) = classify_text("https://www.github.com/nixos/nixpkgs".into());
        assert_eq!(
            k3,
            ClipKind::Link {
                url: "https://www.github.com/nixos/nixpkgs".into(),
                domain: "github.com".into()
            }
        );

        let (k4, _) = classify_text("plain hello world".into());
        assert_eq!(
            k4,
            ClipKind::Text {
                text: "plain hello world".into()
            }
        );
    }

    #[test]
    fn migrates_legacy_v1_clipboard_json() {
        let dir = std::env::temp_dir().join(format!("aurora-clip-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("legacy.json");
        let legacy = r#"[{"id":1,"text":"https://nixos.org","pinned":true,"ts":100},{"id":2,"text":"hello","pinned":false,"ts":200}]"#;
        fs::write(&p, legacy).unwrap();

        let loaded = load_entries_from(&p);
        assert_eq!(loaded.len(), 2);
        assert!(loaded[0].pinned);
        assert!(matches!(loaded[0].kind, ClipKind::Link { ref domain, .. } if domain == "nixos.org"));
        assert!(matches!(loaded[1].kind, ClipKind::Text { ref text } if text == "hello"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_file_uris_with_percent_decoding() {
        let raw = "file:///home/user/My%20Report.pdf\r\nfile:///tmp/notes.md\r\n";
        let (uris, names) = parse_file_uris(raw).expect("parse uris");
        assert_eq!(uris.len(), 2);
        assert_eq!(names, vec!["My Report.pdf", "notes.md"]);
    }

    #[test]
    fn trims_unpinned_images_while_protecting_pinned() {
        let mut entries = Vec::new();
        entries.push(ClipEntry {
            id: 1,
            kind: ClipKind::Image {
                width: 100,
                height: 100,
                bytes: 50 * 1024 * 1024,
            },
            hash: "pinned_big".into(),
            pinned: true,
            ts: 1,
        });
        for i in 0..35u64 {
            entries.push(ClipEntry {
                id: i + 2,
                kind: ClipKind::Image {
                    width: 100,
                    height: 100,
                    bytes: 1024,
                },
                hash: format!("img_{i}"),
                pinned: false,
                ts: 100 + i,
            });
        }
        sort_and_trim_entries(&mut entries);
        assert_eq!(entries.iter().filter(|e| e.pinned).count(), 1);
        assert_eq!(entries.iter().filter(|e| !e.pinned).count(), MAX_UNPINNED_IMAGES);
    }
}
