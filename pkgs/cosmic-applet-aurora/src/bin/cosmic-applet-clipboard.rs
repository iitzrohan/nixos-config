use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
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
        Alignment, Border, Color, Event, Length, Limits, Shadow, Size, Subscription,
        event::{PlatformSpecific, wayland},
        keyboard::{self, Key, key::Named},
        platform_specific::runtime::wayland::{
            CornerRadius,
            layer_surface::{IcedMargin, IcedOutput, SctkLayerSurfaceSettings},
        },
        stream, window,
    },
    surface, theme,
    widget::{self, button, column, icon, row, scrollable, space, text, text_input},
};
use cosmic_applet_aurora::charts::{
    COL_AMBER, COL_MUTED, COL_SAPPHIRE, ICON_CLIPBOARD, ICON_CLOSE, ICON_PIN, frosted_card,
    tinted_icon,
};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};

const APPLET_APP_ID: &str = "io.github.aurora.ClipboardApplet";
const OVERLAY_APP_ID: &str = "io.github.aurora.ClipboardOverlay";
const MAX_UNPINNED: usize = 40;
const MAX_ITEM_BYTES: usize = 64 * 1024;
const OVERLAY_WIDTH: u32 = 380;
const OVERLAY_HEIGHT: u32 = 456;

fn runtime_socket_path(name: &str) -> PathBuf {
    let rt = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    rt.join(name)
}

fn applet_sync_socket_path() -> PathBuf {
    runtime_socket_path("aurora-clipboard.sock")
}

fn overlay_socket_path() -> PathBuf {
    runtime_socket_path("aurora-clipboard-overlay.sock")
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ClipEntry {
    id: u64,
    text: String,
    pinned: bool,
    ts: u64,
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn store_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_default();
            PathBuf::from(home).join(".local/state")
        });
    base.join("aurora-controls").join("clipboard.json")
}

fn load_entries() -> Vec<ClipEntry> {
    let path = store_path();
    let Ok(data) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut entries: Vec<ClipEntry> = serde_json::from_str(&data).unwrap_or_default();
    sort_and_trim_entries(&mut entries);
    entries
}

fn sort_and_trim_entries(entries: &mut Vec<ClipEntry>) {
    entries.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.ts.cmp(&a.ts)));

    let mut unpinned = 0usize;
    entries.retain(|e| {
        if e.pinned {
            true
        } else {
            unpinned += 1;
            unpinned <= MAX_UNPINNED
        }
    });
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
}

fn copy_to_wayland(content: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(content.as_bytes());
        }
        let _ = child.wait();
    }
}

fn read_safe_clipboard_text() -> Option<String> {
    // Password-manager protection: skip anything marked sensitive (Bitwarden, KeePassXC, etc.)
    let types_out = Command::new("wl-paste")
        .arg("--list-types")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !types_out.status.success() {
        return None;
    }
    let types = String::from_utf8_lossy(&types_out.stdout).to_lowercase();
    if types.contains("x-kde-passwordmanagerhint")
        || types.contains("password")
        || types.contains("bitwarden")
        || types.contains("sensitive")
    {
        return None;
    }
    if !types.contains("text/plain") && !types.contains("utf8_string") {
        return None;
    }

    let out = Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .or_else(|| {
            Command::new("wl-paste")
                .arg("--no-newline")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()
        })?;

    if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > MAX_ITEM_BYTES {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    if s.trim().is_empty() {
        return None;
    }
    Some(s)
}

/// Pure event-driven Wayland clipboard watcher (`wl-paste --watch`, 0 polling, 0% idle CPU).
fn clipboard_subscription() -> Subscription<String> {
    Subscription::run(|| {
        stream::channel(
            16,
            |mut output: futures::channel::mpsc::Sender<String>| async move {
                let (mut tx, mut rx) = futures::channel::mpsc::channel::<String>(16);

                thread::spawn(move || {
                    loop {
                        let mut child = match Command::new("wl-paste")
                            .args(["--watch", "echo", "CHANGED"])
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
                            if line.is_err() {
                                break;
                            }
                            if let Some(txt) = read_safe_clipboard_text()
                                && futures::executor::block_on(tx.send(txt)).is_err()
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

                while let Some(txt) = rx.next().await {
                    if output.send(txt).await.is_err() {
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
    let compact: String = s
        .trim()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ↵ ");
    let mut out = String::new();
    for (idx, ch) in compact.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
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

fn filter_entries<'a>(entries: &'a [ClipEntry], query: &str) -> Vec<&'a ClipEntry> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| q.is_empty() || e.text.to_lowercase().contains(&q))
        .collect()
}

fn clip_card<'a, M: 'a>(content: Element<'a, M>, selected: bool) -> Element<'a, M> {
    if !selected {
        return frosted_card(content);
    }
    widget::container(content)
        .padding([7, 9])
        .width(Length::Fill)
        .class(theme::Container::custom(|_| widget::container::Style {
            background: Some(
                Color {
                    a: 0.14,
                    ..COL_SAPPHIRE
                }
                .into(),
            ),
            border: Border {
                radius: 10.0.into(),
                width: 1.0,
                color: Color {
                    a: 0.45,
                    ..COL_SAPPHIRE
                },
            },
            ..Default::default()
        }))
        .into()
}

fn build_clipboard_body<'a, M: Clone + 'static>(
    entries: &'a [ClipEntry],
    query: &'a str,
    search_id: widget::Id,
    selected_idx: Option<usize>,
    list_height: Length,
    preview_chars: usize,
    show_footer: bool,
    on_query: impl Fn(String) -> M + 'static,
    on_submit: impl Fn(String) -> M + 'static,
    on_copy: impl Fn(u64) -> M + Copy + 'static,
    on_pin: impl Fn(u64) -> M + Copy + 'static,
    on_delete: impl Fn(u64) -> M + Copy + 'static,
    on_clear: M,
) -> Element<'a, M> {
    let filtered = filter_entries(entries, query);
    let unpinned_count = entries.iter().filter(|e| !e.pinned).count();

    let mut header = row![
        tinted_icon(ICON_CLIPBOARD, 14.0, COL_SAPPHIRE),
        text::body("Clipboard"),
        text::caption(format!("{}", entries.len())).class(theme::Text::Color(COL_MUTED)),
        space::horizontal(),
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

    let search = text_input::search_input("Search clipboard…", query)
        .id(search_id)
        .on_input(on_query)
        .on_submit(on_submit);

    let list_view: Element<'a, M> = if filtered.is_empty() {
        widget::container(frosted_card(
            column![
                text::caption(if entries.is_empty() {
                    "Copy anything to start building history.\nPasswords from Bitwarden are automatically ignored."
                } else {
                    "No matching clips."
                })
                .class(theme::Text::Color(COL_MUTED)),
            ]
            .padding([12, 4])
            .into(),
        ))
        .height(list_height)
        .into()
    } else {
        let mut items = column![].spacing(5);
        for (idx, entry) in filtered.iter().enumerate() {
            let preview = snippet_preview(&entry.text, preview_chars);
            let meta = format!(
                "{} · {} chars",
                format_age(entry.ts),
                entry.text.chars().count()
            );
            let pin_col = if entry.pinned { COL_AMBER } else { COL_MUTED };
            let is_selected = selected_idx == Some(idx);

            let main_btn = button::custom(
                column![
                    text::caption(preview),
                    text::caption(meta).class(theme::Text::Color(COL_MUTED)),
                ]
                .spacing(2)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([3, 4])
            .class(theme::Button::MenuItem)
            .on_press(on_copy(entry.id));

            let pin_btn = button::custom(tinted_icon(ICON_PIN, 12.0, pin_col))
                .padding([4, 4])
                .class(theme::Button::Icon)
                .on_press(on_pin(entry.id));

            let del_btn = button::custom(tinted_icon(ICON_CLOSE, 12.0, COL_MUTED))
                .padding([4, 4])
                .class(theme::Button::Icon)
                .on_press(on_delete(entry.id));

            items = items.push(clip_card(
                row![main_btn, pin_btn, del_btn]
                    .align_y(Alignment::Center)
                    .spacing(2)
                    .into(),
                is_selected,
            ));
        }
        scrollable(items).height(list_height).into()
    };

    let mut body = column![
        widget::container(header).padding([0, 12]).width(Length::Fill),
        widget::container(search).padding([0, 12]).width(Length::Fill),
        widget::container(list_view)
            .padding([0, 12])
            .width(Length::Fill)
            .height(list_height),
    ]
    .spacing(8)
    .padding([11, 0]);

    if show_footer {
        let footer = row![
            text::caption("↑↓ Navigate  ·  ↵ Copy  ·  Esc Close")
                .class(theme::Text::Color(COL_MUTED)),
            space::horizontal(),
            text::caption("Super+V").class(theme::Text::Color(COL_MUTED)),
        ]
        .align_y(Alignment::Center);
        body = body.push(widget::container(footer).padding([2, 14]).width(Length::Fill));
    }

    body.into()
}

// ---------------------------------------------------------------------------
// 1. Panel Applet (top-bar icon + resident wl-paste --watch history daemon)
// ---------------------------------------------------------------------------

struct ClipboardApplet {
    core: Core,
    popup: Option<window::Id>,
    size: Size,
    entries: Vec<ClipEntry>,
    query: String,
    search_id: widget::Id,
    selected: usize,
    next_id: u64,
    just_copied: Option<String>,
}

#[derive(Debug, Clone)]
enum AppletMsg {
    TogglePopup,
    PopupOpened(window::Id),
    PopupClosed(window::Id),
    ClosePopup,
    Size(Size),
    ClipboardCaptured(String),
    ReloadFromDisk,
    QueryChanged(String),
    MoveSelection(isize),
    CopySelected,
    CopyEntry(u64),
    TogglePin(u64),
    DeleteEntry(u64),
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
        Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) if id != window::Id::RESERVED => {
            match key {
                Key::Named(Named::Escape) => Some(AppletMsg::ClosePopup),
                Key::Named(Named::ArrowDown) => Some(AppletMsg::MoveSelection(1)),
                Key::Named(Named::ArrowUp) => Some(AppletMsg::MoveSelection(-1)),
                _ => None,
            }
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
        // Tell libcosmic this is a system overlay (like cosmic-launcher), NOT a regular window,
        // so `frosted_system_interface = true` activates real cosmic-comp GPU blur even when
        // `frosted_windows = false`.
        core.set_app_type(cosmic::core::AppType::System);

        let entries = load_entries();
        let next_id = entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        (
            Self {
                core,
                popup: None,
                size: Size::new(24.0, 24.0),
                entries,
                query: String::new(),
                search_id: widget::Id::unique(),
                selected: 0,
                next_id,
                just_copied: None,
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
            AppletMsg::ClosePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
            }
            AppletMsg::PopupClosed(id) => {
                self.popup.take_if(|stored| stored == &id);
            }
            AppletMsg::ReloadFromDisk => {
                self.entries = load_entries();
                self.next_id = self
                    .entries
                    .iter()
                    .map(|e| e.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
            }
            AppletMsg::ClipboardCaptured(txt) => {
                if self.just_copied.as_deref() == Some(txt.as_str()) {
                    self.just_copied = None;
                    return Task::none();
                }
                let ts = now_epoch();
                if let Some(existing) = self.entries.iter_mut().find(|e| e.text == txt) {
                    existing.ts = ts;
                } else {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.entries.push(ClipEntry {
                        id,
                        text: txt,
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
            AppletMsg::MoveSelection(delta) => {
                let len = filter_entries(&self.entries, &self.query).len();
                if len > 0 {
                    let next = (self.selected as isize + delta).rem_euclid(len as isize);
                    self.selected = next as usize;
                }
            }
            AppletMsg::CopySelected => {
                let id = filter_entries(&self.entries, &self.query)
                    .get(self.selected)
                    .map(|e| e.id);
                if let Some(id) = id {
                    return self.update(AppletMsg::CopyEntry(id));
                }
            }
            AppletMsg::CopyEntry(id) => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                    let txt = entry.text.clone();
                    entry.ts = now_epoch();
                    self.just_copied = Some(txt.clone());
                    copy_to_wayland(&txt);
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
            }
            AppletMsg::ClearUnpinned => {
                self.entries.retain(|e| e.pinned);
                save_entries(&self.entries);
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let handle = icon::from_svg_bytes(ICON_CLIPBOARD).symbolic(true);
        let btn = self
            .core
            .applet
            .icon_button_from_handle(handle)
            .on_press_down(AppletMsg::TogglePopup);

        widget::autosize::autosize(btn, widget::Id::unique()).into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Self::Message> {
        let body = widget::container(build_clipboard_body(
            &self.entries,
            &self.query,
            self.search_id.clone(),
            Some(self.selected),
            Length::Fixed(320.0),
            84,
            false,
            AppletMsg::QueryChanged,
            |_| AppletMsg::CopySelected,
            AppletMsg::CopyEntry,
            AppletMsg::TogglePin,
            AppletMsg::DeleteEntry,
            AppletMsg::ClearUnpinned,
        ))
        .width(Length::Fixed(324.0));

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
    query: String,
    search_id: widget::Id,
    selected: usize,
}

#[derive(Debug, Clone)]
enum OverlayMsg {
    Opened(window::Id),
    Focused(window::Id),
    Unfocused(window::Id),
    Close,
    QueryChanged(String),
    MoveSelection(isize),
    CopySelected,
    CopyEntry(u64),
    TogglePin(u64),
    DeleteEntry(u64),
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
        // Wayland LayerSurfaces emit PlatformSpecific::Wayland(LayerEvent::Focused/Unfocused)
        // rather than Window::Focused/Unfocused in iced_winit.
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
        Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => match key {
            Key::Named(Named::Escape) => Some(OverlayMsg::Close),
            Key::Named(Named::ArrowDown) => Some(OverlayMsg::MoveSelection(1)),
            Key::Named(Named::ArrowUp) => Some(OverlayMsg::MoveSelection(-1)),
            _ => None,
        },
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
        // Tell libcosmic this is a system overlay (like cosmic-launcher), NOT a regular window,
        // so `frosted_system_interface = true` activates real cosmic-comp GPU blur even when
        // `frosted_windows = false`.
        core.set_app_type(cosmic::core::AppType::System);

        let entries = load_entries();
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
                    // OnDemand auto-focuses on map in cosmic-comp AND allows clicking outside
                    // to transfer focus away (firing Window::Unfocused to dismiss cleanly).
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
                query: String::new(),
                search_id: widget::Id::unique(),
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
            OverlayMsg::MoveSelection(delta) => {
                let len = filter_entries(&self.entries, &self.query).len();
                if len > 0 {
                    let next = (self.selected as isize + delta).rem_euclid(len as isize);
                    self.selected = next as usize;
                }
            }
            OverlayMsg::CopySelected => {
                let id = filter_entries(&self.entries, &self.query)
                    .get(self.selected)
                    .map(|e| e.id);
                if let Some(id) = id {
                    return self.update(OverlayMsg::CopyEntry(id));
                }
            }
            OverlayMsg::CopyEntry(id) => {
                if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                    let txt = entry.text.clone();
                    entry.ts = now_epoch();
                    copy_to_wayland(&txt);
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
                let len = filter_entries(&self.entries, &self.query).len();
                if self.selected >= len && len > 0 {
                    self.selected = len - 1;
                }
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
            &self.query,
            self.search_id.clone(),
            Some(self.selected),
            Length::Fill,
            96,
            true,
            OverlayMsg::QueryChanged,
            |_| OverlayMsg::CopySelected,
            OverlayMsg::CopyEntry,
            OverlayMsg::TogglePin,
            OverlayMsg::DeleteEntry,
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
                    // Rich frosted glass tint over cosmic-comp's GPU blur so background text
                    // never distracts while keeping authentic Obsidian glass depth.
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
