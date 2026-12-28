use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use cosmic::{
    Element, Renderer, Theme,
    app::{Core, Task},
    applet,
    iced::{
        Alignment, Color, Event, Font, Length, Pixels, Point, Rectangle, Size, Subscription,
        alignment, font::Weight, mouse, stream, window,
    },
    surface, theme,
    widget::{self, button, canvas, column, row, slider, space, text},
};
use cosmic_applet_aurora::{
    charts::{
        COL_AMBER, COL_CORAL, COL_EMERALD, COL_MUTED, COL_SAPPHIRE, ICON_BATTERY, ICON_POWER,
        ICON_SUN, fill_bar, frosted_card, tinted_icon,
    },
    sensors::{BatteryTelemetry, SensorPaths},
};
use futures::{SinkExt, StreamExt};

const APP_ID: &str = "io.github.aurora.BatteryApplet";

// Authentic macOS Sequoia / iOS battery capsule colors
const APPLE_GREEN: Color = Color::from_rgb(0.188, 0.820, 0.345); // #30D158
const APPLE_YELLOW: Color = Color::from_rgb(1.0, 0.839, 0.039); // #FFD60A
const APPLE_RED: Color = Color::from_rgb(1.0, 0.271, 0.227); // #FF453A

const ICON_KBD_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 3.5a.75.75 0 0 1 .75.75v2a.75.75 0 0 1-1.5 0v-2A.75.75 0 0 1 8 3.5ZM3.7 5.2a.75.75 0 0 1 1.06 0l1.4 1.4a.75.75 0 1 1-1.06 1.06L3.7 6.26a.75.75 0 0 1 0-1.06Zm8.6 0a.75.75 0 0 1 0 1.06l-1.4 1.4a.75.75 0 1 1-1.06-1.06l1.4-1.4a.75.75 0 0 1 1.06 0ZM1.5 10.25a.75.75 0 0 1 .75-.75h2a.75.75 0 0 1 0 1.5h-2a.75.75 0 0 1-.75-.75Zm9.5 0a.75.75 0 0 1 .75-.75h2a.75.75 0 0 1 0 1.5h-2a.75.75 0 0 1-.75-.75ZM5.75 9.5h4.5a.75.75 0 0 1 0 1.5h-4.5a.75.75 0 0 1 0-1.5Zm-2.5 2.75a.75.75 0 0 1 .75-.75h8a.75.75 0 0 1 0 1.5H4a.75.75 0 0 1-.75-.75Z"/></svg>"##;

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<BatteryApplet>(())
}

#[derive(Debug, Clone)]
struct BacklightDevice {
    subsystem: &'static str,
    name: String,
    dir: PathBuf,
    max_brightness: u32,
}

impl BacklightDevice {
    fn read_pct(&self) -> u32 {
        if self.max_brightness == 0 {
            return 0;
        }
        let cur = read_u32(&self.dir.join("brightness")).unwrap_or(0);
        ((cur as f32 / self.max_brightness as f32) * 100.0).round() as u32
    }

    fn set_pct(&self, pct: u32) {
        if self.max_brightness == 0 {
            return;
        }
        let clamped = pct.min(100);
        let raw = ((clamped as f32 / 100.0) * self.max_brightness as f32).round() as u32;
        // Use systemd-logind D-Bus SetBrightness (zero root, works across M5 & all Linux laptops).
        let _ = Command::new("busctl")
            .args([
                "call",
                "org.freedesktop.login1",
                "/org/freedesktop/login1/session/auto",
                "org.freedesktop.login1.Session",
                "SetBrightness",
                "ssu",
                self.subsystem,
                &self.name,
                &raw.to_string(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn read_u32(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse::<u32>().ok()
}

fn discover_display_backlight() -> Option<BacklightDevice> {
    let preferred = PathBuf::from("/sys/class/backlight/apple-panel-bl");
    if let Some(max) = read_u32(&preferred.join("max_brightness"))
        && max > 0
    {
        return Some(BacklightDevice {
            subsystem: "backlight",
            name: "apple-panel-bl".into(),
            dir: preferred,
            max_brightness: max,
        });
    }
    let entries = fs::read_dir("/sys/class/backlight").ok()?;
    for entry in entries.flatten() {
        let dir = entry.path();
        if let Some(max) = read_u32(&dir.join("max_brightness"))
            && max > 0
        {
            return Some(BacklightDevice {
                subsystem: "backlight",
                name: entry.file_name().to_string_lossy().to_string(),
                dir,
                max_brightness: max,
            });
        }
    }
    None
}

fn discover_kbd_backlight() -> Option<BacklightDevice> {
    let preferred = PathBuf::from("/sys/class/leds/kbd_backlight");
    if let Some(max) = read_u32(&preferred.join("max_brightness"))
        && max > 0
    {
        return Some(BacklightDevice {
            subsystem: "leds",
            name: "kbd_backlight".into(),
            dir: preferred,
            max_brightness: max,
        });
    }
    let entries = fs::read_dir("/sys/class/leds").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.contains("kbd_backlight")
            && let Some(max) = read_u32(&entry.path().join("max_brightness"))
            && max > 0
        {
            return Some(BacklightDevice {
                subsystem: "leds",
                name,
                dir: entry.path(),
                max_brightness: max,
            });
        }
    }
    None
}

fn parse_power_profiles(output: &str) -> (String, Vec<String>) {
    let mut active = String::new();
    let mut list = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        let (is_active, rest) = if let Some(r) = trimmed.strip_prefix('*') {
            (true, r.trim())
        } else {
            (false, trimmed)
        };
        if let Some(name) = rest.strip_suffix(':')
            && matches!(name, "power-saver" | "balanced" | "performance")
        {
            if is_active {
                active = name.to_string();
            }
            if !list.iter().any(|p| p == name) {
                list.push(name.to_string());
            }
        }
    }
    // Present in logical macOS/COSMIC order: Power Saver -> Balanced -> Performance.
    let order = ["power-saver", "balanced", "performance"];
    list.sort_by_key(|p| order.iter().position(|o| o == p).unwrap_or(99));
    (active, list)
}

fn query_power_profiles() -> (String, Vec<String>) {
    let Ok(out) = Command::new("powerprofilesctl").arg("list").output() else {
        return (String::new(), Vec::new());
    };
    if !out.status.success() {
        return (String::new(), Vec::new());
    }
    parse_power_profiles(&String::from_utf8_lossy(&out.stdout))
}

fn map_platform_profile(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "low-power" | "quiet" => Some("power-saver"),
        "balanced" | "balanced-performance" => Some("balanced"),
        "performance" => Some("performance"),
        _ => None,
    }
}

fn discover_platform_profile_path() -> Option<PathBuf> {
    let primary = PathBuf::from("/sys/class/platform-profile/platform-profile-0/profile");
    if primary.is_file() {
        return Some(primary);
    }
    if let Ok(entries) = fs::read_dir("/sys/class/platform-profile") {
        for entry in entries.flatten() {
            let p = entry.path().join("profile");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let acpi = PathBuf::from("/sys/firmware/acpi/platform_profile");
    if acpi.is_file() {
        return Some(acpi);
    }
    None
}

fn read_platform_profile_fast(path: Option<&Path>) -> Option<&'static str> {
    let raw = fs::read_to_string(path?).ok()?;
    map_platform_profile(&raw)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BadgeState {
    pct: u32,
    charging: bool,
    low_power: bool,
}

/// Zero-fork, zero-idle-redraw top-bar badge watcher:
/// reads ONLY `capacity`, `status`, and kernel `platform-profile` every 5 s and emits
/// a UI message ONLY when the visible badge state actually changes (0 GPU redraws &
/// 0 `cosmic-panel` wakeups when idle).
fn battery_badge_subscription() -> Subscription<BadgeState> {
    Subscription::run(|| {
        stream::channel(
            8,
            |mut output: futures::channel::mpsc::Sender<BadgeState>| async move {
                let (mut tx, mut rx) = futures::channel::mpsc::channel::<BadgeState>(8);

                thread::spawn(move || {
                    let paths = SensorPaths::discover();
                    if paths.battery_dir.is_none() {
                        return;
                    }
                    let profile_path = discover_platform_profile_path();
                    let read_state = || -> Option<BadgeState> {
                        let (pct, charging) = paths.read_battery_badge()?;
                        let low_power =
                            read_platform_profile_fast(profile_path.as_deref()) == Some("power-saver");
                        Some(BadgeState {
                            pct,
                            charging,
                            low_power,
                        })
                    };

                    let mut last = read_state();
                    loop {
                        thread::sleep(Duration::from_secs(5));
                        let Some(cur) = read_state() else {
                            continue;
                        };
                        if last != Some(cur) {
                            last = Some(cur);
                            if futures::executor::block_on(tx.send(cur)).is_err() {
                                return;
                            }
                        }
                    }
                });

                while let Some(state) = rx.next().await {
                    if output.send(state).await.is_err() {
                        break;
                    }
                }
            },
        )
    })
}

fn profile_label(key: &str) -> &'static str {
    match key {
        "power-saver" => "Battery",
        "balanced" => "Balanced",
        "performance" => "Performance",
        _ => "Mode",
    }
}

fn estimate_eta_minutes(b: &BatteryTelemetry) -> Option<u32> {
    let p_w = b.power_w?;
    if p_w < 0.3 {
        return None;
    }
    let now_wh = b.energy_now_wh?;
    if b.status.eq_ignore_ascii_case("Discharging") {
        let hours = now_wh / p_w;
        let mins = (hours * 60.0).round() as u32;
        if mins > 0 && mins < 48 * 60 {
            return Some(mins);
        }
    } else if b.status.eq_ignore_ascii_case("Charging") {
        let full_wh = b.energy_full_wh?;
        let target_ratio = b.charge_limit_pct.unwrap_or(100).clamp(50, 100) as f32 / 100.0;
        let target_wh = full_wh * target_ratio;
        let rem_wh = (target_wh - now_wh).max(0.0);
        let mins = ((rem_wh / p_w) * 60.0).round() as u32;
        if mins > 0 && mins < 24 * 60 {
            return Some(mins);
        }
    }
    None
}

fn format_eta(mins: u32) -> String {
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 && m > 0 {
        format!("{h}h {m}m")
    } else if h > 0 {
        format!("{h}h")
    } else {
        format!("{m}m")
    }
}

/// Crisp Retina GPU Canvas drawing of the macOS Sequoia / iOS inside-icon battery capsule.
struct MacBatteryBadge {
    pct: u32,
    charging: bool,
    low_power: bool,
    is_dark: bool,
    fg_on: Color,
}

impl<M> canvas::Program<M, Theme> for MacBatteryBadge {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w < 10.0 || h < 8.0 {
            return vec![frame.into_geometry()];
        }

        let pct = self.pct.min(100);
        // Crisp 1.35px symbolic stroke matching Wi-Fi / Bluetooth / Clipboard / Power icon weight
        let stroke_w = (h * 0.096).clamp(1.25, 1.8);
        let half_s = stroke_w * 0.5;
        let nub_w = (h * 0.125).clamp(1.6, 2.8);
        let nub_gap = (h * 0.045).clamp(0.55, 1.2);
        let body_w = (w - nub_w - nub_gap).max(10.0);
        let body_h = h;

        // Inset outer stroke path by half stroke width so every edge stays pixel-sharp
        let rect_x = half_s;
        let rect_y = half_s;
        let rect_w = (body_w - stroke_w).max(6.0);
        let rect_h = (body_h - stroke_w).max(6.0);
        // Smooth Apple squircle-like rounded corners (~33% of height)
        let radius = (rect_h * 0.33).clamp(3.6, 7.0);

        let is_low = pct <= 20 && !self.charging;

        // Authentic macOS crisp symbolic shell + clean inset dark halo + subtle charge fill + sharp digits
        let (fill_col, border_col, text_col) = if self.charging {
            (
                Color {
                    a: if self.is_dark { 0.34 } else { 0.26 },
                    ..APPLE_GREEN
                },
                Color {
                    a: 0.94,
                    ..APPLE_GREEN
                },
                if self.is_dark {
                    Color::from_rgb(0.95, 1.0, 0.96)
                } else {
                    Color::from_rgb(0.04, 0.28, 0.10)
                },
            )
        } else if is_low {
            (
                Color {
                    a: if self.is_dark { 0.42 } else { 0.30 },
                    ..APPLE_RED
                },
                Color {
                    a: 0.96,
                    ..APPLE_RED
                },
                if self.is_dark {
                    Color::from_rgb(1.0, 0.95, 0.95)
                } else {
                    Color::from_rgb(0.58, 0.06, 0.05)
                },
            )
        } else if self.low_power {
            (
                Color {
                    a: if self.is_dark { 0.30 } else { 0.24 },
                    ..APPLE_YELLOW
                },
                Color {
                    a: 0.92,
                    ..APPLE_YELLOW
                },
                Color {
                    a: 1.0,
                    ..self.fg_on
                },
            )
        } else {
            // Normal discharging: bright crisp fg_on shell matching Wi-Fi / Volume / Bell luminance
            (
                Color {
                    a: if self.is_dark { 0.22 } else { 0.17 },
                    ..self.fg_on
                },
                Color {
                    a: if self.is_dark { 0.88 } else { 0.82 },
                    ..self.fg_on
                },
                Color {
                    a: 1.0,
                    ..self.fg_on
                },
            )
        };

        let body_path = canvas::Path::rounded_rectangle(
            Point::new(rect_x, rect_y),
            Size::new(rect_w, rect_h),
            radius.into(),
        );

        // 1. Clean proportional inner charge pill with authentic macOS dark halo inset from outer shell
        if pct > 0 {
            let halo_inset = stroke_w * 1.15;
            let inner_x = rect_x + halo_inset;
            let inner_y = rect_y + halo_inset;
            let inner_w = (rect_w - halo_inset * 2.0).max(2.0);
            let inner_h = (rect_h - halo_inset * 2.0).max(2.0);
            let inner_r = (radius - halo_inset * 0.85).max(1.6);

            let fill_w = (inner_w * (pct as f32 / 100.0)).clamp(inner_r * 1.2, inner_w);
            let right_r = if pct >= 95 {
                inner_r
            } else {
                (inner_r * 0.35).max(1.0)
            };
            let fill_path = canvas::Path::rounded_rectangle(
                Point::new(inner_x, inner_y),
                Size::new(fill_w, inner_h),
                cosmic::iced::border::Radius {
                    top_left: inner_r,
                    top_right: right_r,
                    bottom_right: right_r,
                    bottom_left: inner_r,
                },
            );
            frame.fill(&fill_path, fill_col);
        }

        // 2. Razor-sharp outer capsule border matching neighboring symbolic icons
        frame.stroke(
            &body_path,
            canvas::Stroke::default()
                .with_color(border_col)
                .with_width(stroke_w),
        );

        // 3. Snug Apple D-shaped positive terminal nub
        let nub_h = (rect_h * 0.42).clamp(4.5, 9.5);
        let nub_y = (body_h - nub_h) * 0.5;
        let nub_path = canvas::Path::rounded_rectangle(
            Point::new(body_w + nub_gap, nub_y),
            Size::new(nub_w, nub_h),
            cosmic::iced::border::Radius {
                top_left: 0.25,
                top_right: nub_w,
                bottom_right: nub_w,
                bottom_left: 0.25,
            },
        );
        frame.fill(&nub_path, border_col);

        // 4. Crisp Bold centered percentage digits with high contrast & zero haze
        let label = format!("{pct}");
        let font_px = if pct >= 100 {
            (rect_h * 0.72).clamp(8.8, 20.0)
        } else {
            (rect_h * 0.82).clamp(10.0, 23.0)
        };
        let mut num_font: Font = cosmic::font::default();
        num_font.weight = Weight::Bold;

        frame.fill_text(canvas::Text {
            content: label,
            position: Point::new(body_w * 0.5, body_h * 0.5),
            color: text_col,
            size: Pixels(font_px),
            font: num_font,
            align_x: cosmic::iced::widget::text::Alignment::Center,
            align_y: alignment::Vertical::Center,
            ..Default::default()
        });

        vec![frame.into_geometry()]
    }
}

struct BatteryApplet {
    core: Core,
    popup: Option<window::Id>,
    size: Size,
    sensor_paths: SensorPaths,
    battery: Option<BatteryTelemetry>,
    display_bl: Option<BacklightDevice>,
    kbd_bl: Option<BacklightDevice>,
    display_pct: u32,
    kbd_pct: u32,
    power_profile: String,
    power_profiles: Vec<String>,
}

#[derive(Debug, Clone)]
enum Message {
    BadgeChanged(BadgeState),
    PopupTick,
    Size(Size),
    TogglePopup,
    PopupClosed(window::Id),
    SetPowerProfile(String),
    SetDisplayBrightness(u32),
    SetKbdBrightness(u32),
    OpenPowerSettings,
}

impl BatteryApplet {
    fn refresh_popup(&mut self) {
        self.battery = self.sensor_paths.read_battery();
        if let Some(ref bl) = self.display_bl {
            self.display_pct = bl.read_pct();
        }
        if let Some(ref kbd) = self.kbd_bl {
            self.kbd_pct = kbd.read_pct();
        }
        let (active, list) = query_power_profiles();
        self.power_profile = active;
        self.power_profiles = list;
    }
}

impl cosmic::Application for BatteryApplet {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;

    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        let sensor_paths = SensorPaths::discover();
        let display_bl = discover_display_backlight();
        let kbd_bl = discover_kbd_backlight();
        let mut app = Self {
            core,
            popup: None,
            size: Size::new(36.0, 24.0),
            sensor_paths,
            battery: None,
            display_bl,
            kbd_bl,
            display_pct: 50,
            kbd_pct: 0,
            power_profile: String::new(),
            power_profiles: Vec::new(),
        };
        app.refresh_popup();
        (app, Task::none())
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let mut subs = vec![
            battery_badge_subscription().map(Message::BadgeChanged),
            cosmic::iced::event::listen_with(|event, _status, id| {
                if let Event::Window(
                    window::Event::Resized(size) | window::Event::Opened { position: _, size },
                ) = event
                    && id == window::Id::RESERVED
                {
                    Some(Message::Size(size))
                } else {
                    None
                }
            }),
        ];
        if self.popup.is_some() {
            subs.push(
                cosmic::iced::time::every(Duration::from_secs(2)).map(|_| Message::PopupTick),
            );
        }
        Subscription::batch(subs)
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet::style())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Self::Message> {
        Some(Message::PopupClosed(id))
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Size(size) => self.size = size,
            Message::BadgeChanged(state) => {
                if let Some(ref mut b) = self.battery {
                    b.capacity_pct = state.pct;
                    b.status = if state.charging {
                        "Charging".into()
                    } else if b.status.eq_ignore_ascii_case("Charging") {
                        "Discharging".into()
                    } else {
                        b.status.clone()
                    };
                } else {
                    self.battery = self.sensor_paths.read_battery();
                }
                if state.low_power {
                    self.power_profile = "power-saver".into();
                } else if self.power_profile == "power-saver" {
                    self.power_profile = "balanced".into();
                }
            }
            Message::PopupTick => {
                if self.popup.is_some() {
                    self.refresh_popup();
                }
            }
            Message::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
                self.refresh_popup();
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
            Message::PopupClosed(id) => {
                self.popup.take_if(|stored| stored == &id);
            }
            Message::SetPowerProfile(profile) => {
                let _ = Command::new("powerprofilesctl")
                    .args(["set", &profile])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                self.power_profile = profile;
            }
            Message::SetDisplayBrightness(pct) => {
                self.display_pct = pct.min(100);
                if let Some(ref bl) = self.display_bl {
                    bl.set_pct(self.display_pct);
                }
            }
            Message::SetKbdBrightness(pct) => {
                self.kbd_pct = pct.min(100);
                if let Some(ref kbd) = self.kbd_bl {
                    kbd.set_pct(self.kbd_pct);
                }
            }
            Message::OpenPowerSettings => {
                let _ = Command::new("cosmic-settings")
                    .arg("power")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let (_, icon_h) = self.core.applet.suggested_size(true);
        let (pad_major, pad_minor) = self.core.applet.suggested_padding(true);
        let sys_theme = self.core.system_theme();
        let cosmic = sys_theme.cosmic();
        let fg_on = Color::from(cosmic.background(sys_theme.transparent).on);

        let (content, content_w): (Element<'_, Message>, f32) = if let Some(ref b) = self.battery {
            let charging = b.status.eq_ignore_ascii_case("Charging");
            let low_power = self.power_profile == "power-saver";
            // Exact optical height matching 14px Clipboard / Tiling / Bell / Power icons inside 16px grid
            let badge_h = (f32::from(icon_h) * 0.875).round().max(14.0);
            let badge_w = (badge_h * 1.88).round();

            let badge = canvas(MacBatteryBadge {
                pct: b.capacity_pct,
                charging,
                low_power,
                is_dark: cosmic.is_dark,
                fg_on,
            })
            .width(Length::Fixed(badge_w))
            .height(Length::Fixed(badge_h));

            if charging {
                let bolt_sz = (f32::from(icon_h) * 0.62).clamp(10.0, 18.0);
                (
                    row![badge, tinted_icon(ICON_POWER, bolt_sz, APPLE_GREEN)]
                        .align_y(Alignment::Center)
                        .spacing(1)
                        .into(),
                    badge_w + 1.0 + bolt_sz,
                )
            } else {
                (badge.into(), badge_w)
            }
        } else {
            // Desktop PC without battery: crisp power glyph
            (
                tinted_icon(ICON_BATTERY, f32::from(icon_h), fg_on),
                f32::from(icon_h),
            )
        };

        // Match libcosmic's button_from_element exact sizing so X-CosmicShrinkable overlap
        // aligns edge-to-edge spacing identically with Audio, Bluetooth, Wi-Fi, and Notifications.
        let (pad_h, pad_v) = if self.core.applet.is_horizontal() {
            (pad_major.saturating_sub(2), pad_minor)
        } else {
            (pad_minor, pad_major.saturating_sub(2))
        };
        let btn = button::custom(widget::layer_container(content).center(Length::Fill))
            .width(Length::Fixed(content_w + f32::from(2 * pad_h)))
            .height(Length::Fixed(f32::from(icon_h + 2 * pad_v)))
            .padding(0)
            .class(theme::Button::AppletIcon)
            .on_press_down(Message::TogglePopup);

        widget::autosize::autosize(btn, widget::Id::new("aurora-battery-autosize")).into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Self::Message> {
        fn pad_section<'a>(
            content: Element<'a, Message>,
        ) -> widget::Container<'a, Message, cosmic::Theme> {
            widget::container(content)
                .padding([0, 10])
                .width(Length::Fill)
        }

        let mut body = column![]
            .spacing(8)
            .padding([10, 0])
            .width(Length::Fixed(310.0));

        // 1. Battery Hero Card
        if let Some(ref b) = self.battery {
            let charging = b.status.eq_ignore_ascii_case("Charging");
            let low = b.capacity_pct <= 20 && !charging;
            let low_power = self.power_profile == "power-saver";
            let accent_col = if charging {
                APPLE_GREEN
            } else if low {
                APPLE_RED
            } else if low_power {
                APPLE_YELLOW
            } else {
                COL_SAPPHIRE
            };

            let status_line = if charging {
                let mut s = "Charging".to_string();
                if let Some(mins) = estimate_eta_minutes(b) {
                    let target = b.charge_limit_pct.filter(|&l| l < 100);
                    if let Some(lim) = target {
                        s.push_str(&format!(" · {} to {}%", format_eta(mins), lim));
                    } else {
                        s.push_str(&format!(" · {} to full", format_eta(mins)));
                    }
                }
                if let Some(w) = b.power_w
                    && w >= 0.3
                {
                    s.push_str(&format!(" · +{w:.1}W"));
                }
                s
            } else if b.status.eq_ignore_ascii_case("Discharging") {
                let mut s = "On Battery".to_string();
                if let Some(mins) = estimate_eta_minutes(b) {
                    s.push_str(&format!(" · ~{} left", format_eta(mins)));
                }
                if let Some(w) = b.power_w
                    && w >= 0.3
                {
                    s.push_str(&format!(" · {w:.1}W"));
                }
                s
            } else if b.charge_limit_pct.is_some_and(|l| l < 100) {
                format!(
                    "Plugged In · Held at {}% Limit",
                    b.charge_limit_pct.unwrap_or(80)
                )
            } else {
                format!("Plugged In · {}", b.status)
            };

            let mut meta_parts: Vec<String> = Vec::new();
            if let Some(h) = b.health_pct {
                meta_parts.push(format!("Health {h:.1}%"));
            }
            if let Some(cycles) = b.cycle_count {
                meta_parts.push(format!("{cycles} cycles"));
            }
            if let Some(t) = b.temp_c {
                meta_parts.push(format!("{t:.1}°C"));
            }

            let mut card_col = column![
                row![
                    tinted_icon(
                        if charging { ICON_POWER } else { ICON_BATTERY },
                        16.0,
                        accent_col
                    ),
                    column![
                        text::body("Battery"),
                        text::caption(status_line).class(theme::Text::Color(COL_MUTED)),
                    ]
                    .spacing(1),
                    space::horizontal(),
                    text::title4(format!("{}%", b.capacity_pct))
                        .class(theme::Text::Color(accent_col)),
                ]
                .align_y(Alignment::Center)
                .spacing(8),
                fill_bar(b.capacity_pct as f32 / 100.0, accent_col, Length::Fill, 6.0),
            ]
            .spacing(6);

            if !meta_parts.is_empty() {
                card_col = card_col.push(
                    text::caption(meta_parts.join(" · ")).class(theme::Text::Color(COL_MUTED)),
                );
            }

            body = body.push(pad_section(frosted_card(card_col.into())));
        }

        // 2. Power Mode Card (100% synced with COSMIC Settings -> Power & Battery)
        if !self.power_profiles.is_empty() {
            let mut mode_row = row![].spacing(4);
            for prof in &self.power_profiles {
                let active = *prof == self.power_profile;
                let label = profile_label(prof);
                let p_clone = prof.clone();
                mode_row = mode_row.push(
                    button::custom(
                        text::caption(label)
                            .width(Length::Fill)
                            .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 6])
                    .class(if active {
                        theme::Button::Suggested
                    } else {
                        theme::Button::Standard
                    })
                    .on_press(Message::SetPowerProfile(p_clone)),
                );
            }

            let mode_col = column![
                row![
                    tinted_icon(
                        ICON_POWER,
                        13.0,
                        if self.power_profile == "power-saver" {
                            APPLE_YELLOW
                        } else if self.power_profile == "performance" {
                            COL_CORAL
                        } else {
                            COL_EMERALD
                        }
                    ),
                    text::caption("Power Mode"),
                    space::horizontal(),
                    text::caption(profile_label(&self.power_profile))
                        .class(theme::Text::Color(COL_MUTED)),
                ]
                .align_y(Alignment::Center)
                .spacing(6),
                mode_row,
            ]
            .spacing(6);

            body = body.push(pad_section(frosted_card(mode_col.into())));
        }

        // 3. Display & Keyboard Brightness Card (via systemd-logind D-Bus)
        if self.display_bl.is_some() || self.kbd_bl.is_some() {
            let mut bright_col = column![].spacing(8);

            if self.display_bl.is_some() {
                bright_col = bright_col.push(
                    column![
                        row![
                            tinted_icon(ICON_SUN, 14.0, COL_AMBER),
                            text::caption("Display Brightness"),
                            space::horizontal(),
                            text::caption(format!("{}%", self.display_pct))
                                .class(theme::Text::Color(COL_MUTED)),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(6),
                        slider(0..=100, self.display_pct, Message::SetDisplayBrightness).step(2u32),
                    ]
                    .spacing(3),
                );
            }

            if self.kbd_bl.is_some() {
                bright_col = bright_col.push(
                    column![
                        row![
                            tinted_icon(ICON_KBD_LIGHT, 14.0, COL_SAPPHIRE),
                            text::caption("Keyboard Backlight"),
                            space::horizontal(),
                            text::caption(format!("{}%", self.kbd_pct))
                                .class(theme::Text::Color(COL_MUTED)),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(6),
                        slider(0..=100, self.kbd_pct, Message::SetKbdBrightness).step(5u32),
                    ]
                    .spacing(3),
                );
            }

            body = body.push(pad_section(frosted_card(bright_col.into())));
        }

        // 4. Power & Battery Settings shortcut
        body = body.push(pad_section(
            button::standard("Power & Battery Settings")
                .on_press(Message::OpenPowerSettings)
                .width(Length::Fill)
                .into(),
        ));

        self.core
            .applet
            .popup_container(widget::container(body))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_m5_power_profiles() {
        let sample = "\
* balanced:
    PlatformDriver:\tplatform_profile

  power-saver:
    PlatformDriver:\tplatform_profile
";
        let (active, list) = parse_power_profiles(sample);
        assert_eq!(active, "balanced");
        assert_eq!(list, vec!["power-saver", "balanced"]);
    }

    #[test]
    fn maps_kernel_platform_profiles() {
        assert_eq!(map_platform_profile("low-power\n"), Some("power-saver"));
        assert_eq!(map_platform_profile("quiet"), Some("power-saver"));
        assert_eq!(map_platform_profile("balanced\n"), Some("balanced"));
        assert_eq!(map_platform_profile("performance"), Some("performance"));
        assert_eq!(map_platform_profile("unknown"), None);
    }

    #[test]
    fn computes_discharging_and_charging_eta() {
        let mut b = BatteryTelemetry {
            capacity_pct: 96,
            status: "Discharging".into(),
            energy_now_wh: Some(58.9),
            energy_full_wh: Some(64.5),
            power_w: Some(4.0),
            ..Default::default()
        };
        assert_eq!(estimate_eta_minutes(&b), Some(884)); // 14h 44m
        assert_eq!(format_eta(884), "14h 44m");

        b.status = "Charging".into();
        b.energy_now_wh = Some(32.25);
        b.power_w = Some(32.25);
        b.charge_limit_pct = Some(80);
        // target = 64.5 * 0.8 = 51.6 Wh -> remaining = 19.35 Wh -> 36 mins
        assert_eq!(estimate_eta_minutes(&b), Some(36));
        assert_eq!(format_eta(36), "36m");
    }
}
