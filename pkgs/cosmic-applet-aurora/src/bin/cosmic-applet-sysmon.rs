use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use cosmic::{
    Element,
    app::{Core, Task},
    applet,
    cosmic_config::{self, Config, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry},
    iced::{Alignment, Background, Color, Event, Font, Length, Size, Subscription, window},
    surface, theme,
    widget::{self, button, column, divider, row, space, text, toggler},
};
use cosmic_applet_aurora::{
    charts::{
        AreaChart, ICON_CPU, ICON_DISK, ICON_FAN, ICON_POWER, ICON_RAM, ICON_TEMP, area_chart,
        fill_bar, tinted_icon,
    },
    sensors::{
        HardwareSensors, SensorPaths, format_bytes_rate, format_bytes_short, format_bytes_total,
    },
};
use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System,
};

const APP_ID: &str = "io.github.aurora.SysMonApplet";
const CONFIG_VERSION: u64 = 1;
const HISTORY_LEN: usize = 36;
const BAR_GRAPH_LEN: usize = 20;

// Refined macOS Sequoia / Vorssaint accent palette
const COL_SAPPHIRE: Color = Color::from_rgb(0.541, 0.706, 0.973); // #8AB4F8
const COL_SKY: Color = Color::from_rgb(0.490, 0.827, 0.988); // #7DD3FC
const COL_EMERALD: Color = Color::from_rgb(0.431, 0.906, 0.718); // #6EE7B7
const COL_VIOLET: Color = Color::from_rgb(0.769, 0.710, 0.992); // #C4B5FD
const COL_AMBER: Color = Color::from_rgb(0.988, 0.827, 0.302); // #FCD34D
const COL_ORANGE: Color = Color::from_rgb(0.984, 0.573, 0.235); // #FB923C
const COL_CORAL: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
const COL_MUTED: Color = Color::from_rgb(0.631, 0.631, 0.667); // #A1A1AA

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<SysMonApplet>(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    PowerNet,
    BarSetup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarStyle {
    Graphs,
    Icons,
    Text,
}

impl BarStyle {
    fn from_str(s: &str) -> Self {
        match s.trim() {
            "icons" => Self::Icons,
            "text" => Self::Text,
            _ => Self::Graphs,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Graphs => "graphs",
            Self::Icons => "icons",
            Self::Text => "text",
        }
    }
}

#[derive(Debug, Clone)]
struct TopProcess {
    name: String,
    cpu_pct: f32,
    mem_mib: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, CosmicConfigEntry)]
#[version = 1]
struct SysMonConfig {
    bar_style: String,
    show_cpu: bool,
    show_cpu_freq: bool,
    show_cpu_temp: bool,
    show_gpu_temp: bool,
    show_power: bool,
    show_ram: bool,
    ram_in_gib: bool,
    show_fan: bool,
    show_net: bool,
    show_disk: bool,
    use_mono_font: bool,
}

impl Default for SysMonConfig {
    fn default() -> Self {
        Self {
            bar_style: "graphs".into(),
            show_cpu: true,
            show_cpu_freq: false,
            show_cpu_temp: true,
            show_gpu_temp: false,
            show_power: true,
            show_ram: true,
            ram_in_gib: true,
            show_fan: false,
            show_net: true,
            show_disk: false,
            use_mono_font: false,
        }
    }
}

struct SysMonApplet {
    core: Core,
    popup: Option<window::Id>,
    size: Size,
    tab: Tab,
    config: SysMonConfig,
    config_handler: Option<Config>,

    system: System,
    networks: Networks,
    disks: Disks,
    sensor_paths: SensorPaths,
    sensors: HardwareSensors,
    last_tick: Instant,
    num_cpus: f32,

    cpu_pct: f32,
    cpu_freq_ghz: f32,
    ram_used_gib: f64,
    ram_total_gib: f64,
    ram_pct: f32,
    swap_used_gib: f64,
    swap_total_gib: f64,
    net_rx_bps: f64,
    net_tx_bps: f64,
    session_rx_bytes: u64,
    session_tx_bytes: u64,
    disk_read_bps: f64,
    disk_write_bps: f64,
    root_used_gb: f64,
    root_total_gb: f64,
    root_pct: u32,
    uptime_secs: u64,
    load_avg: (f64, f64, f64),
    top_procs: Vec<TopProcess>,

    cpu_history: VecDeque<f32>,
    ram_history: VecDeque<f32>,
    power_history: VecDeque<f32>,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Size(Size),
    TogglePopup,
    PopupClosed(window::Id),
    SelectTab(Tab),
    SetBarStyle(BarStyle),
    SetShowCpu(bool),
    SetShowCpuFreq(bool),
    SetShowCpuTemp(bool),
    SetShowGpuTemp(bool),
    SetShowPower(bool),
    SetShowRam(bool),
    SetRamInGib(bool),
    SetShowFan(bool),
    SetShowNet(bool),
    SetShowDisk(bool),
    SetUseMonoFont(bool),
    OpenMonitor,
}

fn is_physical_iface(name: &str) -> bool {
    if name == "lo"
        || name.starts_with("docker")
        || name.starts_with("br-")
        || name.starts_with("veth")
        || name.starts_with("virbr")
        || name.starts_with("tailscale")
        || name.starts_with("wg")
        || name.starts_with("tun")
    {
        return false;
    }
    Path::new(&format!("/sys/class/net/{name}/device")).exists()
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

fn push_history(buf: &mut VecDeque<f32>, val: f32) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(val);
}

fn temp_color(c: f32) -> Color {
    if c >= 88.0 {
        COL_CORAL
    } else if c >= 74.0 {
        COL_ORANGE
    } else if c >= 56.0 {
        COL_AMBER
    } else {
        COL_SKY
    }
}

fn load_color(pct: f32, base: Color) -> Color {
    if pct >= 90.0 {
        COL_CORAL
    } else if pct >= 75.0 {
        COL_ORANGE
    } else {
        base
    }
}

fn power_color(w: f32) -> Color {
    if w >= 32.0 {
        COL_CORAL
    } else if w >= 20.0 {
        COL_ORANGE
    } else if w >= 11.0 {
        COL_AMBER
    } else {
        COL_EMERALD
    }
}

fn clean_proc_name(raw: &str) -> String {
    let s = raw.trim().trim_start_matches('.');
    let s = s.strip_suffix("-wrapped").unwrap_or(s);
    if s.eq_ignore_ascii_case("firefox")
        || s.starts_with("firefox-")
        || s == "Isolated Web Co"
        || s == "WebExtensions"
    {
        "Firefox".into()
    } else if s.starts_with("antigravity") {
        "Antigravity".into()
    } else if s.starts_with("chrome") || s.starts_with("chromium") {
        "Chrome".into()
    } else if s.starts_with("zed") {
        "Zed".into()
    } else if s.starts_with("bitwarden") {
        "Bitwarden".into()
    } else if s.starts_with("localsend") {
        "LocalSend".into()
    } else if s.starts_with("cosmic-comp") {
        "COSMIC Comp".into()
    } else if s.starts_with("cosmic-files") {
        "COSMIC Files".into()
    } else if s.starts_with("cosmic-term") {
        "COSMIC Term".into()
    } else if s.starts_with("cosmic-panel") {
        "COSMIC Panel".into()
    } else if s.starts_with("steam") {
        "Steam".into()
    } else if s.len() > 16 {
        format!("{}…", &s[..15])
    } else {
        s.to_string()
    }
}

fn bar_divider<'a>(height: f32) -> Element<'a, Message> {
    widget::container(space::horizontal().width(1.0).height(height))
        .class(theme::Container::Custom(Box::new(|t| {
            let mut c = Color::from(t.cosmic().background(t.transparent).on);
            c.a = 0.14;
            widget::container::Style {
                background: Some(Background::Color(c)),
                ..Default::default()
            }
        })))
        .into()
}

impl SysMonApplet {
    fn refresh(&mut self) {
        let popup_open = self.popup.is_some();
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64().max(0.2);
        self.last_tick = now;

        let mut cpu_kind = CpuRefreshKind::nothing().with_usage();
        if popup_open || self.config.show_cpu_freq {
            cpu_kind = cpu_kind.with_frequency();
        }
        self.system.refresh_cpu_specifics(cpu_kind);

        let mut mem_kind = MemoryRefreshKind::nothing().with_ram();
        if popup_open {
            mem_kind = mem_kind.with_swap();
        }
        self.system.refresh_memory_specifics(mem_kind);

        self.cpu_pct = self.system.global_cpu_usage();
        let cpus = self.system.cpus();
        if !cpus.is_empty() {
            self.num_cpus = cpus.len() as f32;
            if popup_open || self.config.show_cpu_freq {
                let sum_mhz: u64 = cpus.iter().map(|c| c.frequency()).sum();
                self.cpu_freq_ghz = (sum_mhz as f32 / cpus.len() as f32) / 1000.0;
            }
        }

        const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
        let total_mem = self.system.total_memory();
        let used_mem = self.system.used_memory();
        self.ram_total_gib = total_mem as f64 / GIB;
        self.ram_used_gib = used_mem as f64 / GIB;
        self.ram_pct = if total_mem > 0 {
            (used_mem as f64 / total_mem as f64 * 100.0) as f32
        } else {
            0.0
        };
        if popup_open {
            self.swap_total_gib = self.system.total_swap() as f64 / GIB;
            self.swap_used_gib = self.system.used_swap() as f64 / GIB;
            if let Ok(load) = System::load_average() {
                self.load_avg = (load.one, load.five, load.fifteen);
            }
            self.uptime_secs = System::uptime().unwrap_or(0);
        }

        // Networks (only poll when shown on the bar or while popover is open)
        if popup_open || self.config.show_net {
            self.networks.refresh(true);
            let (mut rx, mut tx) = (0u64, 0u64);
            for (name, data) in &self.networks {
                if let Some(name) = name.to_str()
                    && is_physical_iface(name)
                {
                    rx = rx.saturating_add(data.received());
                    tx = tx.saturating_add(data.transmitted());
                }
            }
            self.net_rx_bps = rx as f64 / dt;
            self.net_tx_bps = tx as f64 / dt;
            self.session_rx_bytes = self.session_rx_bytes.saturating_add(rx);
            self.session_tx_bytes = self.session_tx_bytes.saturating_add(tx);
        }

        // Disks (skip /proc/mounts + statvfs + /proc/diskstats completely when closed & hidden)
        if popup_open || self.config.show_disk {
            self.disks.refresh(true);
            let mut seen = HashSet::new();
            let (mut rd, mut wr) = (0u64, 0u64);
            for disk in &self.disks {
                if disk.mount_point() == Path::new("/") {
                    let total = disk.total_space();
                    let avail = disk.available_space();
                    let used = total.saturating_sub(avail);
                    self.root_total_gb = total as f64 / 1_000_000_000.0;
                    self.root_used_gb = used as f64 / 1_000_000_000.0;
                    self.root_pct = if total > 0 {
                        ((used as f64 / total as f64) * 100.0).round() as u32
                    } else {
                        0
                    };
                }
                if seen.insert(disk.name().to_os_string()) {
                    let u = disk.usage();
                    rd = rd.saturating_add(u.read_bytes);
                    wr = wr.saturating_add(u.written_bytes);
                }
            }
            self.disk_read_bps = rd as f64 / dt;
            self.disk_write_bps = wr as f64 / dt;
        }

        // Hardware SMC sensors: minimal 2-file bar summary when closed, full snapshot when open
        self.sensors = if popup_open {
            self.sensor_paths.read()
        } else {
            self.sensor_paths.read_bar_summary(
                self.config.show_cpu_temp,
                self.config.show_gpu_temp,
                self.config.show_power,
                self.config.show_fan,
            )
        };

        push_history(&mut self.cpu_history, self.cpu_pct);
        push_history(&mut self.ram_history, self.ram_pct);
        if let Some(w) = self.sensors.system_power_w {
            push_history(&mut self.power_history, w);
        }

        // Only scan process table while popover is open (0.0% overhead at idle!)
        if popup_open {
            self.refresh_top_processes();
        }
    }

    fn refresh_top_processes(&mut self) {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let cores = self.num_cpus.max(1.0);
        let mut grouped: HashMap<String, (f32, u64)> = HashMap::new();
        for proc_ in self.system.processes().values() {
            // Skip Linux kernel/user threads (TIDs share parent RSS and would multiply RAM totals!)
            if proc_.thread_kind().is_some() {
                continue;
            }
            let name = clean_proc_name(&proc_.name().to_string_lossy());
            if name.is_empty() {
                continue;
            }
            let entry = grouped.entry(name).or_insert((0.0, 0));
            entry.0 += proc_.cpu_usage() / cores;
            entry.1 = entry.1.saturating_add(proc_.memory());
        }
        let mut list: Vec<TopProcess> = grouped
            .into_iter()
            .map(|(name, (cpu_pct, mem_bytes))| TopProcess {
                name,
                cpu_pct,
                mem_mib: mem_bytes as f64 / (1024.0 * 1024.0),
            })
            .collect();
        list.sort_by(|a, b| {
            let sa = a.cpu_pct * 8.0 + (a.mem_mib as f32 / 1024.0);
            let sb = b.cpu_pct * 8.0 + (b.mem_mib as f32 / 1024.0);
            sb.total_cmp(&sa)
        });
        list.truncate(3);
        self.top_procs = list;
    }

    /// Native COSMIC panel typography: delegates to `core.applet.text(...)` so font size
    /// automatically tracks PanelSize (XS/S/M/L/XL) and Interface Density (Compact/Standard/Spacious),
    /// matching COSMIC's built-in Clock and Workspaces applets cleanly.
    fn bar_label(&self, s: String, color: Option<Color>) -> Element<'_, Message> {
        let mut txt = self.core.applet.text(s);
        if self.config.use_mono_font {
            txt = txt.font(Font::MONOSPACE);
        }
        if let Some(c) = color {
            txt = txt.class(theme::Text::Color(c));
        }
        txt.into()
    }
}

impl cosmic::Application for SysMonApplet {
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
        let config_handler = Config::new(APP_ID, CONFIG_VERSION).ok();
        let config = config_handler
            .as_ref()
            .and_then(|h| SysMonConfig::get_entry(h).ok())
            .unwrap_or_default();

        let system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_usage().with_frequency())
                .with_memory(MemoryRefreshKind::nothing().with_ram().with_swap()),
        )
        .expect("init sysinfo System");
        let networks = Networks::new_with_refreshed_list().expect("init sysinfo Networks");
        let disks = Disks::new_with_refreshed_list().expect("init sysinfo Disks");
        let sensor_paths = SensorPaths::discover();
        let sensors = sensor_paths.read_bar_summary(
            config.show_cpu_temp,
            config.show_gpu_temp,
            config.show_power,
            config.show_fan,
        );

        let mut applet = Self {
            core,
            popup: None,
            size: Size::new(260.0, 24.0),
            tab: Tab::Overview,
            config,
            config_handler,
            system,
            networks,
            disks,
            sensor_paths,
            sensors,
            last_tick: Instant::now(),
            num_cpus: 1.0,
            cpu_pct: 0.0,
            cpu_freq_ghz: 0.0,
            ram_used_gib: 0.0,
            ram_total_gib: 0.0,
            ram_pct: 0.0,
            swap_used_gib: 0.0,
            swap_total_gib: 0.0,
            net_rx_bps: 0.0,
            net_tx_bps: 0.0,
            session_rx_bytes: 0,
            session_tx_bytes: 0,
            disk_read_bps: 0.0,
            disk_write_bps: 0.0,
            root_used_gb: 0.0,
            root_total_gb: 0.0,
            root_pct: 0,
            uptime_secs: 0,
            load_avg: (0.0, 0.0, 0.0),
            top_procs: Vec::new(),
            cpu_history: VecDeque::with_capacity(HISTORY_LEN),
            ram_history: VecDeque::with_capacity(HISTORY_LEN),
            power_history: VecDeque::with_capacity(HISTORY_LEN),
        };
        applet.refresh();

        (applet, Task::none())
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let interval = if self.popup.is_some() {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(3)
        };
        Subscription::batch([
            cosmic::iced::time::every(interval).map(|_| Message::Tick),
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
        ])
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(applet::style())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Self::Message> {
        Some(Message::PopupClosed(id))
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Tick => self.refresh(),
            Message::Size(size) => self.size = size,
            Message::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    return cosmic::task::message(cosmic::Action::Surface(
                        surface::action::destroy_popup(id),
                    ));
                }
                let new_id = window::Id::unique();
                self.popup = Some(new_id);
                self.refresh();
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
            Message::SelectTab(tab) => self.tab = tab,
            Message::SetBarStyle(style) => {
                let s = style.as_str().to_string();
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_bar_style(h, s);
                } else {
                    self.config.bar_style = s;
                }
            }
            Message::SetShowCpu(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_cpu(h, v);
                } else {
                    self.config.show_cpu = v;
                }
            }
            Message::SetShowCpuFreq(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_cpu_freq(h, v);
                } else {
                    self.config.show_cpu_freq = v;
                }
            }
            Message::SetShowCpuTemp(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_cpu_temp(h, v);
                } else {
                    self.config.show_cpu_temp = v;
                }
            }
            Message::SetShowGpuTemp(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_gpu_temp(h, v);
                } else {
                    self.config.show_gpu_temp = v;
                }
            }
            Message::SetShowPower(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_power(h, v);
                } else {
                    self.config.show_power = v;
                }
            }
            Message::SetShowRam(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_ram(h, v);
                } else {
                    self.config.show_ram = v;
                }
            }
            Message::SetRamInGib(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_ram_in_gib(h, v);
                } else {
                    self.config.ram_in_gib = v;
                }
            }
            Message::SetShowFan(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_fan(h, v);
                } else {
                    self.config.show_fan = v;
                }
            }
            Message::SetShowNet(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_net(h, v);
                } else {
                    self.config.show_net = v;
                }
            }
            Message::SetShowDisk(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_show_disk(h, v);
                } else {
                    self.config.show_disk = v;
                }
            }
            Message::SetUseMonoFont(v) => {
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_use_mono_font(h, v);
                } else {
                    self.config.use_mono_font = v;
                }
            }
            Message::OpenMonitor => {
                let _ = Command::new("cosmic-monitor")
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
        let style = BarStyle::from_str(&self.config.bar_style);
        let (_, icon_h) = self.core.applet.suggested_size(true);
        let (pad_major, pad_minor) = self.core.applet.suggested_padding(true);
        let horizontal = self.core.applet.is_horizontal();
        let sys_theme = self.core.system_theme();
        let cosmic = sys_theme.cosmic();
        let theme_spacing = cosmic.spacing;

        // Native COSMIC palette: refined monochrome at idle, active theme accent on live graphs,
        // and semantic amber/orange/coral highlights ONLY when a metric actually elevates.
        let accent = Color::from(cosmic.accent_color());
        let fg_on = Color::from(cosmic.background(sys_theme.transparent).on);
        let fg_muted = Color { a: 0.65, ..fg_on };

        // Scale icons, live graphs, dividers, and spacing proportionally to COSMIC's PanelSize
        // (XS..XL) and Interface Density (Compact / Standard / Spacious).
        let icon_sz = (f32::from(icon_h) * 0.85).max(13.5);
        let spark_w = (f32::from(icon_h) * 2.15).round();
        let spark_h = (f32::from(icon_h) * 0.90).round();
        let ram_bar_w = (f32::from(icon_h) * 1.45).round();
        let ram_bar_h = (f32::from(icon_h) * 0.32).clamp(4.5, 8.0);
        let div_h = (f32::from(icon_h) * 0.72).clamp(10.0, 22.0);
        let inner_gap = theme_spacing.space_xxs.clamp(4, 7);
        let group_gap = theme_spacing.space_xs.clamp(7, 12);
        let target_h = f32::from(icon_h + 2 * pad_minor);

        // Vertical panel layout (Left / Right panel placement in COSMIC Settings)
        if !horizontal {
            let mut stack = column![].align_x(Alignment::Center).spacing(inner_gap);
            if self.config.show_cpu {
                let c = (self.cpu_pct >= 75.0).then(|| load_color(self.cpu_pct, accent));
                stack = stack.push(self.bar_label(format!("{:.0}%", self.cpu_pct), c));
            }
            if self.config.show_cpu_temp
                && let Some(t) = self.sensors.soc_die_temp_c.or(self.sensors.cpu_temp_c)
            {
                stack = stack.push(self.bar_label(
                    format!("{:.0}°", t),
                    (t >= 74.0).then(|| temp_color(t)),
                ));
            }
            if self.config.show_power
                && let Some(w) = self.sensors.system_power_w
            {
                stack = stack.push(self.bar_label(
                    format!("{:.0}W", w),
                    (w >= 20.0).then(|| power_color(w)),
                ));
            }
            if self.config.show_ram {
                let label = if self.config.ram_in_gib {
                    format!("{:.0}G", self.ram_used_gib)
                } else {
                    format!("{:.0}%", self.ram_pct)
                };
                stack = stack.push(self.bar_label(
                    label,
                    (self.ram_pct >= 80.0).then(|| load_color(self.ram_pct, accent)),
                ));
            }
            let btn = button::custom(widget::container(stack).padding([pad_major.min(6), 2]))
                .class(theme::Button::AppletIcon)
                .on_press_down(Message::TogglePopup);
            return widget::autosize::autosize(btn, widget::Id::new("aurora-sysmon-autosize"))
                .into();
        }

        if style == BarStyle::Text {
            let mut segments: Vec<(String, Option<Color>)> = Vec::new();
            if self.config.show_cpu {
                segments.push((
                    format!("CPU {:.0}%", self.cpu_pct),
                    (self.cpu_pct >= 75.0).then(|| load_color(self.cpu_pct, accent)),
                ));
            }
            if self.config.show_cpu_freq && self.cpu_freq_ghz > 0.05 {
                segments.push((format!("{:.1}GHz", self.cpu_freq_ghz), Some(fg_muted)));
            }
            if self.config.show_cpu_temp
                && let Some(t) = self.sensors.soc_die_temp_c.or(self.sensors.cpu_temp_c)
            {
                segments.push((format!("{:.0}°C", t), (t >= 74.0).then(|| temp_color(t))));
            }
            if self.config.show_gpu_temp
                && let Some(t) = self.sensors.gpu_temp_c
            {
                segments.push((
                    format!("GPU {:.0}°C", t),
                    (t >= 74.0).then(|| temp_color(t)),
                ));
            }
            if self.config.show_power
                && let Some(w) = self.sensors.system_power_w
            {
                segments.push((format!("{:.1}W", w), (w >= 20.0).then(|| power_color(w))));
            }
            if self.config.show_ram {
                let label = if self.config.ram_in_gib {
                    format!("RAM {:.1}G", self.ram_used_gib)
                } else {
                    format!("RAM {:.0}%", self.ram_pct)
                };
                segments.push((
                    label,
                    (self.ram_pct >= 80.0).then(|| load_color(self.ram_pct, accent)),
                ));
            }
            if self.config.show_fan
                && let Some(rpm) = self.sensors.fan_rpm
            {
                segments.push((format!("{rpm}rpm"), None));
            }
            if self.config.show_net {
                segments.push((
                    format!(
                        "↓{} ↑{}",
                        format_bytes_short(self.net_rx_bps),
                        format_bytes_short(self.net_tx_bps)
                    ),
                    None,
                ));
            }
            if self.config.show_disk {
                segments.push((
                    format!(
                        "R:{} W:{}",
                        format_bytes_short(self.disk_read_bps),
                        format_bytes_short(self.disk_write_bps)
                    ),
                    None,
                ));
            }
            if segments.is_empty() {
                segments.push(("SysMon".into(), None));
            }

            let mut strip = row![].align_y(Alignment::Center).spacing(inner_gap);
            for (idx, (label, color)) in segments.into_iter().enumerate() {
                if idx > 0 {
                    strip = strip.push(self.bar_label("·".into(), Some(fg_muted)));
                }
                strip = strip.push(self.bar_label(label, color));
            }
            let btn = button::custom(
                widget::container(strip)
                    .center_y(Length::Fixed(target_h))
                    .padding([0, pad_major]),
            )
            .class(theme::Button::AppletIcon)
            .on_press_down(Message::TogglePopup);
            return widget::autosize::autosize(btn, widget::Id::new("aurora-sysmon-autosize"))
                .into();
        }

        // Borderless native COSMIC / macOS Sequoia telemetry strip:
        // flush on the frosted bar (matching Clock & right-wing applets), separated by subtle
        // 1px vertical hairlines with calm monochrome idle glyphs & theme-accent live graphs.
        let mut groups: Vec<Element<'_, Message>> = Vec::new();
        let show_graphs = style == BarStyle::Graphs;

        // 1. CPU (Monochrome/Alert Icon + Theme-Accent Mini Live Sparkline + %)
        if self.config.show_cpu || (self.config.show_cpu_freq && self.cpu_freq_ghz > 0.05) {
            let cpu_alert = self.cpu_pct >= 75.0;
            let graph_col = load_color(self.cpu_pct, accent);
            let icon_col = if cpu_alert { graph_col } else { fg_muted };
            let mut r = row![tinted_icon(ICON_CPU, icon_sz, icon_col)]
                .align_y(Alignment::Center)
                .spacing(inner_gap);

            if show_graphs && self.config.show_cpu {
                let start = self.cpu_history.len().saturating_sub(BAR_GRAPH_LEN);
                let recent: Vec<f32> = self.cpu_history.iter().skip(start).copied().collect();
                r = r.push(area_chart(
                    AreaChart::mini(recent, 100.0, graph_col),
                    Length::Fixed(spark_w),
                    spark_h,
                ));
            }

            if self.config.show_cpu {
                r = r.push(self.bar_label(
                    format!("{:.0}%", self.cpu_pct),
                    cpu_alert.then_some(graph_col),
                ));
            }
            if self.config.show_cpu_freq && self.cpu_freq_ghz > 0.05 {
                r = r.push(self.bar_label(format!("{:.1}GHz", self.cpu_freq_ghz), Some(fg_muted)));
            }
            groups.push(r.into());
        }

        // 2. Thermal + Power (Calm monochrome at idle, semantic warm glow only when elevated)
        let soc_temp = self
            .config
            .show_cpu_temp
            .then(|| self.sensors.soc_die_temp_c.or(self.sensors.cpu_temp_c))
            .flatten();
        let gpu_temp = self
            .config
            .show_gpu_temp
            .then_some(self.sensors.gpu_temp_c)
            .flatten();
        let power_w = self
            .config
            .show_power
            .then_some(self.sensors.system_power_w)
            .flatten();
        let fan_rpm = self
            .config
            .show_fan
            .then_some(self.sensors.fan_rpm)
            .flatten();

        if soc_temp.is_some() || gpu_temp.is_some() || power_w.is_some() || fan_rpm.is_some() {
            let mut r = row![].align_y(Alignment::Center).spacing(inner_gap);
            let mut first = true;

            if let Some(t) = soc_temp {
                let hot = t >= 74.0;
                let tc = temp_color(t);
                r = r.push(tinted_icon(ICON_TEMP, icon_sz, if hot { tc } else { fg_muted }));
                r = r.push(self.bar_label(format!("{:.0}°", t), hot.then_some(tc)));
                first = false;
            }
            if let Some(gt) = gpu_temp {
                if !first {
                    r = r.push(space::horizontal().width(inner_gap));
                }
                let hot = gt >= 74.0;
                let gc = temp_color(gt);
                r = r.push(self.bar_label(format!("G {:.0}°", gt), hot.then_some(gc)));
                first = false;
            }
            if let Some(w) = power_w {
                if !first {
                    r = r.push(space::horizontal().width(inner_gap));
                }
                let high = w >= 20.0;
                let pc = power_color(w);
                r = r.push(tinted_icon(
                    ICON_POWER,
                    icon_sz * 0.92,
                    if high { pc } else { fg_muted },
                ));
                r = r.push(self.bar_label(format!("{:.1}W", w), high.then_some(pc)));
                first = false;
            }
            if let Some(rpm) = fan_rpm {
                if !first {
                    r = r.push(space::horizontal().width(inner_gap));
                }
                r = r.push(tinted_icon(
                    ICON_FAN,
                    icon_sz * 0.92,
                    if rpm > 0 { accent } else { fg_muted },
                ));
                r = r.push(self.bar_label(format!("{rpm}"), None));
            }
            groups.push(r.into());
        }

        // 3. Memory (Monochrome Icon + Theme-Accent Mini Fill Bar + GiB/%)
        if self.config.show_ram {
            let ram_alert = self.ram_pct >= 80.0;
            let bar_col = load_color(self.ram_pct, accent);
            let mut r = row![tinted_icon(
                ICON_RAM,
                icon_sz,
                if ram_alert { bar_col } else { fg_muted }
            )]
            .align_y(Alignment::Center)
            .spacing(inner_gap);
            if show_graphs {
                r = r.push(fill_bar(
                    self.ram_pct / 100.0,
                    bar_col,
                    Length::Fixed(ram_bar_w),
                    ram_bar_h,
                ));
            }
            let label = if self.config.ram_in_gib {
                format!("{:.1}G", self.ram_used_gib)
            } else {
                format!("{:.0}%", self.ram_pct)
            };
            r = r.push(self.bar_label(label, ram_alert.then_some(bar_col)));
            groups.push(r.into());
        }

        // 4. Network (Calm monochrome at idle; arrows softly tint only on real traffic >= 100 KB/s)
        if self.config.show_net {
            let rx_col = if self.net_rx_bps >= 100_000.0 {
                COL_EMERALD
            } else {
                fg_muted
            };
            let tx_col = if self.net_tx_bps >= 100_000.0 {
                accent
            } else {
                fg_muted
            };
            let r = row![
                row![
                    self.bar_label("↓".into(), Some(rx_col)),
                    self.bar_label(format_bytes_short(self.net_rx_bps), None),
                ]
                .align_y(Alignment::Center)
                .spacing(2),
                row![
                    self.bar_label("↑".into(), Some(tx_col)),
                    self.bar_label(format_bytes_short(self.net_tx_bps), None),
                ]
                .align_y(Alignment::Center)
                .spacing(2),
            ]
            .align_y(Alignment::Center)
            .spacing(inner_gap + 2);
            groups.push(r.into());
        }

        // 5. Optional Disk I/O
        if self.config.show_disk {
            let r = row![
                tinted_icon(ICON_DISK, icon_sz * 0.92, fg_muted),
                self.bar_label(
                    format!(
                        "{}/{}",
                        format_bytes_short(self.disk_read_bps),
                        format_bytes_short(self.disk_write_bps)
                    ),
                    None,
                ),
            ]
            .align_y(Alignment::Center)
            .spacing(inner_gap);
            groups.push(r.into());
        }

        if groups.is_empty() {
            groups.push(
                row![
                    tinted_icon(ICON_CPU, icon_sz, fg_muted),
                    self.bar_label("SysMon".into(), None),
                ]
                .align_y(Alignment::Center)
                .spacing(inner_gap)
                .into(),
            );
        }

        let mut strip = row![].align_y(Alignment::Center).spacing(group_gap);
        for (idx, group) in groups.into_iter().enumerate() {
            if idx > 0 {
                strip = strip.push(bar_divider(div_h));
            }
            strip = strip.push(group);
        }

        let btn = button::custom(
            widget::container(strip)
                .center_y(Length::Fixed(target_h))
                .padding([0, pad_major]),
        )
        .class(theme::Button::AppletIcon)
        .on_press_down(Message::TogglePopup);

        widget::autosize::autosize(btn, widget::Id::new("aurora-sysmon-autosize")).into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Self::Message> {
        fn row_box<'a>(
            content: Element<'a, Message>,
        ) -> widget::Container<'a, Message, cosmic::Theme> {
            widget::container(content)
                .padding([2, 12])
                .width(Length::Fill)
        }
        let sep = || widget::container(divider::horizontal::default()).padding([4, 12]);

        let tab_btn = |label: &'static str, target: Tab| {
            button::custom(
                text::caption(label)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .class(if self.tab == target {
                theme::Button::Suggested
            } else {
                theme::Button::Standard
            })
            .on_press(Message::SelectTab(target))
        };

        let mut body = column![
            widget::container(
                row![
                    tab_btn("Overview", Tab::Overview),
                    tab_btn("Power & Net", Tab::PowerNet),
                    tab_btn("Bar Setup", Tab::BarSetup),
                ]
                .spacing(4),
            )
            .padding([2, 12])
            .width(Length::Fill),
            sep(),
        ]
        .spacing(3)
        .padding([8, 0])
        .width(Length::Fixed(318.0));

        let kv = |k: &'static str, v: String| {
            row_box(
                row![text::body(k), space::horizontal(), text::body(v)]
                    .align_y(Alignment::Center)
                    .into(),
            )
        };

        match self.tab {
            Tab::Overview => {
                let cpu_vals: Vec<f32> = self.cpu_history.iter().copied().collect();
                let ram_vals: Vec<f32> = self.ram_history.iter().copied().collect();
                let cpu_col = load_color(self.cpu_pct, COL_SAPPHIRE);
                let ram_col = load_color(self.ram_pct, COL_VIOLET);

                // CPU header + GPU Canvas area chart
                body = body.push(row_box(
                    row![
                        tinted_icon(ICON_CPU, 13.0, cpu_col),
                        text::body("CPU"),
                        space::horizontal(),
                        text::body(format!("{:.1}%", self.cpu_pct))
                            .class(theme::Text::Color(cpu_col)),
                        text::caption(format!("· {:.2} GHz", self.cpu_freq_ghz)),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(5)
                    .into(),
                ));
                body = body.push(row_box(area_chart(
                    AreaChart::card(cpu_vals, 100.0, cpu_col),
                    Length::Fill,
                    44.0,
                )));

                // Compact thermal & load strip
                let mut therm_row = row![
                    text::caption(format!(
                        "Load {:.2} · {:.2} · {:.2}",
                        self.load_avg.0, self.load_avg.1, self.load_avg.2
                    )),
                    space::horizontal(),
                ]
                .align_y(Alignment::Center)
                .spacing(6);
                if let Some(soc) = self.sensors.soc_die_temp_c.or(self.sensors.cpu_temp_c) {
                    therm_row = therm_row.push(
                        text::caption(format!("SoC {:.0}°C", soc))
                            .class(theme::Text::Color(temp_color(soc))),
                    );
                }
                if let Some(g) = self.sensors.gpu_temp_c {
                    therm_row = therm_row.push(
                        text::caption(format!("GPU {:.0}°C", g))
                            .class(theme::Text::Color(temp_color(g))),
                    );
                }
                body = body.push(row_box(therm_row.into()));

                if let Some(rpm) = self.sensors.fan_rpm
                    && rpm > 0
                {
                    body = body.push(row_box(
                        row![
                            tinted_icon(ICON_FAN, 12.0, COL_SKY),
                            text::caption("Fan Active"),
                            space::horizontal(),
                            text::caption(format!("{rpm} RPM")).class(theme::Text::Color(COL_SKY)),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(5)
                        .into(),
                    ));
                }

                body = body.push(sep());

                // Memory header + GPU Canvas area chart
                body = body.push(row_box(
                    row![
                        tinted_icon(ICON_RAM, 13.0, ram_col),
                        text::body("Memory"),
                        space::horizontal(),
                        text::body(format!(
                            "{:.1} / {:.0} GiB",
                            self.ram_used_gib, self.ram_total_gib
                        ))
                        .class(theme::Text::Color(ram_col)),
                        text::caption(format!("({:.0}%)", self.ram_pct)),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(5)
                    .into(),
                ));
                body = body.push(row_box(area_chart(
                    AreaChart::card(ram_vals, 100.0, ram_col),
                    Length::Fill,
                    38.0,
                )));
                body = body.push(row_box(
                    row![
                        text::caption(format!(
                            "Swap {:.2} / {:.1} GiB",
                            self.swap_used_gib, self.swap_total_gib
                        )),
                        space::horizontal(),
                        text::caption(format!("Uptime {}", format_uptime(self.uptime_secs))),
                    ]
                    .align_y(Alignment::Center)
                    .into(),
                ));

                // Top Processes (live while popover is open)
                if !self.top_procs.is_empty() {
                    body = body.push(sep());
                    body = body.push(row_box(
                        text::caption("Top Processes")
                            .class(theme::Text::Color(COL_MUTED))
                            .into(),
                    ));
                    for proc_ in &self.top_procs {
                        let mem_str = if proc_.mem_mib >= 1024.0 {
                            format!("{:.1}G", proc_.mem_mib / 1024.0)
                        } else {
                            format!("{:.0}M", proc_.mem_mib)
                        };
                        body = body.push(row_box(
                            row![
                                text::caption(proc_.name.clone()),
                                space::horizontal(),
                                text::caption(format!("{:.1}%", proc_.cpu_pct))
                                    .class(theme::Text::Color(load_color(proc_.cpu_pct, COL_SAPPHIRE))),
                                text::caption(format!("· {mem_str}"))
                                    .class(theme::Text::Color(COL_MUTED)),
                            ]
                            .align_y(Alignment::Center)
                            .spacing(4)
                            .into(),
                        ));
                    }
                }
            }
            Tab::PowerNet => {
                let pwr_vals: Vec<f32> = self.power_history.iter().copied().collect();
                if let Some(w) = self.sensors.system_power_w {
                    let pc = power_color(w);
                    body = body.push(row_box(
                        row![
                            tinted_icon(ICON_POWER, 13.0, pc),
                            text::body("System Power"),
                            space::horizontal(),
                            text::body(format!("{:.2} W", w)).class(theme::Text::Color(pc)),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(5)
                        .into(),
                    ));
                    if !pwr_vals.is_empty() {
                        let max_w = pwr_vals.iter().copied().fold(20.0_f32, f32::max);
                        body = body.push(row_box(area_chart(
                            AreaChart::card(pwr_vals, max_w, pc),
                            Length::Fill,
                            40.0,
                        )));
                    }
                }
                if let Some(ac) = self.sensors.ac_power_w {
                    body = body.push(kv("AC Input", format!("{:.2} W", ac)));
                }
                if let Some(rpm) = self.sensors.fan_rpm {
                    let fan_txt = if rpm == 0 {
                        "0 RPM (Silent)".into()
                    } else {
                        format!("{rpm} RPM")
                    };
                    body = body.push(kv("Fan", fan_txt));
                }

                if let Some(ref b) = self.sensors.battery {
                    body = body.push(sep());
                    let limit_str = b
                        .charge_limit_pct
                        .map(|l| format!(" · Limit {l}%"))
                        .unwrap_or_default();
                    body = body.push(kv(
                        "Battery",
                        format!("{}% · {}{limit_str}", b.capacity_pct, b.status),
                    ));
                    if let Some(h) = b.health_pct {
                        let wh = match (b.energy_full_wh, b.energy_design_wh) {
                            (Some(f), Some(d)) => format!(" ({f:.1}/{d:.1} Wh)"),
                            _ => String::new(),
                        };
                        body = body.push(kv("Health", format!("{h:.1}%{wh}")));
                    }
                    if let Some(cycles) = b.cycle_count {
                        let mut details = format!("{cycles} cycles");
                        if let Some(t) = b.temp_c {
                            details.push_str(&format!(" · {t:.1}°C"));
                        }
                        if let Some(v) = b.voltage_v {
                            details.push_str(&format!(" · {v:.2}V"));
                        }
                        body = body.push(kv("Battery Info", details));
                    }
                }

                body = body.push(sep());

                body = body.push(row_box(
                    row![
                        text::body("Network"),
                        space::horizontal(),
                        text::body(format!("↓{}", format_bytes_rate(self.net_rx_bps)))
                            .class(theme::Text::Color(COL_EMERALD)),
                        text::body(format!("↑{}", format_bytes_rate(self.net_tx_bps)))
                            .class(theme::Text::Color(COL_SAPPHIRE)),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(6)
                    .into(),
                ));
                body = body.push(kv(
                    "Session Data",
                    format!(
                        "↓{}  ↑{}",
                        format_bytes_total(self.session_rx_bytes),
                        format_bytes_total(self.session_tx_bytes)
                    ),
                ));

                body = body.push(sep());

                body = body.push(row_box(
                    column![
                        row![
                            text::body("Storage (/)"),
                            space::horizontal(),
                            text::caption(format!(
                                "{:.1} / {:.0} GB ({}%)",
                                self.root_used_gb, self.root_total_gb, self.root_pct
                            )),
                        ]
                        .align_y(Alignment::Center),
                        fill_bar(
                            self.root_pct as f32 / 100.0,
                            load_color(self.root_pct as f32, COL_SAPPHIRE),
                            Length::Fill,
                            5.0,
                        ),
                    ]
                    .spacing(4)
                    .into(),
                ));
                let mut disk_sub = format!(
                    "R {} · W {}",
                    format_bytes_rate(self.disk_read_bps),
                    format_bytes_rate(self.disk_write_bps)
                );
                if let Some(nand) = self.sensors.nand_temp_c {
                    disk_sub.push_str(&format!(" · NVMe {:.0}°C", nand));
                }
                body = body.push(row_box(
                    row![text::caption("Disk I/O"), space::horizontal(), text::caption(disk_sub)]
                        .align_y(Alignment::Center)
                        .into(),
                ));
            }
            Tab::BarSetup => {
                let current_style = BarStyle::from_str(&self.config.bar_style);
                let style_btn = |label: &'static str, target: BarStyle| {
                    button::custom(
                        text::caption(label)
                            .width(Length::Fill)
                            .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([4, 6])
                    .class(if current_style == target {
                        theme::Button::Suggested
                    } else {
                        theme::Button::Standard
                    })
                    .on_press(Message::SetBarStyle(target))
                };

                body = body.push(row_box(
                    column![
                        text::caption("Top Bar Style"),
                        row![
                            style_btn("Graphs", BarStyle::Graphs),
                            style_btn("Icons", BarStyle::Icons),
                            style_btn("Text", BarStyle::Text),
                        ]
                        .spacing(4),
                    ]
                    .spacing(4)
                    .into(),
                ));
                body = body.push(sep());

                let toggle_row = |label: &'static str, val: bool, msg: fn(bool) -> Message| {
                    row_box(
                        row![
                            text::body(label),
                            space::horizontal(),
                            toggler(val).on_toggle(msg),
                        ]
                        .align_y(Alignment::Center)
                        .into(),
                    )
                };

                body = body.push(toggle_row("CPU Usage %", self.config.show_cpu, Message::SetShowCpu));
                body = body.push(toggle_row(
                    "CPU Frequency (GHz)",
                    self.config.show_cpu_freq,
                    Message::SetShowCpuFreq,
                ));
                body = body.push(toggle_row(
                    "SoC Temperature",
                    self.config.show_cpu_temp,
                    Message::SetShowCpuTemp,
                ));
                body = body.push(toggle_row(
                    "GPU Temperature",
                    self.config.show_gpu_temp,
                    Message::SetShowGpuTemp,
                ));
                body = body.push(toggle_row(
                    "System Power (W)",
                    self.config.show_power,
                    Message::SetShowPower,
                ));
                body = body.push(toggle_row("Memory", self.config.show_ram, Message::SetShowRam));
                body = body.push(toggle_row(
                    "Memory in GiB (vs %)",
                    self.config.ram_in_gib,
                    Message::SetRamInGib,
                ));
                body = body.push(toggle_row("Fan RPM", self.config.show_fan, Message::SetShowFan));
                body = body.push(toggle_row(
                    "Network Speed ↓↑",
                    self.config.show_net,
                    Message::SetShowNet,
                ));
                body = body.push(toggle_row(
                    "Disk Read / Write",
                    self.config.show_disk,
                    Message::SetShowDisk,
                ));
                body = body.push(toggle_row(
                    "Monospace Numbers",
                    self.config.use_mono_font,
                    Message::SetUseMonoFont,
                ));
            }
        }

        body = body.push(sep());
        body = body.push(
            widget::container(
                button::standard("Open COSMIC Monitor")
                    .on_press(Message::OpenMonitor)
                    .width(Length::Fill),
            )
            .padding([2, 12])
            .width(Length::Fill),
        );

        self.core
            .applet
            .popup_container(widget::container(body))
            .into()
    }
}
