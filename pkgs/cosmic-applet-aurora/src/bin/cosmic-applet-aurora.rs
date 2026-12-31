use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

use cosmic::{
    Element,
    app::{Core, Task},
    applet,
    iced::{Alignment, Background, Border, Color, Event, Length, Size, Subscription, window},
    surface, theme,
    widget::{self, button, column, divider, icon, row, slider, space, text, toggler},
};
use cosmic_applet_aurora::{
    charts::{
        COL_AMBER, COL_EMERALD, COL_MUTED, COL_ORANGE, COL_SAPPHIRE, COL_SKY, COL_VIOLET,
        ICON_BATTERY, ICON_CAST, ICON_CURSOR, ICON_LID, ICON_MESH, ICON_NIGHT, ICON_REFRESH,
        ICON_REMOTE, ICON_SUN, ICON_TRUETONE, frosted_card, tinted_icon,
    },
    privacy::{self, PrivacySnapshot},
    sensors::{HardwareSensors, SensorPaths},
};

const APP_ID: &str = "io.github.aurora.ControlCenterApplet";

const CONTROL_CENTER_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#ffffff" fill-rule="evenodd" d="M4.2 1.5h7.6a3 3 0 0 1 0 6H4.2a3 3 0 0 1 0-6Zm0 1.2a1.8 1.8 0 0 0 0 3.6h7.6a1.8 1.8 0 0 0 0-3.6H4.2Z"/><circle cx="4.4" cy="4.5" r="1.45" fill="#ffffff"/><path fill="#ffffff" fill-rule="evenodd" d="M4.2 8.5h7.6a3 3 0 0 1 0 6H4.2a3 3 0 0 1 0-6Zm0 1.2a1.8 1.8 0 0 0 0 3.6h7.6a1.8 1.8 0 0 0 0-3.6H4.2Z"/><circle cx="11.6" cy="11.5" r="1.45" fill="#ffffff"/></svg>"##;

const COLOR_MIC: Color = Color::from_rgb(1.0, 0.624, 0.039);
const COLOR_CAMERA: Color = Color::from_rgb(0.188, 0.820, 0.345);
const COLOR_SCREEN: Color = Color::from_rgb(0.039, 0.518, 1.0);
// Warm Vorssaint/Caffeine amber-orange icon tint while Keep Awake is active.
const COLOR_AWAKE: Color = Color::from_rgb(0.984, 0.640, 0.145);

fn privacy_dot<'a, M: 'a>(color: Color, size: f32) -> Element<'a, M> {
    widget::container(space::horizontal().width(size).height(size))
        .class(theme::Container::Custom(Box::new(move |_t| {
            widget::container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: (size / 2.0).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })))
        .into()
}

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<AuroraControlApplet>(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    System,
    Connect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LidMode {
    Suspend,
    Awake,
    Clamshell,
}

impl LidMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Suspend => "suspend",
            Self::Awake => "awake",
            Self::Clamshell => "clamshell",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.trim() {
            "awake" | "caffeine" => Self::Awake,
            "clamshell" | "ignore" => Self::Clamshell,
            _ => Self::Suspend,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefreshMode {
    ProMotion,
    HighFixed,
    Battery60,
}

#[derive(Debug, Clone, Default)]
struct DisplayModeInfo {
    output: String,
    width: u32,
    height: u32,
    scale: f32,
    current_hz: u32,
    max_hz: u32,
    has_60hz: bool,
    vrr_supported: bool,
    vrr_active: bool,
}

impl DisplayModeInfo {
    fn can_switch(&self) -> bool {
        !self.output.is_empty() && self.width > 0 && self.max_hz >= 90 && self.has_60hz
    }

    fn current_mode(&self) -> RefreshMode {
        if self.current_hz <= 65 {
            RefreshMode::Battery60
        } else if self.vrr_supported && self.vrr_active {
            RefreshMode::ProMotion
        } else {
            RefreshMode::HighFixed
        }
    }
}

#[derive(Debug, Clone, Default)]
struct ControlSnapshot {
    auto_brightness: bool,
    has_display_light: bool,
    true_tone: bool,
    has_true_tone: bool,
    night_light: bool,
    night_light_temp: u32,
    display: DisplayModeInfo,
    lid_mode: String,
    has_lid: bool,
    charge_limit: Option<u32>,
    has_charge_limit: bool,
    has_aurora_bless: bool,

    has_tailscale: bool,
    tailscale_on: bool,
    tailscale_ip: String,
    tailscale_needs_login: bool,

    has_airplay: bool,
    airplay_on: bool,
    has_syncthing: bool,
    syncthing_on: bool,
    has_lan_mouse: bool,
    lan_mouse_on: bool,
    has_rustdesk: bool,
    rustdesk_on: bool,

    has_localsend: bool,
    has_valent: bool,
    has_scrcpy: bool,
    has_bitwarden: bool,
    ssh_agent_active: bool,
}

struct AuroraControlApplet {
    core: Core,
    popup: Option<window::Id>,
    size: Size,
    tab: Tab,
    sensor_paths: SensorPaths,
    sensors: HardwareSensors,
    snap: ControlSnapshot,
    privacy: PrivacySnapshot,
    kernel_cam_mic_dot: bool,
    night_light_temp: u32,
    lid_mode: LidMode,
    status_note: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    TogglePopup,
    PopupClosed(window::Id),
    Size(Size),
    SelectTab(Tab),
    Refresh,
    PrivacyChanged(PrivacySnapshot),
    ToggleAutoBrightness(bool),
    ToggleTrueTone(bool),
    ToggleNightLight(bool),
    NightLightTempChanged(u32),
    SetRefreshMode(RefreshMode),
    SetChargeLimit(u32),
    SetLidMode(LidMode),
    BootMacOsNext,
    ToggleTailscale(bool),
    ToggleAirplay(bool),
    ToggleSyncthing(bool),
    ToggleLanMouse(bool),
    ToggleRustDesk(bool),
    LaunchApp(&'static str),
    OpenUrl(&'static str),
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

fn runtime_state_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("aurora-controls")
}

fn read_lid_mode() -> String {
    if let Ok(rt) = fs::read_to_string(runtime_state_dir().join("lid_mode"))
        && matches!(rt.trim(), "awake" | "caffeine")
    {
        return "awake".into();
    }
    match fs::read_to_string(state_dir().join("lid_mode"))
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("clamshell" | "ignore") => "clamshell".into(),
        _ => "suspend".into(),
    }
}

fn cosmic_comp_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_default();
            PathBuf::from(home).join(".config")
        });
    base.join("cosmic/com.system76.CosmicComp/v1")
}

fn write_atomic(dir: &PathBuf, name: &str, content: &str) {
    let _ = fs::create_dir_all(dir);
    let tmp = dir.join(format!(".{name}.tmp.{}", std::process::id()));
    let target = dir.join(name);
    if fs::write(&tmp, content).is_ok() {
        let _ = fs::rename(&tmp, &target);
    }
}

fn read_flag(name: &str, default: bool) -> bool {
    let p = state_dir().join(name);
    match fs::read_to_string(p).ok().as_deref().map(str::trim) {
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => default,
    }
}

fn read_u32_state(name: &str, default: u32) -> u32 {
    let p = state_dir().join(name);
    fs::read_to_string(p)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(default)
}

fn wake_fifo(fifo_name: &str) {
    if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
        let fifo = PathBuf::from(rt).join(fifo_name);
        if fifo.exists() {
            let _ = Command::new("timeout")
                .args(["0.2", "sh", "-c", &format!("printf '\\n' > {:?}", fifo)])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
}

fn cmd_exists(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file())
    })
}

fn user_unit_active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", unit])
        .status()
        .is_ok_and(|s| s.success())
}

fn system_unit_active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["is-active", "--quiet", unit])
        .status()
        .is_ok_and(|s| s.success())
}

fn spawn_detached(cmd: &str, args: &[&str]) {
    let _ = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for nc in chars.by_ref() {
                if ('@'..='~').contains(&nc) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_display_mode(raw_text: &str) -> DisplayModeInfo {
    let clean = strip_ansi(raw_text);
    let mut blocks: Vec<(String, Vec<&str>)> = Vec::new();
    for line in clean.lines() {
        if !line.starts_with(' ') && !line.trim().is_empty() {
            let name = line.split_whitespace().next().unwrap_or("").to_string();
            if line.contains("(enabled)") {
                blocks.push((name, Vec::new()));
            } else {
                blocks.push((String::new(), Vec::new()));
            }
        } else if let Some(last) = blocks.last_mut()
            && !last.0.is_empty()
        {
            last.1.push(line);
        }
    }

    // Prefer built-in laptop panel (eDP-*) if enabled, else first enabled monitor.
    let chosen = blocks
        .iter()
        .find(|(n, _)| n.starts_with("eDP-"))
        .or_else(|| blocks.iter().find(|(n, _)| !n.is_empty()));

    let Some((output, lines)) = chosen else {
        return DisplayModeInfo::default();
    };

    let mut info = DisplayModeInfo {
        output: output.clone(),
        scale: 1.0,
        ..Default::default()
    };

    let mut modes: Vec<(u32, u32, u32, bool)> = Vec::new();
    for &raw in lines {
        let l = raw.trim();
        if let Some(rest) = l.strip_prefix("Scale:") {
            let num = rest.trim().trim_end_matches('%');
            if let Ok(pct) = num.parse::<f32>()
                && pct > 10.0
            {
                info.scale = pct / 100.0;
            }
        } else if let Some(rest) = l.strip_prefix("Adaptive Sync Support:") {
            info.vrr_supported = rest.trim().eq_ignore_ascii_case("true");
        } else if let Some(rest) = l.strip_prefix("Adaptive Sync:") {
            let v = rest.trim().to_lowercase();
            info.vrr_active = v == "automatic" || v == "true";
        } else if l.contains(" @ ") && l.contains(" Hz") {
            let mut parts = l.split(" @ ");
            if let (Some(res), Some(hz_part)) = (parts.next(), parts.next()) {
                let mut wh = res.trim().split('x');
                if let (Some(ws), Some(hs)) = (wh.next(), wh.next())
                    && let (Ok(w), Ok(h)) = (ws.parse::<u32>(), hs.parse::<u32>())
                {
                    let hz_str = hz_part.split("Hz").next().unwrap_or("").trim();
                    if let Ok(hz_f) = hz_str.parse::<f32>() {
                        let hz = hz_f.round() as u32;
                        let is_curr = l.contains("(current)");
                        modes.push((w, h, hz, is_curr));
                    }
                }
            }
        }
    }

    if let Some(&(w, h, hz, _)) = modes.iter().find(|m| m.3) {
        info.width = w;
        info.height = h;
        info.current_hz = hz;
        for &(mw, mh, mhz, _) in &modes {
            if mw == w && mh == h {
                if mhz > info.max_hz {
                    info.max_hz = mhz;
                }
                if (58..=62).contains(&mhz) {
                    info.has_60hz = true;
                }
            }
        }
    }

    info
}

fn query_display_mode() -> DisplayModeInfo {
    let Ok(out) = Command::new("cosmic-randr").arg("list").output() else {
        return DisplayModeInfo::default();
    };
    if !out.status.success() {
        return DisplayModeInfo::default();
    }
    parse_display_mode(&String::from_utf8_lossy(&out.stdout))
}

fn collect_snapshot(sensors: &HardwareSensors) -> ControlSnapshot {
    let mut s = ControlSnapshot::default();
    s.has_display_light = cmd_exists("aurora-display-light")
        || Command::new("systemctl")
            .args(["--user", "cat", "aurora-display-light.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|st| st.success());
    if s.has_display_light {
        s.auto_brightness = user_unit_active("aurora-display-light.service");
    }

    s.has_true_tone = cmd_exists("aurora-ambient") && sensors.ambient_kelvin.is_some();
    s.true_tone = read_flag("true_tone", true);
    s.night_light = read_flag("night_light", false);
    s.night_light_temp = read_u32_state("night_light_temp", 3800).clamp(2500, 5500);
    s.display = query_display_mode();
    s.lid_mode = read_lid_mode();
    s.has_lid = sensors.battery.is_some() || std::path::Path::new("/proc/acpi/button/lid").exists();

    s.charge_limit = sensors.battery.as_ref().and_then(|b| b.charge_limit_pct);
    s.has_charge_limit = s.charge_limit.is_some() && cmd_exists("aurora-charge-limit");
    s.has_aurora_bless = cmd_exists("aurora-bless");

    s.has_tailscale = cmd_exists("tailscale");
    if s.has_tailscale {
        if let Ok(out) = Command::new("tailscale").args(["ip", "-4"]).output()
            && out.status.success()
        {
            s.tailscale_ip = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
        }
        if let Ok(out) = Command::new("tailscale").args(["status", "--json"]).output() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if txt.contains("\"BackendState\": \"Running\"")
                || txt.contains("\"BackendState\":\"Running\"")
            {
                s.tailscale_on = true;
            } else if txt.contains("NeedsLogin") {
                s.tailscale_needs_login = true;
            }
        }
        if !s.tailscale_ip.is_empty() {
            s.tailscale_on = true;
        }
    }

    s.has_airplay = cmd_exists("uxplay");
    if s.has_airplay {
        s.airplay_on = user_unit_active("uxplay-airplay.service");
    }

    s.has_syncthing = cmd_exists("syncthing");
    if s.has_syncthing {
        s.syncthing_on = user_unit_active("syncthing.service");
    }

    s.has_lan_mouse = cmd_exists("lan-mouse");
    if s.has_lan_mouse {
        s.lan_mouse_on = user_unit_active("lan-mouse.service");
    }

    s.has_rustdesk = cmd_exists("rustdesk");
    if s.has_rustdesk {
        s.rustdesk_on = system_unit_active("rustdesk.service");
    }

    s.has_localsend = cmd_exists("localsend_app") || cmd_exists("localsend");
    s.has_valent = cmd_exists("valent");
    s.has_scrcpy = cmd_exists("android-mirror") || cmd_exists("scrcpy");
    s.has_bitwarden = cmd_exists("bitwarden");
    if let Some(home) = std::env::var_os("HOME") {
        s.ssh_agent_active = PathBuf::from(home).join(".bitwarden-ssh-agent.sock").exists();
    }

    s
}

fn apply_color_temperature_now(night_light: bool, night_temp: u32, true_tone: bool) {
    if night_light {
        write_atomic(
            &cosmic_comp_dir(),
            "color_temperature",
            &format!("{}\n", night_temp.clamp(1500, 6500)),
        );
    } else if !true_tone {
        write_atomic(&cosmic_comp_dir(), "color_temperature", "6500\n");
    }
    wake_fifo("aurora-ambient.wake");
}

impl cosmic::Application for AuroraControlApplet {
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
        let sensors = sensor_paths.read();
        let snap = collect_snapshot(&sensors);
        let night_light_temp = snap.night_light_temp;
        let lid_mode = LidMode::from_str(&snap.lid_mode);
        (
            Self {
                core,
                popup: None,
                size: Size::new(24.0, 24.0),
                tab: Tab::System,
                sensor_paths,
                sensors,
                snap,
                privacy: PrivacySnapshot::default(),
                kernel_cam_mic_dot: privacy::kernel_cam_mic_indicator_active(),
                night_light_temp,
                lid_mode,
                status_note: None,
            },
            Task::none(),
        )
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let resize_sub = cosmic::iced::event::listen_with(|event, _status, id| {
            if let Event::Window(
                window::Event::Resized(size) | window::Event::Opened { position: _, size },
            ) = event
                && id == window::Id::RESERVED
            {
                Some(Message::Size(size))
            } else {
                None
            }
        });

        let privacy_sub = privacy::subscription().map(Message::PrivacyChanged);

        // Zero background polling while popup is closed; privacy stream is pure event-driven epoll!
        if self.popup.is_some() {
            Subscription::batch([
                resize_sub,
                privacy_sub,
                cosmic::iced::time::every(Duration::from_secs(3)).map(|_| Message::Refresh),
            ])
        } else {
            Subscription::batch([resize_sub, privacy_sub])
        }
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet::style())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Self::Message> {
        Some(Message::PopupClosed(id))
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Size(size) => {
                self.size = size;
            }
            Message::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }

                self.sensors = self.sensor_paths.read();
                self.snap = collect_snapshot(&self.sensors);
                self.night_light_temp = self.snap.night_light_temp;
                self.lid_mode = LidMode::from_str(&self.snap.lid_mode);
                self.status_note = None;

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
            Message::SelectTab(tab) => {
                self.tab = tab;
            }
            Message::Refresh => {
                self.sensors = self.sensor_paths.read();
                self.snap = collect_snapshot(&self.sensors);
                self.lid_mode = LidMode::from_str(&self.snap.lid_mode);
            }
            Message::PrivacyChanged(privacy) => {
                self.privacy = privacy;
            }
            Message::ToggleAutoBrightness(enable) => {
                let action = if enable { "start" } else { "stop" };
                spawn_detached("systemctl", &["--user", action, "aurora-display-light.service"]);
                self.snap.auto_brightness = enable;
            }
            Message::ToggleTrueTone(enable) => {
                write_atomic(
                    &state_dir(),
                    "true_tone",
                    if enable { "1\n" } else { "0\n" },
                );
                self.snap.true_tone = enable;
                apply_color_temperature_now(
                    self.snap.night_light,
                    self.night_light_temp,
                    enable,
                );
            }
            Message::ToggleNightLight(enable) => {
                write_atomic(
                    &state_dir(),
                    "night_light",
                    if enable { "1\n" } else { "0\n" },
                );
                write_atomic(
                    &state_dir(),
                    "night_light_temp",
                    &format!("{}\n", self.night_light_temp),
                );
                self.snap.night_light = enable;
                apply_color_temperature_now(
                    enable,
                    self.night_light_temp,
                    self.snap.true_tone,
                );
            }
            Message::NightLightTempChanged(k) => {
                let snapped = ((k + 50) / 100) * 100;
                self.night_light_temp = snapped.clamp(2500, 5500);
                write_atomic(
                    &state_dir(),
                    "night_light_temp",
                    &format!("{}\n", self.night_light_temp),
                );
                if self.snap.night_light {
                    apply_color_temperature_now(
                        true,
                        self.night_light_temp,
                        self.snap.true_tone,
                    );
                }
            }
            Message::SetRefreshMode(mode) => {
                let d = &self.snap.display;
                if d.can_switch() {
                    let (hz, vrr) = match mode {
                        RefreshMode::ProMotion => (d.max_hz, "automatic"),
                        RefreshMode::HighFixed => (d.max_hz, "false"),
                        RefreshMode::Battery60 => (60, "false"),
                    };
                    let w = d.width.to_string();
                    let h = d.height.to_string();
                    let hz_s = hz.to_string();
                    let scale_s = format!("{:.2}", d.scale);
                    let mut args: Vec<&str> = vec![
                        "mode",
                        &d.output,
                        &w,
                        &h,
                        "--refresh",
                        &hz_s,
                        "--scale",
                        &scale_s,
                    ];
                    if d.vrr_supported {
                        args.push("--adaptive-sync");
                        args.push(vrr);
                    }
                    spawn_detached("cosmic-randr", &args);
                    self.snap.display.current_hz = hz;
                    self.snap.display.vrr_active = vrr == "automatic";
                }
            }
            Message::SetChargeLimit(pct) => {
                let arg = if pct <= 80 { "80" } else { "100" };
                spawn_detached("pkexec", &["aurora-charge-limit", arg]);
                self.snap.charge_limit = Some(if pct <= 80 { 80 } else { 100 });
                self.status_note = Some(format!("Battery charge limit set to {arg}%"));
            }
            Message::SetLidMode(mode) => {
                self.lid_mode = mode;
                self.snap.lid_mode = mode.as_str().into();
                let rt_file = runtime_state_dir().join("lid_mode");
                match mode {
                    LidMode::Awake => {
                        // Session-only Caffeine override (resets cleanly to Suspend on reboot).
                        write_atomic(&runtime_state_dir(), "lid_mode", "awake\n");
                        if let Ok(persisted) = fs::read_to_string(state_dir().join("lid_mode"))
                            && matches!(persisted.trim(), "awake" | "caffeine")
                        {
                            write_atomic(&state_dir(), "lid_mode", "suspend\n");
                        }
                    }
                    LidMode::Suspend | LidMode::Clamshell => {
                        let _ = fs::remove_file(&rt_file);
                        write_atomic(&state_dir(), "lid_mode", &format!("{}\n", mode.as_str()));
                    }
                }
                wake_fifo("aurora-lid-guard.wake");
            }
            Message::BootMacOsNext => {
                spawn_detached(
                    "sh",
                    &[
                        "-c",
                        "if pkexec aurora-bless --set-boot-macos --next --yes; then notify-send -e -t 4000 -i system-reboot-symbolic 'Next Boot: macOS' 'Reboot whenever ready to start macOS once.'; fi",
                    ],
                );
                self.status_note = Some("Requested Touch ID to bless macOS for next boot".into());
            }
            Message::ToggleTailscale(enable) => {
                if enable {
                    if self.snap.tailscale_needs_login {
                        spawn_detached("cosmic-term", &["-e", "tailscale", "up"]);
                    } else {
                        spawn_detached("tailscale", &["up"]);
                    }
                } else {
                    spawn_detached("tailscale", &["down"]);
                }
                self.snap.tailscale_on = enable;
            }
            Message::ToggleAirplay(enable) => {
                let action = if enable { "start" } else { "stop" };
                spawn_detached("systemctl", &["--user", action, "uxplay-airplay.service"]);
                self.snap.airplay_on = enable;
            }
            Message::ToggleSyncthing(enable) => {
                let action = if enable { "start" } else { "stop" };
                spawn_detached("systemctl", &["--user", action, "syncthing.service"]);
                self.snap.syncthing_on = enable;
            }
            Message::ToggleLanMouse(enable) => {
                let action = if enable { "start" } else { "stop" };
                spawn_detached("systemctl", &["--user", action, "lan-mouse.service"]);
                self.snap.lan_mouse_on = enable;
            }
            Message::ToggleRustDesk(enable) => {
                let action = if enable { "start" } else { "stop" };
                spawn_detached("systemctl", &[action, "rustdesk.service"]);
                self.snap.rustdesk_on = enable;
            }
            Message::LaunchApp(app) => {
                match app {
                    "localsend" => {
                        if cmd_exists("localsend_app") {
                            spawn_detached("localsend_app", &[]);
                        } else {
                            spawn_detached("localsend", &[]);
                        }
                    }
                    "scrcpy" => {
                        if cmd_exists("android-mirror") {
                            spawn_detached("android-mirror", &[]);
                        } else {
                            spawn_detached("scrcpy", &[]);
                        }
                    }
                    other => spawn_detached(other, &[]),
                }
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
            }
            Message::OpenUrl(url) => {
                spawn_detached("xdg-open", &[url]);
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
        let handle = icon::from_svg_bytes(CONTROL_CENTER_SVG).symbolic(true);
        let (icon_w, icon_h) = self.core.applet.suggested_size(true);
        let (pad_major, pad_minor) = self.core.applet.suggested_padding(true);
        let (pad_x, pad_y) = if self.core.applet.is_horizontal() {
            (pad_major, pad_minor)
        } else {
            (pad_minor, pad_major)
        };

        let show_cam = !self.kernel_cam_mic_dot && !self.privacy.camera_apps.is_empty();
        let show_mic = !self.kernel_cam_mic_dot && !self.privacy.mic_apps.is_empty();
        let show_screen = !self.privacy.screen_apps.is_empty();
        let awake_tint = self.lid_mode == LidMode::Awake;

        if !show_cam && !show_mic && !show_screen && !awake_tint {
            let btn = self
                .core
                .applet
                .icon_button_from_handle(handle)
                .on_press_down(Message::TogglePopup);
            return widget::autosize::autosize(btn, widget::Id::unique()).into();
        }

        let cc_icon: Element<'_, Self::Message> = if awake_tint {
            tinted_icon(CONTROL_CENTER_SVG, f32::from(icon_w), COLOR_AWAKE)
        } else {
            icon::icon(handle).size(icon_w).into()
        };

        if !show_cam && !show_mic && !show_screen {
            let btn = button::custom(
                widget::container(cc_icon)
                    .center_x(Length::Fixed(f32::from(icon_w + 2 * pad_x)))
                    .center_y(Length::Fixed(f32::from(icon_h + 2 * pad_y))),
            )
            .padding(0)
            .class(theme::Button::AppletIcon)
            .on_press_down(Message::TogglePopup);
            return widget::autosize::autosize(btn, widget::Id::unique()).into();
        }

        let dot_sz = (icon_h as f32 * 0.42).clamp(6.0, 10.0);
        let mut content = row![].align_y(Alignment::Center).spacing(4);
        if show_cam {
            content = content.push(privacy_dot(COLOR_CAMERA, dot_sz));
        }
        if show_mic {
            content = content.push(privacy_dot(COLOR_MIC, dot_sz));
        }
        if show_screen {
            content = content.push(privacy_dot(COLOR_SCREEN, dot_sz));
        }
        content = content.push(cc_icon);

        let btn = button::custom(
            widget::container(content)
                .center_y(Length::Fixed(f32::from(icon_h + 2 * pad_y)))
                .padding([0, pad_x]),
        )
        .padding(0)
        .class(theme::Button::AppletIcon)
        .on_press_down(Message::TogglePopup);

        widget::autosize::autosize(btn, widget::Id::unique()).into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Self::Message> {
        fn pad_section<'a>(
            content: Element<'a, Message>,
        ) -> widget::Container<'a, Message, cosmic::Theme> {
            widget::container(content)
                .padding([0, 10])
                .width(Length::Fill)
        }
        fn compact_action<'a>(
            content: Element<'a, Message>,
            msg: Message,
        ) -> widget::Button<'a, Message> {
            button::custom(content)
                .padding([5, 8])
                .width(Length::Fill)
                .class(theme::Button::MenuItem)
                .on_press(msg)
        }

        let tab_btn = |label: &'static str, target: Tab| {
            let active = self.tab == target;
            button::custom(
                text::caption(label)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([5, 10])
            .class(if active {
                theme::Button::Suggested
            } else {
                theme::Button::Standard
            })
            .on_press(Message::SelectTab(target))
        };

        let mut body = column![]
            .spacing(7)
            .padding([10, 0])
            .width(Length::Fixed(318.0));

        // Active macOS-style Privacy "In Use" card (hidden completely when idle)
        if self.privacy.any_active() {
            let mut in_use = column![].spacing(4);
            if !self.privacy.camera_apps.is_empty() {
                in_use = in_use.push(
                    row![
                        privacy_dot(COLOR_CAMERA, 8.0),
                        text::caption(format!("Camera · {}", self.privacy.camera_apps.join(", "))),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(7),
                );
            }
            if !self.privacy.mic_apps.is_empty() {
                in_use = in_use.push(
                    row![
                        privacy_dot(COLOR_MIC, 8.0),
                        text::caption(format!("Microphone · {}", self.privacy.mic_apps.join(", "))),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(7),
                );
            }
            if !self.privacy.screen_apps.is_empty() {
                in_use = in_use.push(
                    row![
                        privacy_dot(COLOR_SCREEN, 8.0),
                        text::caption(format!("Screen · {}", self.privacy.screen_apps.join(", "))),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(7),
                );
            }
            body = body.push(pad_section(frosted_card(in_use.into())));
        }

        body = body.push(pad_section(
            row![
                tab_btn("System", Tab::System),
                tab_btn("Connect", Tab::Connect),
            ]
            .spacing(6)
            .into(),
        ));

        match self.tab {
            Tab::System => {
                // Card 1: Display & ProMotion
                let mut disp = column![].spacing(6);

                if self.snap.has_display_light {
                    let sub = match self.sensors.ambient_lux {
                        Some(lux) => format!("Ambient sensor · {:.0} lux", lux),
                        None => "Follows ambient light sensor".into(),
                    };
                    disp = disp.push(
                        row![
                            tinted_icon(
                                ICON_SUN,
                                14.0,
                                if self.snap.auto_brightness {
                                    COL_AMBER
                                } else {
                                    COL_MUTED
                                }
                            ),
                            column![text::body("Auto-Brightness"), text::caption(sub)]
                                .width(Length::Fill),
                            toggler(self.snap.auto_brightness)
                                .on_toggle(Message::ToggleAutoBrightness),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }

                if self.snap.has_true_tone {
                    let sub = match self.sensors.ambient_kelvin {
                        Some(k) if self.snap.night_light => {
                            format!("Paused for Night Light (Room {}K)", k)
                        }
                        Some(k) => format!("Hardware CTM · Room {}K", k),
                        None => "Hardware CTM white point".into(),
                    };
                    disp = disp.push(
                        row![
                            tinted_icon(
                                ICON_TRUETONE,
                                14.0,
                                if self.snap.true_tone && !self.snap.night_light {
                                    COL_SKY
                                } else {
                                    COL_MUTED
                                }
                            ),
                            column![text::body("True Tone"), text::caption(sub)]
                                .width(Length::Fill),
                            toggler(self.snap.true_tone).on_toggle(Message::ToggleTrueTone),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }

                // Native hardware DRM CTM Night Light + warmth slider
                disp = disp.push(
                    row![
                        tinted_icon(
                            ICON_NIGHT,
                            14.0,
                            if self.snap.night_light {
                                COL_VIOLET
                            } else {
                                COL_MUTED
                            }
                        ),
                        column![
                            text::body("Night Light"),
                            text::caption(if self.snap.night_light {
                                format!("Hardware CTM · {}K", self.night_light_temp)
                            } else {
                                format!("Off · Preset {}K", self.night_light_temp)
                            })
                        ]
                        .width(Length::Fill),
                        toggler(self.snap.night_light).on_toggle(Message::ToggleNightLight),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(8),
                );

                disp = disp.push(
                    row![
                        text::caption("Warm").class(theme::Text::Color(COL_MUTED)),
                        slider(
                            2500..=5500,
                            self.night_light_temp,
                            Message::NightLightTempChanged
                        )
                        .step(100u32),
                        text::caption(format!("{}K", self.night_light_temp))
                            .class(theme::Text::Color(if self.snap.night_light {
                                COL_AMBER
                            } else {
                                COL_MUTED
                            })),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(8),
                );

                // ProMotion / Refresh Rate switcher (shown on high-refresh panels)
                if self.snap.display.can_switch() {
                    let mode = self.snap.display.current_mode();
                    let max_label: &'static str = match self.snap.display.max_hz {
                        120 => "120 Hz",
                        144 => "144 Hz",
                        165 => "165 Hz",
                        240 => "240 Hz",
                        _ => "High Hz",
                    };
                    let hz_btn = |label: &'static str, target: RefreshMode| {
                        button::custom(
                            text::caption(label)
                                .width(Length::Fill)
                                .align_x(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([4, 6])
                        .class(if mode == target {
                            theme::Button::Suggested
                        } else {
                            theme::Button::Standard
                        })
                        .on_press(Message::SetRefreshMode(target))
                    };

                    disp = disp.push(divider::horizontal::light());
                    let hz_status = match mode {
                        RefreshMode::ProMotion => format!("{} Hz VRR", self.snap.display.max_hz),
                        RefreshMode::HighFixed => format!("{} Hz Fixed", self.snap.display.max_hz),
                        RefreshMode::Battery60 => "60 Hz Saver".into(),
                    };
                    let mut segs = row![].spacing(4);
                    if self.snap.display.vrr_supported {
                        segs = segs.push(hz_btn("ProMotion", RefreshMode::ProMotion));
                    }
                    segs = segs
                        .push(hz_btn(max_label, RefreshMode::HighFixed))
                        .push(hz_btn("60 Hz", RefreshMode::Battery60));

                    disp = disp.push(
                        column![
                            row![
                                tinted_icon(ICON_REFRESH, 13.5, COL_SAPPHIRE),
                                text::body("Refresh Rate"),
                                space::horizontal(),
                                text::caption(hz_status).class(theme::Text::Color(COL_SAPPHIRE)),
                            ]
                            .align_y(Alignment::Center)
                            .spacing(6),
                            segs,
                        ]
                        .spacing(5),
                    );
                }

                body = body.push(pad_section(frosted_card(disp.into())));

                // Card 2: Power & Lid Guard
                let mut pwr = column![].spacing(7);

                if self.snap.has_charge_limit {
                    let limit = self.snap.charge_limit.unwrap_or(100);
                    let is_80 = limit <= 80;
                    pwr = pwr.push(
                        column![
                            row![
                                tinted_icon(ICON_BATTERY, 14.0, COL_EMERALD),
                                text::body("Charge Limit"),
                                space::horizontal(),
                                text::caption(format!("{limit}%"))
                                    .class(theme::Text::Color(COL_EMERALD)),
                            ]
                            .align_y(Alignment::Center)
                            .spacing(6),
                            row![
                                button::custom(
                                    text::caption("80% Preserve")
                                        .width(Length::Fill)
                                        .align_x(Alignment::Center)
                                )
                                .width(Length::Fill)
                                .padding([4, 8])
                                .class(if is_80 {
                                    theme::Button::Suggested
                                } else {
                                    theme::Button::Standard
                                })
                                .on_press(Message::SetChargeLimit(80)),
                                button::custom(
                                    text::caption("100% Full")
                                        .width(Length::Fill)
                                        .align_x(Alignment::Center)
                                )
                                .width(Length::Fill)
                                .padding([4, 8])
                                .class(if !is_80 {
                                    theme::Button::Suggested
                                } else {
                                    theme::Button::Standard
                                })
                                .on_press(Message::SetChargeLimit(100)),
                            ]
                            .spacing(5),
                        ]
                        .spacing(5),
                    );
                    pwr = pwr.push(divider::horizontal::light());
                }

                let lid_btn = |label: &'static str, target: LidMode| {
                    button::custom(
                        text::caption(label)
                            .width(Length::Fill)
                            .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([4, 6])
                    .class(if self.lid_mode == target {
                        theme::Button::Suggested
                    } else {
                        theme::Button::Standard
                    })
                    .on_press(Message::SetLidMode(target))
                };

                let lid_desc = match self.lid_mode {
                    LidMode::Suspend if self.snap.has_lid => "Normal COSMIC sleep & lid rules",
                    LidMode::Suspend => "Normal COSMIC sleep & screen blanking",
                    LidMode::Awake => "Screen & system awake (resets on reboot)",
                    LidMode::Clamshell => "Stays awake lid-closed (screen still locks)",
                };

                let mut mode_buttons = row![
                    lid_btn("Suspend", LidMode::Suspend),
                    lid_btn("Keep Awake", LidMode::Awake),
                ]
                .spacing(4);
                if self.snap.has_lid {
                    mode_buttons = mode_buttons.push(lid_btn("Clamshell", LidMode::Clamshell));
                }

                pwr = pwr.push(
                    column![
                        row![
                            tinted_icon(
                                ICON_LID,
                                14.0,
                                if self.lid_mode == LidMode::Suspend {
                                    COL_SKY
                                } else {
                                    COL_AMBER
                                }
                            ),
                            text::body(if self.snap.has_lid {
                                "Lid & Sleep Guard"
                            } else {
                                "Sleep Guard"
                            }),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(6),
                        text::caption(lid_desc).class(theme::Text::Color(COL_MUTED)),
                        mode_buttons,
                    ]
                    .spacing(4),
                );

                body = body.push(pad_section(frosted_card(pwr.into())));

                // Card 3: Startup Disk (Apple Silicon)
                if self.snap.has_aurora_bless {
                    let bless_btn = compact_action(
                        row![
                            icon::from_name("system-reboot-symbolic")
                                .size(16)
                                .symbolic(true),
                            column![
                                text::body("Boot macOS Next"),
                                text::caption("One-shot startup disk switch (Touch ID)"),
                            ]
                            .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .into(),
                        Message::BootMacOsNext,
                    );
                    body = body.push(pad_section(frosted_card(bless_btn.into())));
                }

                if let Some(ref note) = self.status_note {
                    body = body.push(pad_section(
                        text::caption(note)
                            .class(theme::Text::Color(COL_SAPPHIRE))
                            .into(),
                    ));
                }
            }
            Tab::Connect => {
                // Card 1: Background Continuity Services
                let mut svcs = column![].spacing(6);

                if self.snap.has_tailscale {
                    let sub = if self.snap.tailscale_on && !self.snap.tailscale_ip.is_empty() {
                        format!("Connected · {}", self.snap.tailscale_ip)
                    } else if self.snap.tailscale_needs_login {
                        "Needs sign-in".into()
                    } else {
                        "Disconnected".into()
                    };
                    svcs = svcs.push(
                        row![
                            tinted_icon(
                                ICON_MESH,
                                14.0,
                                if self.snap.tailscale_on {
                                    COL_SAPPHIRE
                                } else {
                                    COL_MUTED
                                }
                            ),
                            column![text::body("Tailscale"), text::caption(sub)]
                                .width(Length::Fill),
                            toggler(self.snap.tailscale_on).on_toggle(Message::ToggleTailscale),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }

                if self.snap.has_airplay {
                    let sub = if self.snap.airplay_on {
                        "Ready for iPhone / iPad mirroring"
                    } else {
                        "Off (0% RAM until enabled)"
                    };
                    svcs = svcs.push(
                        row![
                            tinted_icon(
                                ICON_CAST,
                                14.0,
                                if self.snap.airplay_on {
                                    COL_SKY
                                } else {
                                    COL_MUTED
                                }
                            ),
                            column![text::body("AirPlay Receiver"), text::caption(sub)]
                                .width(Length::Fill),
                            toggler(self.snap.airplay_on).on_toggle(Message::ToggleAirplay),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }

                if self.snap.has_syncthing {
                    let sub = if self.snap.syncthing_on {
                        "Running · E2E folder sync"
                    } else {
                        "Stopped (on-demand)"
                    };
                    let mut r = row![
                        tinted_icon(
                            ICON_REFRESH,
                            14.0,
                            if self.snap.syncthing_on {
                                COL_EMERALD
                            } else {
                                COL_MUTED
                            }
                        ),
                        column![text::body("Syncthing"), text::caption(sub)].width(Length::Fill),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(8);
                    if self.snap.syncthing_on {
                        r = r.push(
                            button::standard("UI")
                                .on_press(Message::OpenUrl("http://127.0.0.1:8384")),
                        );
                    }
                    r = r.push(toggler(self.snap.syncthing_on).on_toggle(Message::ToggleSyncthing));
                    svcs = svcs.push(r);
                }

                if self.snap.has_lan_mouse {
                    let sub = if self.snap.lan_mouse_on {
                        "Sharing cursor & keyboard"
                    } else {
                        "Off (Wayland software KVM)"
                    };
                    svcs = svcs.push(
                        row![
                            tinted_icon(
                                ICON_CURSOR,
                                14.0,
                                if self.snap.lan_mouse_on {
                                    COL_VIOLET
                                } else {
                                    COL_MUTED
                                }
                            ),
                            column![text::body("LAN Mouse"), text::caption(sub)]
                                .width(Length::Fill),
                            button::standard("GUI").on_press(Message::LaunchApp("lan-mouse")),
                            toggler(self.snap.lan_mouse_on).on_toggle(Message::ToggleLanMouse),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }

                if self.snap.has_rustdesk {
                    let sub = if self.snap.rustdesk_on {
                        "Ready for incoming remote access"
                    } else {
                        "Off (0% RAM · outgoing always works)"
                    };
                    svcs = svcs.push(
                        row![
                            tinted_icon(
                                ICON_REMOTE,
                                14.0,
                                if self.snap.rustdesk_on {
                                    COL_ORANGE
                                } else {
                                    COL_MUTED
                                }
                            ),
                            column![text::body("RustDesk"), text::caption(sub)]
                                .width(Length::Fill),
                            button::standard("GUI").on_press(Message::LaunchApp("rustdesk")),
                            toggler(self.snap.rustdesk_on).on_toggle(Message::ToggleRustDesk),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }

                body = body.push(pad_section(frosted_card(svcs.into())));

                // Card 2: Quick Share & Apps
                let mut apps = column![].spacing(2);

                if self.snap.has_localsend {
                    apps = apps.push(compact_action(
                        row![
                            icon::from_name("send-to-symbolic").size(16).symbolic(true),
                            column![
                                text::body("LocalSend"),
                                text::caption("AirDrop-style LAN file & folder sharing"),
                            ]
                            .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .into(),
                        Message::LaunchApp("localsend"),
                    ));
                }

                if self.snap.has_valent {
                    apps = apps.push(compact_action(
                        row![
                            icon::from_name("phone-symbolic").size(16).symbolic(true),
                            column![
                                text::body("Valent (Phone)"),
                                text::caption("Clipboard, notifications & file sync"),
                            ]
                            .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .into(),
                        Message::LaunchApp("valent"),
                    ));
                }

                if self.snap.has_scrcpy {
                    apps = apps.push(compact_action(
                        row![
                            icon::from_name("video-display-symbolic")
                                .size(16)
                                .symbolic(true),
                            column![
                                text::body("Android Mirror"),
                                text::caption("Low-latency scrcpy over USB / Wi-Fi"),
                            ]
                            .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .into(),
                        Message::LaunchApp("scrcpy"),
                    ));
                }

                if self.snap.has_bitwarden {
                    let sub = if self.snap.ssh_agent_active {
                        "Vault & Touch ID SSH Agent active"
                    } else {
                        "Password manager & SSH Agent"
                    };
                    apps = apps.push(compact_action(
                        row![
                            icon::from_name("security-high-symbolic")
                                .size(16)
                                .symbolic(true),
                            column![text::body("Bitwarden"), text::caption(sub)]
                                .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .into(),
                        Message::LaunchApp("bitwarden"),
                    ));
                }

                body = body.push(pad_section(frosted_card(apps.into())));
            }
        }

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
    fn parses_ansi_colored_cosmic_randr_list() {
        let sample = "\x1b[1meDP-1\x1b[0m \x1b[1;32m(enabled)\x1b[0m\x1b[1;33m\n  Scale: \x1b[0m200%\x1b[1;33m\n  Adaptive Sync Support: \x1b[0m\x1b[32mtrue\x1b[0m\x1b[1;33m\n  Adaptive Sync: \x1b[0m\x1b[32mautomatic\x1b[0m\x1b[1;33m\n\n  Modes:\x1b[0m\n    \x1b[35m3024x1964\x1b[0m @ \x1b[36m120.000 Hz\x1b[0m\x1b[1;35m (current)\x1b[0m\x1b[1;32m (preferred)\x1b[0m\n    \x1b[35m3024x1964\x1b[0m @ \x1b[36m 60.000 Hz\x1b[0m\x1b[39m\x1b[0m\n";
        let d = parse_display_mode(sample);
        assert_eq!(d.output, "eDP-1");
        assert_eq!(d.width, 3024);
        assert_eq!(d.height, 1964);
        assert!((d.scale - 2.0).abs() < 0.01);
        assert_eq!(d.current_hz, 120);
        assert_eq!(d.max_hz, 120);
        assert!(d.has_60hz);
        assert!(d.vrr_supported);
        assert!(d.vrr_active);
        assert!(d.can_switch());
        assert_eq!(d.current_mode(), RefreshMode::ProMotion);
    }
}
