use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    net::IpAddr,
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
    widget::{self, button, column, divider, row, scrollable, space, text, toggler},
};
use cosmic_applet_aurora::{
    charts::{
        AreaChart, COL_AMBER, COL_CORAL, COL_EMERALD, COL_MUTED, COL_ORANGE, COL_SAPPHIRE, COL_SKY,
        COL_VIOLET, ICON_BATTERY, ICON_CPU, ICON_DISK, ICON_FAN, ICON_NET, ICON_POWER, ICON_RAM,
        ICON_SETTINGS, ICON_TEMP, area_chart, dual_area_chart, fill_bar, frosted_card,
        segmented_bar, tinted_icon,
    },
    sensors::{
        CpuClusterTopology, HardwareSensors, MemBreakdown, SensorPaths, WifiLink,
        discover_cpu_clusters, format_bytes_rate, format_bytes_short, format_bytes_total,
        read_mem_breakdown, read_wifi_link,
    },
};
use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System, UpdateKind,
};

const APP_ID: &str = "io.github.aurora.SysMonApplet";
const CONFIG_VERSION: u64 = 2;
const HISTORY_LEN: usize = 36;
const BAR_GRAPH_LEN: usize = 20;
const POPUP_WIDTH: f32 = 376.0;

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<SysMonApplet>(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Cpu,
    Memory,
    Power,
    Network,
    Disk,
    Settings,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarPreset {
    Minimal,
    Balanced,
    Full,
}

#[derive(Debug, Clone)]
struct TopProcess {
    name: String,
    cpu_pct: f32,
    mem_mib: f64,
}

#[derive(Debug, Clone)]
struct CoreSample {
    usage_pct: f32,
    is_perf: bool,
}

#[derive(Debug, Clone)]
struct DiskVolume {
    mount: String,
    fs_type: String,
    used_gb: f64,
    total_gb: f64,
    pct: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, CosmicConfigEntry)]
#[version = 2]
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
    poll_interval_secs: u64,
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
            use_mono_font: true,
            poll_interval_secs: 3,
        }
    }
}

struct SysMonApplet {
    core: Core,
    popup: Option<window::Id>,
    size: Size,
    tab: Tab,
    last_telemetry_tab: Tab,
    config: SysMonConfig,
    config_handler: Option<Config>,

    system: System,
    networks: Networks,
    disks: Disks,
    sensor_paths: SensorPaths,
    sensors: HardwareSensors,
    cluster_topology: CpuClusterTopology,
    last_tick: Instant,
    num_cpus: f32,

    // Core telemetry
    cpu_pct: f32,
    cpu_freq_ghz: f32,
    p_avg_ghz: f32,
    e_avg_ghz: f32,
    per_core: Vec<CoreSample>,
    ram_used_gib: f64,
    ram_total_gib: f64,
    ram_pct: f32,
    mem_breakdown: MemBreakdown,
    uptime_secs: u64,
    load_avg: (f64, f64, f64),
    top_cpu_procs: Vec<TopProcess>,
    top_mem_procs: Vec<TopProcess>,

    // Network telemetry
    net_rx_bps: f64,
    net_tx_bps: f64,
    peak_rx_bps: f64,
    peak_tx_bps: f64,
    session_rx_bytes: u64,
    session_tx_bytes: u64,
    primary_iface: Option<String>,
    local_ipv4: Option<String>,
    tailscale_ip: Option<String>,
    wifi_link: Option<WifiLink>,

    // Disk telemetry
    disk_read_bps: f64,
    disk_write_bps: f64,
    volumes: Vec<DiskVolume>,

    // Live history ring buffers
    cpu_history: VecDeque<f32>,
    ram_history: VecDeque<f32>,
    power_history: VecDeque<f32>,
    net_rx_history: VecDeque<f32>,
    net_tx_history: VecDeque<f32>,
    disk_read_history: VecDeque<f32>,
    disk_write_history: VecDeque<f32>,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Size(Size),
    TogglePopup,
    PopupClosed(window::Id),
    SelectTab(Tab),
    ToggleSettings,
    ApplyPreset(BarPreset),
    ResetDefaults,
    ResetNetSession,
    SetBarStyle(BarStyle),
    SetPollInterval(u64),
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

fn signal_label(dbm: i32) -> (&'static str, Color) {
    if dbm >= -55 {
        ("Excellent", COL_EMERALD)
    } else if dbm >= -67 {
        ("Good", COL_SKY)
    } else if dbm >= -75 {
        ("Fair", COL_AMBER)
    } else {
        ("Weak", COL_CORAL)
    }
}

fn resolve_proc_name(comm: &str, cmd: &[OsString]) -> String {
    // When Linux truncates /proc/<pid>/comm at 15 chars (or wraps binaries as .foo-wrapped),
    // inspect argv[0] basename cleanly so applets & apps show their real names.
    let candidate = cmd
        .first()
        .and_then(|arg| Path::new(arg).file_name())
        .map(|f| f.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty() && s != "sh" && s != "bash" && s != "env")
        .unwrap_or_else(|| comm.to_string());

    clean_proc_name(&candidate)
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
    } else if s.starts_with("rustdesk") {
        "RustDesk".into()
    } else if s == "cosmic-applet-sysmon" {
        "SysMon Applet".into()
    } else if s == "cosmic-applet-aurora" {
        "Control Center".into()
    } else if s == "cosmic-applet-clipboard" {
        "Clipboard".into()
    } else if s == "cosmic-applet-battery" {
        "Battery Applet".into()
    } else if s.starts_with("cosmic-applets") {
        "COSMIC Applets".into()
    } else if s.starts_with("cosmic-comp") {
        "COSMIC Comp".into()
    } else if s.starts_with("cosmic-files") {
        "COSMIC Files".into()
    } else if s.starts_with("cosmic-term") {
        "COSMIC Term".into()
    } else if s.starts_with("cosmic-panel") {
        "COSMIC Panel".into()
    } else if s.starts_with("cosmic-monitor") {
        "COSMIC Monitor".into()
    } else if s.starts_with("cosmic-bg") {
        "COSMIC Wallpaper".into()
    } else if s.starts_with("steam") {
        "Steam".into()
    } else if s.starts_with("pipewire") {
        "PipeWire".into()
    } else if s.starts_with("wireplumber") {
        "WirePlumber".into()
    } else if s.chars().count() > 22 {
        let mut out: String = s.chars().take(21).collect();
        out.push('…');
        out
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

fn is_real_mount(mount: &str, fs_type: &str) -> bool {
    if matches!(
        fs_type,
        "tmpfs"
            | "devtmpfs"
            | "squashfs"
            | "overlay"
            | "efivarfs"
            | "proc"
            | "sysfs"
            | "cgroup2"
            | "ramfs"
            | "fuse.portal"
    ) {
        return false;
    }
    if mount.starts_with("/proc")
        || mount.starts_with("/sys")
        || mount.starts_with("/dev")
        || mount.starts_with("/nix/store")
        || mount.starts_with("/run/credentials")
    {
        return false;
    }
    true
}

impl SysMonApplet {
    fn save_all_config(&mut self) {
        if let Some(h) = &self.config_handler {
            let cfg = self.config.clone();
            let _ = self.config.set_bar_style(h, cfg.bar_style);
            let _ = self.config.set_show_cpu(h, cfg.show_cpu);
            let _ = self.config.set_show_cpu_freq(h, cfg.show_cpu_freq);
            let _ = self.config.set_show_cpu_temp(h, cfg.show_cpu_temp);
            let _ = self.config.set_show_gpu_temp(h, cfg.show_gpu_temp);
            let _ = self.config.set_show_power(h, cfg.show_power);
            let _ = self.config.set_show_ram(h, cfg.show_ram);
            let _ = self.config.set_ram_in_gib(h, cfg.ram_in_gib);
            let _ = self.config.set_show_fan(h, cfg.show_fan);
            let _ = self.config.set_show_net(h, cfg.show_net);
            let _ = self.config.set_show_disk(h, cfg.show_disk);
            let _ = self.config.set_use_mono_font(h, cfg.use_mono_font);
            let _ = self.config.set_poll_interval_secs(h, cfg.poll_interval_secs);
        }
    }

    fn current_preset(&self) -> Option<BarPreset> {
        let c = &self.config;
        if c.show_cpu
            && !c.show_cpu_freq
            && c.show_cpu_temp
            && !c.show_gpu_temp
            && c.show_power
            && !c.show_ram
            && !c.show_fan
            && !c.show_net
            && !c.show_disk
        {
            Some(BarPreset::Minimal)
        } else if c.show_cpu
            && !c.show_cpu_freq
            && c.show_cpu_temp
            && !c.show_gpu_temp
            && c.show_power
            && c.show_ram
            && !c.show_fan
            && c.show_net
            && !c.show_disk
        {
            Some(BarPreset::Balanced)
        } else if c.show_cpu
            && c.show_cpu_temp
            && c.show_gpu_temp
            && c.show_power
            && c.show_ram
            && c.show_fan
            && c.show_net
            && c.show_disk
        {
            Some(BarPreset::Full)
        } else {
            None
        }
    }

    fn refresh(&mut self) {
        let popup_open = self.popup.is_some();
        let active_tab = self.tab;
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64().max(0.2);
        self.last_tick = now;

        let need_cpu_freq = (popup_open && active_tab == Tab::Cpu) || self.config.show_cpu_freq;
        let mut cpu_kind = CpuRefreshKind::nothing().with_usage();
        if need_cpu_freq {
            cpu_kind = cpu_kind.with_frequency();
        }
        self.system.refresh_cpu_specifics(cpu_kind);

        let mut mem_kind = MemoryRefreshKind::nothing().with_ram();
        if popup_open && active_tab == Tab::Memory {
            mem_kind = mem_kind.with_swap();
        }
        self.system.refresh_memory_specifics(mem_kind);

        self.cpu_pct = self.system.global_cpu_usage();
        let cpus = self.system.cpus();
        if !cpus.is_empty() {
            self.num_cpus = cpus.len() as f32;
            if need_cpu_freq {
                let sum_mhz: u64 = cpus.iter().map(|c| c.frequency()).sum();
                self.cpu_freq_ghz = (sum_mhz as f32 / cpus.len() as f32) / 1000.0;
            }
            if popup_open && active_tab == Tab::Cpu {
                let mut p_sum = 0.0_f32;
                let mut p_cnt = 0usize;
                let mut e_sum = 0.0_f32;
                let mut e_cnt = 0usize;
                self.per_core = cpus
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let is_perf = self
                            .cluster_topology
                            .is_perf_core
                            .get(i)
                            .copied()
                            .unwrap_or(false);
                        let ghz = c.frequency() as f32 / 1000.0;
                        if is_perf {
                            p_sum += ghz;
                            p_cnt += 1;
                        } else {
                            e_sum += ghz;
                            e_cnt += 1;
                        }
                        CoreSample {
                            usage_pct: c.usage(),
                            is_perf,
                        }
                    })
                    .collect();
                self.p_avg_ghz = if p_cnt > 0 { p_sum / p_cnt as f32 } else { 0.0 };
                self.e_avg_ghz = if e_cnt > 0 { e_sum / e_cnt as f32 } else { 0.0 };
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

        if popup_open && active_tab == Tab::Cpu {
            if let Ok(load) = System::load_average() {
                self.load_avg = (load.one, load.five, load.fifteen);
            }
            self.uptime_secs = System::uptime().unwrap_or(0);
        }

        if popup_open && active_tab == Tab::Memory {
            if let Some(mb) = read_mem_breakdown() {
                self.mem_breakdown = mb;
            }
        }

        // Networks: poll when enabled on bar OR while popover is open (for smooth live charts)
        if popup_open || self.config.show_net {
            self.networks.refresh(true);
            let (mut rx, mut tx) = (0u64, 0u64);
            let mut primary_iface: Option<String> = None;
            let mut local_ipv4: Option<String> = None;
            let mut tailscale_ip: Option<String> = None;

            for (name_os, data) in &self.networks {
                let Some(name) = name_os.to_str() else {
                    continue;
                };
                if name.starts_with("tailscale") {
                    if let Some(ip) = data
                        .ip_networks()
                        .iter()
                        .find_map(|n| match n.addr {
                            IpAddr::V4(v4) => Some(v4.to_string()),
                            _ => None,
                        })
                    {
                        tailscale_ip = Some(ip);
                    }
                    continue;
                }
                if is_physical_iface(name) {
                    rx = rx.saturating_add(data.received());
                    tx = tx.saturating_add(data.transmitted());
                    if popup_open && active_tab == Tab::Network {
                        let ipv4 = data.ip_networks().iter().find_map(|n| match n.addr {
                            IpAddr::V4(v4) if !v4.is_link_local() => Some(v4.to_string()),
                            _ => None,
                        });
                        if ipv4.is_some() || primary_iface.is_none() {
                            primary_iface = Some(name.to_string());
                            if ipv4.is_some() {
                                local_ipv4 = ipv4;
                            }
                        }
                    }
                }
            }

            self.net_rx_bps = rx as f64 / dt;
            self.net_tx_bps = tx as f64 / dt;
            self.peak_rx_bps = self.peak_rx_bps.max(self.net_rx_bps);
            self.peak_tx_bps = self.peak_tx_bps.max(self.net_tx_bps);
            self.session_rx_bytes = self.session_rx_bytes.saturating_add(rx);
            self.session_tx_bytes = self.session_tx_bytes.saturating_add(tx);
            push_history(&mut self.net_rx_history, (self.net_rx_bps / 1024.0) as f32);
            push_history(&mut self.net_tx_history, (self.net_tx_bps / 1024.0) as f32);

            if popup_open && active_tab == Tab::Network {
                self.primary_iface = primary_iface;
                self.local_ipv4 = local_ipv4;
                self.tailscale_ip = tailscale_ip;
                self.wifi_link = read_wifi_link();
            }
        }

        // Disks: completely skipped when popover is closed & Disk hidden on bar
        if (popup_open && active_tab == Tab::Disk) || self.config.show_disk {
            self.disks.refresh(true);
            let mut seen_io = HashSet::new();
            let mut seen_devs = HashSet::new();
            let (mut rd, mut wr) = (0u64, 0u64);
            let mut vols = Vec::new();

            // Sort `/` first so Btrfs subvolumes (like `/home`) deduplicate cleanly onto `/`
            let mut disk_refs: Vec<_> = self.disks.iter().collect();
            disk_refs.sort_by_key(|d| {
                let m = d.mount_point().to_string_lossy();
                if m == "/" {
                    (0u8, m.len())
                } else if m == "/boot" {
                    (1, m.len())
                } else if m == "/boot/efi" {
                    (2, m.len())
                } else {
                    (3, m.len())
                }
            });

            for disk in disk_refs {
                let dev_key = disk.name().to_os_string();
                if seen_io.insert(dev_key.clone()) {
                    let u = disk.usage();
                    rd = rd.saturating_add(u.read_bytes);
                    wr = wr.saturating_add(u.written_bytes);
                }

                if popup_open && active_tab == Tab::Disk {
                    let mount = disk.mount_point().to_string_lossy().into_owned();
                    let fs_type = disk.file_system().to_string_lossy().into_owned();
                    let total = disk.total_space();
                    if total == 0 || !is_real_mount(&mount, &fs_type) {
                        continue;
                    }
                    if !seen_devs.insert(dev_key) {
                        continue;
                    }
                    let avail = disk.available_space();
                    let used = total.saturating_sub(avail);
                    let pct = ((used as f64 / total as f64) * 100.0).round() as u32;
                    vols.push(DiskVolume {
                        mount,
                        fs_type,
                        used_gb: used as f64 / 1_000_000_000.0,
                        total_gb: total as f64 / 1_000_000_000.0,
                        pct,
                    });
                }
            }

            self.disk_read_bps = rd as f64 / dt;
            self.disk_write_bps = wr as f64 / dt;
            push_history(
                &mut self.disk_read_history,
                (self.disk_read_bps / 1024.0) as f32,
            );
            push_history(
                &mut self.disk_write_history,
                (self.disk_write_bps / 1024.0) as f32,
            );
            if popup_open && active_tab == Tab::Disk {
                self.volumes = vols;
            }
        }

        // Hardware SMC sensors: ultra-lean bar summary unless Power tab is open
        self.sensors = if popup_open && active_tab == Tab::Power {
            self.sensor_paths.read()
        } else {
            let mut s = self.sensor_paths.read_bar_summary(
                self.config.show_cpu_temp || (popup_open && active_tab == Tab::Cpu),
                self.config.show_gpu_temp || (popup_open && active_tab == Tab::Cpu),
                self.config.show_power || popup_open,
                self.config.show_fan || (popup_open && active_tab == Tab::Cpu),
            );
            if popup_open && active_tab == Tab::Disk {
                s.nand_temp_c = self.sensor_paths.read_nand_temp();
            }
            s
        };

        push_history(&mut self.cpu_history, self.cpu_pct);
        push_history(&mut self.ram_history, self.ram_pct);
        if let Some(w) = self.sensors.system_power_w {
            push_history(&mut self.power_history, w);
        }

        // Only scan processes when CPU or Memory tab is open (0.0% overhead at idle & other tabs!)
        if popup_open && matches!(active_tab, Tab::Cpu | Tab::Memory) {
            self.refresh_top_processes();
        }
    }

    fn refresh_top_processes(&mut self) {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );
        let cores = self.num_cpus.max(1.0);
        let mut grouped: HashMap<String, (f32, u64)> = HashMap::new();
        for proc_ in self.system.processes().values() {
            if proc_.thread_kind().is_some() {
                continue;
            }
            let name = resolve_proc_name(&proc_.name().to_string_lossy(), proc_.cmd());
            if name.is_empty() {
                continue;
            }
            let entry = grouped.entry(name).or_insert((0.0, 0));
            entry.0 += proc_.cpu_usage() / cores;
            entry.1 = entry.1.saturating_add(proc_.memory());
        }

        let all: Vec<TopProcess> = grouped
            .into_iter()
            .map(|(name, (cpu_pct, mem_bytes))| TopProcess {
                name,
                cpu_pct,
                mem_mib: mem_bytes as f64 / (1024.0 * 1024.0),
            })
            .collect();

        let mut by_cpu = all.clone();
        by_cpu.sort_by(|a, b| {
            b.cpu_pct
                .total_cmp(&a.cpu_pct)
                .then_with(|| b.mem_mib.total_cmp(&a.mem_mib))
        });
        by_cpu.truncate(5);
        self.top_cpu_procs = by_cpu;

        let mut by_mem = all;
        by_mem.sort_by(|a, b| {
            b.mem_mib
                .total_cmp(&a.mem_mib)
                .then_with(|| b.cpu_pct.total_cmp(&a.cpu_pct))
        });
        by_mem.truncate(5);
        self.top_mem_procs = by_mem;
    }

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
        let num_cpus = system.cpus().len();
        let cluster_topology = discover_cpu_clusters(num_cpus);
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
            tab: Tab::Cpu,
            last_telemetry_tab: Tab::Cpu,
            config,
            config_handler,
            system,
            networks,
            disks,
            sensor_paths,
            sensors,
            cluster_topology,
            last_tick: Instant::now(),
            num_cpus: num_cpus.max(1) as f32,
            cpu_pct: 0.0,
            cpu_freq_ghz: 0.0,
            p_avg_ghz: 0.0,
            e_avg_ghz: 0.0,
            per_core: Vec::new(),
            ram_used_gib: 0.0,
            ram_total_gib: 0.0,
            ram_pct: 0.0,
            mem_breakdown: MemBreakdown::default(),
            uptime_secs: 0,
            load_avg: (0.0, 0.0, 0.0),
            top_cpu_procs: Vec::new(),
            top_mem_procs: Vec::new(),
            net_rx_bps: 0.0,
            net_tx_bps: 0.0,
            peak_rx_bps: 0.0,
            peak_tx_bps: 0.0,
            session_rx_bytes: 0,
            session_tx_bytes: 0,
            primary_iface: None,
            local_ipv4: None,
            tailscale_ip: None,
            wifi_link: None,
            disk_read_bps: 0.0,
            disk_write_bps: 0.0,
            volumes: Vec::new(),
            cpu_history: VecDeque::with_capacity(HISTORY_LEN),
            ram_history: VecDeque::with_capacity(HISTORY_LEN),
            power_history: VecDeque::with_capacity(HISTORY_LEN),
            net_rx_history: VecDeque::with_capacity(HISTORY_LEN),
            net_tx_history: VecDeque::with_capacity(HISTORY_LEN),
            disk_read_history: VecDeque::with_capacity(HISTORY_LEN),
            disk_write_history: VecDeque::with_capacity(HISTORY_LEN),
        };
        applet.refresh();

        (applet, Task::none())
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let interval = if self.popup.is_some() {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(self.config.poll_interval_secs.clamp(2, 5))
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
            Message::SelectTab(tab) => {
                self.tab = tab;
                if tab != Tab::Settings {
                    self.last_telemetry_tab = tab;
                }
                self.refresh();
            }
            Message::ToggleSettings => {
                self.tab = if self.tab == Tab::Settings {
                    self.last_telemetry_tab
                } else {
                    Tab::Settings
                };
                self.refresh();
            }
            Message::ApplyPreset(preset) => {
                match preset {
                    BarPreset::Minimal => {
                        self.config.show_cpu = true;
                        self.config.show_cpu_freq = false;
                        self.config.show_cpu_temp = true;
                        self.config.show_gpu_temp = false;
                        self.config.show_power = true;
                        self.config.show_ram = false;
                        self.config.show_fan = false;
                        self.config.show_net = false;
                        self.config.show_disk = false;
                    }
                    BarPreset::Balanced => {
                        self.config.show_cpu = true;
                        self.config.show_cpu_freq = false;
                        self.config.show_cpu_temp = true;
                        self.config.show_gpu_temp = false;
                        self.config.show_power = true;
                        self.config.show_ram = true;
                        self.config.show_fan = false;
                        self.config.show_net = true;
                        self.config.show_disk = false;
                    }
                    BarPreset::Full => {
                        self.config.show_cpu = true;
                        self.config.show_cpu_freq = false;
                        self.config.show_cpu_temp = true;
                        self.config.show_gpu_temp = true;
                        self.config.show_power = true;
                        self.config.show_ram = true;
                        self.config.show_fan = true;
                        self.config.show_net = true;
                        self.config.show_disk = true;
                    }
                }
                self.save_all_config();
            }
            Message::ResetDefaults => {
                self.config = SysMonConfig::default();
                self.save_all_config();
            }
            Message::ResetNetSession => {
                self.session_rx_bytes = 0;
                self.session_tx_bytes = 0;
                self.peak_rx_bps = 0.0;
                self.peak_tx_bps = 0.0;
            }
            Message::SetBarStyle(style) => {
                let s = style.as_str().to_string();
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_bar_style(h, s);
                } else {
                    self.config.bar_style = s;
                }
            }
            Message::SetPollInterval(secs) => {
                let v = secs.clamp(2, 5);
                if let Some(h) = &self.config_handler {
                    let _ = self.config.set_poll_interval_secs(h, v);
                } else {
                    self.config.poll_interval_secs = v;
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

        let accent = Color::from(cosmic.accent_color());
        let fg_on = Color::from(cosmic.background(sys_theme.transparent).on);
        let fg_muted = Color { a: 0.65, ..fg_on };

        let icon_sz = (f32::from(icon_h) * 0.85).max(13.5);
        let spark_w = (f32::from(icon_h) * 2.15).round();
        let spark_h = (f32::from(icon_h) * 0.90).round();
        let ram_bar_w = (f32::from(icon_h) * 1.45).round();
        let ram_bar_h = (f32::from(icon_h) * 0.32).clamp(4.5, 8.0);
        let div_h = (f32::from(icon_h) * 0.72).clamp(10.0, 22.0);
        let inner_gap = theme_spacing.space_xxs.clamp(4, 7);
        let group_gap = theme_spacing.space_xs.clamp(7, 12);
        let target_h = f32::from(icon_h + 2 * pad_minor);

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
                    format!("CPU {:>2.0}%", self.cpu_pct),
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

        let mut groups: Vec<Element<'_, Message>> = Vec::new();
        let show_graphs = style == BarStyle::Graphs;

        // 1. CPU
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
                    format!("{:>2.0}%", self.cpu_pct),
                    cpu_alert.then_some(graph_col),
                ));
            }
            if self.config.show_cpu_freq && self.cpu_freq_ghz > 0.05 {
                r = r.push(self.bar_label(format!("{:.1}GHz", self.cpu_freq_ghz), Some(fg_muted)));
            }
            groups.push(r.into());
        }

        // 2. Thermal + Power + Fan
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

        // 3. Memory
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
                format!("{:>2.0}%", self.ram_pct)
            };
            r = r.push(self.bar_label(label, ram_alert.then_some(bar_col)));
            groups.push(r.into());
        }

        // 4. Network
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
        let tab_btn = |label: &'static str, target: Tab| {
            button::custom(
                text::caption(label)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([5, 4])
            .class(if self.tab == target {
                theme::Button::Suggested
            } else {
                theme::Button::Standard
            })
            .on_press(Message::SelectTab(target))
        };

        let settings_active = self.tab == Tab::Settings;
        let settings_btn = button::custom(tinted_icon(
            ICON_SETTINGS,
            13.0,
            if settings_active {
                Color::BLACK
            } else {
                COL_MUTED
            },
        ))
        .padding([5, 7])
        .class(if settings_active {
            theme::Button::Suggested
        } else {
            theme::Button::Standard
        })
        .on_press(Message::ToggleSettings);

        let header = row![
            tab_btn("CPU", Tab::Cpu),
            tab_btn("Mem", Tab::Memory),
            tab_btn("Power", Tab::Power),
            tab_btn("Net", Tab::Network),
            tab_btn("Disk", Tab::Disk),
            settings_btn,
        ]
        .align_y(Alignment::Center)
        .spacing(4);

        let tab_content: Element<'_, Message> = match self.tab {
            Tab::Cpu => self.view_cpu_tab(),
            Tab::Memory => self.view_memory_tab(),
            Tab::Power => self.view_power_tab(),
            Tab::Network => self.view_network_tab(),
            Tab::Disk => self.view_disk_tab(),
            Tab::Settings => self.view_settings_tab(),
        };

        let body = column![
            widget::container(header).padding([0, 12]).width(Length::Fill),
            widget::container(tab_content)
                .padding([0, 12])
                .width(Length::Fill),
            widget::container(divider::horizontal::default()).padding([2, 12]),
            widget::container(
                button::standard("Open COSMIC Monitor")
                    .on_press(Message::OpenMonitor)
                    .width(Length::Fill),
            )
            .padding([0, 12])
            .width(Length::Fill),
        ]
        .spacing(8)
        .padding([10, 0])
        .width(Length::Fixed(POPUP_WIDTH));

        self.core
            .applet
            .popup_container(widget::container(body))
            .into()
    }
}

impl SysMonApplet {
    fn kv_row<'a>(label: &'static str, value: String, color: Option<Color>) -> Element<'a, Message> {
        let mut val = text::caption(value).font(Font::MONOSPACE);
        if let Some(c) = color {
            val = val.class(theme::Text::Color(c));
        }
        row![
            text::caption(label).class(theme::Text::Color(COL_MUTED)),
            space::horizontal(),
            val,
        ]
        .align_y(Alignment::Center)
        .into()
    }

    fn view_cpu_tab(&self) -> Element<'_, Message> {
        let cpu_vals: Vec<f32> = self.cpu_history.iter().copied().collect();
        let cpu_col = load_color(self.cpu_pct, COL_SAPPHIRE);

        // Card 1: Total CPU area chart + cluster clocks + load/uptime
        let freq_summary = if self.cluster_topology.has_hybrid {
            format!("P {:.2} · E {:.2} GHz", self.p_avg_ghz, self.e_avg_ghz)
        } else {
            format!("{:.2} GHz", self.cpu_freq_ghz)
        };

        let mut summary_card = column![
            row![
                tinted_icon(ICON_CPU, 14.0, cpu_col),
                text::body("CPU"),
                space::horizontal(),
                text::body(format!("{:.1}%", self.cpu_pct))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(cpu_col)),
                text::caption(format!("· {freq_summary}"))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(COL_MUTED)),
            ]
            .align_y(Alignment::Center)
            .spacing(5),
            area_chart(AreaChart::card(cpu_vals, 100.0, cpu_col), Length::Fill, 52.0),
        ]
        .spacing(6);

        let mut meta = row![
            text::caption(format!(
                "Load {:.2} · {:.2} · {:.2}",
                self.load_avg.0, self.load_avg.1, self.load_avg.2
            ))
            .font(Font::MONOSPACE)
            .class(theme::Text::Color(COL_MUTED)),
            space::horizontal(),
            text::caption(format!("Up {}", format_uptime(self.uptime_secs)))
                .class(theme::Text::Color(COL_MUTED)),
        ]
        .align_y(Alignment::Center);

        if let Some(soc) = self.sensors.soc_die_temp_c.or(self.sensors.cpu_temp_c) {
            meta = meta.push(space::horizontal().width(8));
            meta = meta.push(
                text::caption(format!("{:.0}°C", soc))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(temp_color(soc))),
            );
        }
        summary_card = summary_card.push(meta);

        let mut col = column![frosted_card(summary_card.into())].spacing(8);

        // Card 2: Per-core live utilization (Apple Silicon P-cores / E-cores split automatically!)
        if !self.per_core.is_empty() {
            let mut cores_col = column![].spacing(6);
            if self.cluster_topology.has_hybrid {
                let p_cores: Vec<&CoreSample> =
                    self.per_core.iter().filter(|c| c.is_perf).collect();
                let e_cores: Vec<&CoreSample> =
                    self.per_core.iter().filter(|c| !c.is_perf).collect();

                let build_cluster =
                    |title: String, prefix: &'static str, list: Vec<&CoreSample>, base: Color| {
                        let mut grid = column![
                            row![
                                text::caption(title).class(theme::Text::Color(COL_MUTED)),
                                space::horizontal(),
                            ]
                            .align_y(Alignment::Center)
                        ]
                        .spacing(4);

                        for pair in list.chunks(2).enumerate() {
                            let (row_idx, chunk) = pair;
                            let mut r = row![].spacing(10).align_y(Alignment::Center);
                            for (offset, core) in chunk.iter().enumerate() {
                                let num = row_idx * 2 + offset + 1;
                                let c = load_color(core.usage_pct, base);
                                let cell = row![
                                    text::caption(format!("{prefix}{num}"))
                                        .font(Font::MONOSPACE)
                                        .width(Length::Fixed(20.0))
                                        .class(theme::Text::Color(COL_MUTED)),
                                    fill_bar(core.usage_pct / 100.0, c, Length::Fill, 5.0),
                                    text::caption(format!("{:>3.0}%", core.usage_pct))
                                        .font(Font::MONOSPACE)
                                        .width(Length::Fixed(30.0))
                                        .align_x(Alignment::End),
                                ]
                                .align_y(Alignment::Center)
                                .spacing(5)
                                .width(Length::Fill);
                                r = r.push(cell);
                            }
                            if chunk.len() == 1 {
                                r = r.push(space::horizontal().width(Length::Fill));
                            }
                            grid = grid.push(r);
                        }
                        grid
                    };

                if !p_cores.is_empty() {
                    let p_title = format!(
                        "Performance Cores ({}× · max {:.2} GHz)",
                        p_cores.len(),
                        self.cluster_topology.p_max_ghz
                    );
                    cores_col = cores_col.push(build_cluster(p_title, "P", p_cores, COL_SAPPHIRE));
                }
                if !e_cores.is_empty() {
                    let e_title = format!(
                        "Efficiency Cores ({}× · max {:.2} GHz)",
                        e_cores.len(),
                        self.cluster_topology.e_max_ghz
                    );
                    cores_col = cores_col.push(build_cluster(e_title, "E", e_cores, COL_EMERALD));
                }
            } else {
                cores_col = cores_col.push(
                    text::caption(format!("Cores ({})", self.per_core.len()))
                        .class(theme::Text::Color(COL_MUTED)),
                );
                for (row_idx, chunk) in self.per_core.chunks(2).enumerate() {
                    let mut r = row![].spacing(10).align_y(Alignment::Center);
                    for (offset, core) in chunk.iter().enumerate() {
                        let num = row_idx * 2 + offset;
                        let c = load_color(core.usage_pct, COL_SAPPHIRE);
                        r = r.push(
                            row![
                                text::caption(format!("C{num}"))
                                    .font(Font::MONOSPACE)
                                    .width(Length::Fixed(22.0))
                                    .class(theme::Text::Color(COL_MUTED)),
                                fill_bar(core.usage_pct / 100.0, c, Length::Fill, 5.0),
                                text::caption(format!("{:>3.0}%", core.usage_pct))
                                    .font(Font::MONOSPACE)
                                    .width(Length::Fixed(30.0))
                                    .align_x(Alignment::End),
                            ]
                            .align_y(Alignment::Center)
                            .spacing(5)
                            .width(Length::Fill),
                        );
                    }
                    cores_col = cores_col.push(r);
                }
            }
            col = col.push(frosted_card(cores_col.into()));
        }

        // Card 3: Top CPU Processes
        if !self.top_cpu_procs.is_empty() {
            let mut proc_col = column![
                row![
                    text::caption("Top CPU Processes").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    text::caption("CPU · RAM").class(theme::Text::Color(COL_MUTED)),
                ]
                .align_y(Alignment::Center)
            ]
            .spacing(4);

            for p in &self.top_cpu_procs {
                let mem_str = if p.mem_mib >= 1024.0 {
                    format!("{:.1}G", p.mem_mib / 1024.0)
                } else {
                    format!("{:.0}M", p.mem_mib)
                };
                proc_col = proc_col.push(
                    row![
                        text::caption(p.name.clone()),
                        space::horizontal(),
                        text::caption(format!("{:>4.1}%", p.cpu_pct))
                            .font(Font::MONOSPACE)
                            .class(theme::Text::Color(load_color(p.cpu_pct, COL_SAPPHIRE))),
                        text::caption(format!("· {:>5}", mem_str))
                            .font(Font::MONOSPACE)
                            .class(theme::Text::Color(COL_MUTED)),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4),
                );
            }
            col = col.push(frosted_card(proc_col.into()));
        }

        col.into()
    }

    fn view_memory_tab(&self) -> Element<'_, Message> {
        let ram_vals: Vec<f32> = self.ram_history.iter().copied().collect();
        let ram_col = load_color(self.ram_pct, COL_VIOLET);

        // Card 1: Memory usage chart
        let chart_card = frosted_card(
            column![
                row![
                    tinted_icon(ICON_RAM, 14.0, ram_col),
                    text::body("Memory"),
                    space::horizontal(),
                    text::body(format!(
                        "{:.1} / {:.1} GiB",
                        self.ram_used_gib, self.ram_total_gib
                    ))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(ram_col)),
                    text::caption(format!("({:.0}%)", self.ram_pct))
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(COL_MUTED)),
                ]
                .align_y(Alignment::Center)
                .spacing(5),
                area_chart(AreaChart::card(ram_vals, 100.0, ram_col), Length::Fill, 52.0),
            ]
            .spacing(6)
            .into(),
        );

        // Card 2: Detailed /proc/meminfo Breakdown + ZRAM Swap
        let mb = &self.mem_breakdown;
        let total = mb.total_gib.max(self.ram_total_gib).max(1.0) as f32;
        let app_frac = (mb.app_gib as f32 / total).clamp(0.0, 1.0);
        let kernel_frac = (mb.kernel_gib as f32 / total).clamp(0.0, 1.0);
        let cache_frac = (mb.cache_gib as f32 / total).clamp(0.0, 1.0);

        let swap_frac = if mb.swap_total_gib > 0.01 {
            (mb.swap_used_gib / mb.swap_total_gib) as f32
        } else {
            0.0
        };

        let breakdown_card = frosted_card(
            column![
                row![
                    text::caption("Memory Breakdown").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    text::caption(format!("Avail {:.1} GiB", mb.available_gib))
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(COL_EMERALD)),
                ]
                .align_y(Alignment::Center),
                segmented_bar(
                    vec![
                        (app_frac, COL_VIOLET),
                        (kernel_frac, COL_AMBER),
                        (cache_frac, COL_SKY),
                    ],
                    Length::Fill,
                    7.0,
                ),
                row![
                    column![
                        Self::kv_row("App Memory", format!("{:.2} GiB", mb.app_gib), Some(COL_VIOLET)),
                        Self::kv_row("Kernel / Slab", format!("{:.2} GiB", mb.kernel_gib), Some(COL_AMBER)),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    space::horizontal().width(10),
                    column![
                        Self::kv_row("File Cache", format!("{:.2} GiB", mb.cache_gib), Some(COL_SKY)),
                        Self::kv_row("Used Total", format!("{:.2} GiB", mb.used_gib), None),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ],
                divider::horizontal::default(),
                row![
                    text::caption("ZRAM Swap").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    text::caption(format!(
                        "{:.2} / {:.1} GiB",
                        mb.swap_used_gib, mb.swap_total_gib
                    ))
                    .font(Font::MONOSPACE),
                ]
                .align_y(Alignment::Center),
                fill_bar(
                    swap_frac,
                    load_color(swap_frac * 100.0, COL_SAPPHIRE),
                    Length::Fill,
                    5.0,
                ),
            ]
            .spacing(6)
            .into(),
        );

        let mut col = column![chart_card, breakdown_card].spacing(8);

        // Card 3: Top Memory Processes
        if !self.top_mem_procs.is_empty() {
            let total_mib = (self.ram_total_gib * 1024.0).max(1.0);
            let mut proc_col = column![
                row![
                    text::caption("Top Memory Processes").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    text::caption("RAM · %").class(theme::Text::Color(COL_MUTED)),
                ]
                .align_y(Alignment::Center)
            ]
            .spacing(4);

            for p in &self.top_mem_procs {
                let pct = (p.mem_mib / total_mib) * 100.0;
                let mem_str = if p.mem_mib >= 1024.0 {
                    format!("{:.2} GiB", p.mem_mib / 1024.0)
                } else {
                    format!("{:.0} MiB", p.mem_mib)
                };
                proc_col = proc_col.push(
                    row![
                        text::caption(p.name.clone()),
                        space::horizontal(),
                        text::caption(mem_str)
                            .font(Font::MONOSPACE)
                            .class(theme::Text::Color(COL_VIOLET)),
                        text::caption(format!("· {:>4.1}%", pct))
                            .font(Font::MONOSPACE)
                            .class(theme::Text::Color(COL_MUTED)),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(4),
                );
            }
            col = col.push(frosted_card(proc_col.into()));
        }

        col.into()
    }

    fn view_power_tab(&self) -> Element<'_, Message> {
        let mut col = column![].spacing(8);

        // Card 1: System Power chart + AC Input & Rail breakdown
        let pwr_vals: Vec<f32> = self.power_history.iter().copied().collect();
        let sys_w = self.sensors.system_power_w.unwrap_or(0.0);
        let pc = power_color(sys_w);

        let mut pwr_card = column![
            row![
                tinted_icon(ICON_POWER, 14.0, pc),
                text::body("System Power"),
                space::horizontal(),
                text::body(format!("{:.2} W", sys_w))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(pc)),
            ]
            .align_y(Alignment::Center)
            .spacing(5),
        ]
        .spacing(6);

        if !pwr_vals.is_empty() {
            let max_w = pwr_vals.iter().copied().fold(20.0_f32, f32::max);
            pwr_card = pwr_card.push(area_chart(
                AreaChart::card(pwr_vals, max_w, pc),
                Length::Fill,
                48.0,
            ));
        }

        let mut rails_row = row![].spacing(10);
        let mut has_rails = false;
        if let Some(ac) = self.sensors.ac_power_w {
            rails_row = rails_row.push(
                widget::container(Self::kv_row(
                    "AC Input",
                    format!("{:.1} W", ac),
                    (ac > 1.0).then_some(COL_EMERALD),
                ))
                .width(Length::Fill),
            );
            has_rails = true;
        }
        if let Some(rail) = self.sensors.rail_power_w {
            rails_row = rails_row.push(
                widget::container(Self::kv_row("3.8V Rail", format!("{:.2} W", rail), None))
                    .width(Length::Fill),
            );
            has_rails = true;
        }
        if has_rails {
            pwr_card = pwr_card.push(rails_row);
        }
        col = col.push(frosted_card(pwr_card.into()));

        // Card 2: Apple Silicon Thermal & Cooling Sensors Grid
        let mut sensors_left = column![].spacing(4).width(Length::Fill);
        let mut sensors_right = column![].spacing(4).width(Length::Fill);

        let mut sensor_pairs: Vec<(&'static str, f32)> = Vec::new();
        if let Some(t) = self.sensors.soc_die_temp_c.or(self.sensors.cpu_temp_c) {
            sensor_pairs.push(("SoC Die", t));
        }
        if let Some(t) = self.sensors.p_cluster_temp_c {
            sensor_pairs.push(("P-Cluster", t));
        }
        if let Some(t) = self.sensors.e_cluster_temp_c {
            sensor_pairs.push(("E-Cluster", t));
        }
        if let Some(t) = self.sensors.gpu_temp_c {
            sensor_pairs.push(("GPU Die", t));
        }
        if let Some(t) = self.sensors.nand_temp_c {
            sensor_pairs.push(("NVMe NAND", t));
        }
        if let Some(t) = self.sensors.wifi_temp_c {
            sensor_pairs.push(("Wi-Fi / BT", t));
        }
        if let Some(t) = self.sensors.battery.as_ref().and_then(|b| b.temp_c) {
            sensor_pairs.push(("Battery", t));
        }
        if let Some(t) = self.sensors.ambient_temp_c {
            sensor_pairs.push(("Ambient", t));
        }

        for (idx, (name, val)) in sensor_pairs.into_iter().enumerate() {
            let item = Self::kv_row(name, format!("{:.1}°C", val), Some(temp_color(val)));
            if idx % 2 == 0 {
                sensors_left = sensors_left.push(item);
            } else {
                sensors_right = sensors_right.push(item);
            }
        }

        let mut therm_card = column![
            row![
                tinted_icon(ICON_TEMP, 13.0, COL_SKY),
                text::caption("Thermals & Cooling").class(theme::Text::Color(COL_MUTED)),
            ]
            .align_y(Alignment::Center)
            .spacing(5),
            row![sensors_left, space::horizontal().width(10), sensors_right],
        ]
        .spacing(6);

        if let Some(rpm) = self.sensors.fan_rpm {
            let max_rpm = self.sensors.fan_max_rpm.unwrap_or(6550).max(1);
            let frac = (rpm as f32 / max_rpm as f32).clamp(0.0, 1.0);
            let fan_label = if rpm == 0 {
                "0 RPM · Silent".into()
            } else {
                format!("{rpm} / {max_rpm} RPM")
            };
            therm_card = therm_card.push(divider::horizontal::default());
            therm_card = therm_card.push(
                row![
                    tinted_icon(ICON_FAN, 12.0, if rpm > 0 { COL_SKY } else { COL_MUTED }),
                    text::caption("Fan").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    text::caption(fan_label)
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(if rpm > 0 { COL_SKY } else { COL_EMERALD })),
                ]
                .align_y(Alignment::Center)
                .spacing(5),
            );
            therm_card = therm_card.push(fill_bar(frac, COL_SKY, Length::Fill, 4.5));
        }
        col = col.push(frosted_card(therm_card.into()));

        // Card 3: Battery Health
        if let Some(ref b) = self.sensors.battery {
            let status_col = if b.status.eq_ignore_ascii_case("Charging") {
                COL_EMERALD
            } else if b.capacity_pct <= 20 {
                COL_CORAL
            } else {
                COL_SAPPHIRE
            };
            let limit_str = b
                .charge_limit_pct
                .map(|l| format!("Limit {l}%"))
                .unwrap_or_else(|| "Full".into());

            let mut bat_card = column![
                row![
                    tinted_icon(ICON_BATTERY, 13.0, status_col),
                    text::caption("Battery").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    text::caption(format!("{}% · {} · {limit_str}", b.capacity_pct, b.status))
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(status_col)),
                ]
                .align_y(Alignment::Center)
                .spacing(5),
            ]
            .spacing(4);

            if let Some(h) = b.health_pct {
                let wh = match (b.energy_full_wh, b.energy_design_wh) {
                    (Some(f), Some(d)) => format!(" ({f:.1} / {d:.1} Wh)"),
                    _ => String::new(),
                };
                bat_card = bat_card.push(Self::kv_row("Health", format!("{h:.1}%{wh}"), None));
            }
            let mut specs = Vec::new();
            if let Some(c) = b.cycle_count {
                specs.push(format!("{c} cycles"));
            }
            if let Some(v) = b.voltage_v {
                specs.push(format!("{v:.2} V"));
            }
            if let Some(now_wh) = b.energy_now_wh {
                specs.push(format!("{now_wh:.1} Wh now"));
            }
            if !specs.is_empty() {
                bat_card = bat_card.push(Self::kv_row("Details", specs.join(" · "), None));
            }
            col = col.push(frosted_card(bat_card.into()));
        }

        col.into()
    }

    fn view_network_tab(&self) -> Element<'_, Message> {
        let rx_vals: Vec<f32> = self.net_rx_history.iter().copied().collect();
        let tx_vals: Vec<f32> = self.net_tx_history.iter().copied().collect();
        let max_kbs = rx_vals
            .iter()
            .chain(tx_vals.iter())
            .copied()
            .fold(64.0_f32, f32::max);

        // Card 1: Dual Download / Upload throughput chart
        let chart_card = frosted_card(
            column![
                row![
                    tinted_icon(ICON_NET, 14.0, COL_EMERALD),
                    text::body("Throughput"),
                    space::horizontal(),
                    text::caption(format!("↓ {}", format_bytes_rate(self.net_rx_bps)))
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(COL_EMERALD)),
                    text::caption(format!("↑ {}", format_bytes_rate(self.net_tx_bps)))
                        .font(Font::MONOSPACE)
                        .class(theme::Text::Color(COL_SAPPHIRE)),
                ]
                .align_y(Alignment::Center)
                .spacing(6),
                dual_area_chart(
                    rx_vals,
                    tx_vals,
                    max_kbs,
                    COL_EMERALD,
                    COL_SAPPHIRE,
                    Length::Fill,
                    60.0,
                ),
                row![
                    text::caption("● Download").class(theme::Text::Color(COL_EMERALD)),
                    text::caption("● Upload").class(theme::Text::Color(COL_SAPPHIRE)),
                    space::horizontal(),
                    text::caption(format!(
                        "Scale {}",
                        format_bytes_rate(max_kbs as f64 * 1024.0)
                    ))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(COL_MUTED)),
                ]
                .align_y(Alignment::Center)
                .spacing(8),
            ]
            .spacing(6)
            .into(),
        );

        // Card 2: Active Interface & Wi-Fi / Tailscale
        let mut iface_card = column![
            row![
                text::caption("Active Interface").class(theme::Text::Color(COL_MUTED)),
                space::horizontal(),
                text::caption(
                    self.primary_iface
                        .clone()
                        .unwrap_or_else(|| "Disconnected".into())
                )
                .font(Font::MONOSPACE)
                .class(theme::Text::Color(if self.primary_iface.is_some() {
                    COL_EMERALD
                } else {
                    COL_MUTED
                })),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(4);

        iface_card = iface_card.push(Self::kv_row(
            "Local IPv4",
            self.local_ipv4.clone().unwrap_or_else(|| "—".into()),
            None,
        ));

        if let Some(ref ts) = self.tailscale_ip {
            iface_card = iface_card.push(Self::kv_row("Tailscale IP", ts.clone(), Some(COL_SKY)));
        }

        if let Some(ref wifi) = self.wifi_link {
            let (qual_word, q_col) = signal_label(wifi.signal_dbm);
            iface_card = iface_card.push(Self::kv_row(
                "Wi-Fi Signal",
                format!("{} dBm · {qual_word} ({}%)", wifi.signal_dbm, wifi.quality_pct),
                Some(q_col),
            ));
            iface_card = iface_card.push(fill_bar(
                wifi.quality_pct as f32 / 100.0,
                q_col,
                Length::Fill,
                4.5,
            ));
        }

        // Card 3: Session Totals & Peak speeds
        let session_card = frosted_card(
            column![
                row![
                    text::caption("Session Transfer").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    button::custom(text::caption("Reset"))
                        .padding([2, 7])
                        .class(theme::Button::Standard)
                        .on_press(Message::ResetNetSession),
                ]
                .align_y(Alignment::Center),
                Self::kv_row(
                    "Downloaded",
                    format_bytes_total(self.session_rx_bytes),
                    Some(COL_EMERALD),
                ),
                Self::kv_row(
                    "Uploaded",
                    format_bytes_total(self.session_tx_bytes),
                    Some(COL_SAPPHIRE),
                ),
                Self::kv_row(
                    "Peak Speed",
                    format!(
                        "↓{} · ↑{}",
                        format_bytes_rate(self.peak_rx_bps),
                        format_bytes_rate(self.peak_tx_bps)
                    ),
                    None,
                ),
            ]
            .spacing(5)
            .into(),
        );

        column![chart_card, frosted_card(iface_card.into()), session_card]
            .spacing(8)
            .into()
    }

    fn view_disk_tab(&self) -> Element<'_, Message> {
        let rd_vals: Vec<f32> = self.disk_read_history.iter().copied().collect();
        let wr_vals: Vec<f32> = self.disk_write_history.iter().copied().collect();
        let max_kbs = rd_vals
            .iter()
            .chain(wr_vals.iter())
            .copied()
            .fold(256.0_f32, f32::max);

        // Card 1: Dual Read / Write I/O chart + NVMe temp
        let mut io_card = column![
            row![
                tinted_icon(ICON_DISK, 14.0, COL_SKY),
                text::body("Disk I/O"),
                space::horizontal(),
                text::caption(format!("R {}", format_bytes_rate(self.disk_read_bps)))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(COL_SKY)),
                text::caption(format!("W {}", format_bytes_rate(self.disk_write_bps)))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(COL_AMBER)),
            ]
            .align_y(Alignment::Center)
            .spacing(6),
            dual_area_chart(
                rd_vals,
                wr_vals,
                max_kbs,
                COL_SKY,
                COL_AMBER,
                Length::Fill,
                56.0,
            ),
        ]
        .spacing(6);

        let mut footer = row![
            text::caption("● Read").class(theme::Text::Color(COL_SKY)),
            text::caption("● Write").class(theme::Text::Color(COL_AMBER)),
            space::horizontal(),
        ]
        .align_y(Alignment::Center)
        .spacing(8);
        if let Some(nand) = self.sensors.nand_temp_c {
            footer = footer.push(
                text::caption(format!("NVMe {:.0}°C", nand))
                    .font(Font::MONOSPACE)
                    .class(theme::Text::Color(temp_color(nand))),
            );
        }
        io_card = io_card.push(footer);

        // Card 2: Mounted Filesystems
        let mut vol_col = column![
            text::caption("Mounted Volumes").class(theme::Text::Color(COL_MUTED)),
        ]
        .spacing(7);

        if self.volumes.is_empty() {
            vol_col = vol_col.push(
                text::caption("No mounted volumes detected.")
                    .class(theme::Text::Color(COL_MUTED)),
            );
        } else {
            for vol in &self.volumes {
                let col = load_color(vol.pct as f32, COL_SAPPHIRE);
                let size_txt = if vol.total_gb >= 10.0 {
                    format!(
                        "{:.1} / {:.0} GB ({}%)",
                        vol.used_gb, vol.total_gb, vol.pct
                    )
                } else {
                    format!(
                        "{:.0} / {:.0} MB ({}%)",
                        vol.used_gb * 1000.0,
                        vol.total_gb * 1000.0,
                        vol.pct
                    )
                };
                vol_col = vol_col.push(
                    column![
                        row![
                            text::caption(vol.mount.clone()),
                            text::caption(vol.fs_type.clone())
                                .class(theme::Text::Color(COL_MUTED)),
                            space::horizontal(),
                            text::caption(size_txt)
                                .font(Font::MONOSPACE)
                                .class(theme::Text::Color(col)),
                        ]
                        .align_y(Alignment::Center)
                        .spacing(5),
                        fill_bar(vol.pct as f32 / 100.0, col, Length::Fill, 5.0),
                    ]
                    .spacing(3),
                );
            }
        }

        column![frosted_card(io_card.into()), frosted_card(vol_col.into())]
            .spacing(8)
            .into()
    }

    fn view_settings_tab(&self) -> Element<'_, Message> {
        let current_style = BarStyle::from_str(&self.config.bar_style);
        let active_preset = self.current_preset();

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

        let preset_btn = |label: &'static str, target: BarPreset| {
            button::custom(
                text::caption(label)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .class(if active_preset == Some(target) {
                theme::Button::Suggested
            } else {
                theme::Button::Standard
            })
            .on_press(Message::ApplyPreset(target))
        };

        let cadence_btn = |label: &'static str, secs: u64| {
            button::custom(
                text::caption(label)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .class(if self.config.poll_interval_secs == secs {
                theme::Button::Suggested
            } else {
                theme::Button::Standard
            })
            .on_press(Message::SetPollInterval(secs))
        };

        let style_card = frosted_card(
            column![
                row![
                    text::caption("Top Bar Style").class(theme::Text::Color(COL_MUTED)),
                    space::horizontal(),
                    button::custom(text::caption("Reset Defaults"))
                        .padding([2, 7])
                        .class(theme::Button::Standard)
                        .on_press(Message::ResetDefaults),
                ]
                .align_y(Alignment::Center),
                row![
                    style_btn("Graphs", BarStyle::Graphs),
                    style_btn("Icons", BarStyle::Icons),
                    style_btn("Text", BarStyle::Text),
                ]
                .spacing(4),
                text::caption("Quick Presets").class(theme::Text::Color(COL_MUTED)),
                row![
                    preset_btn("Minimal", BarPreset::Minimal),
                    preset_btn("Balanced", BarPreset::Balanced),
                    preset_btn("Full", BarPreset::Full),
                ]
                .spacing(4),
            ]
            .spacing(6)
            .into(),
        );

        let toggle_row = |label: &'static str, val: bool, msg: fn(bool) -> Message| {
            row![
                text::caption(label),
                space::horizontal(),
                toggler(val).on_toggle(msg),
            ]
            .align_y(Alignment::Center)
        };

        let metrics_card = frosted_card(
            column![
                text::caption("Bar Metrics").class(theme::Text::Color(COL_MUTED)),
                toggle_row("CPU Usage %", self.config.show_cpu, Message::SetShowCpu),
                toggle_row(
                    "CPU Frequency (GHz)",
                    self.config.show_cpu_freq,
                    Message::SetShowCpuFreq,
                ),
                toggle_row(
                    "SoC Temperature",
                    self.config.show_cpu_temp,
                    Message::SetShowCpuTemp,
                ),
                toggle_row(
                    "GPU Temperature",
                    self.config.show_gpu_temp,
                    Message::SetShowGpuTemp,
                ),
                toggle_row(
                    "System Power (W)",
                    self.config.show_power,
                    Message::SetShowPower,
                ),
                toggle_row("Memory", self.config.show_ram, Message::SetShowRam),
                toggle_row(
                    "Memory in GiB (vs %)",
                    self.config.ram_in_gib,
                    Message::SetRamInGib,
                ),
                toggle_row("Fan RPM", self.config.show_fan, Message::SetShowFan),
                toggle_row(
                    "Network Speed ↓↑",
                    self.config.show_net,
                    Message::SetShowNet,
                ),
                toggle_row(
                    "Disk Read / Write",
                    self.config.show_disk,
                    Message::SetShowDisk,
                ),
            ]
            .spacing(5)
            .into(),
        );

        let behavior_card = frosted_card(
            column![
                toggle_row(
                    "Monospace Bar Numbers",
                    self.config.use_mono_font,
                    Message::SetUseMonoFont,
                ),
                text::caption("Idle Bar Refresh Rate").class(theme::Text::Color(COL_MUTED)),
                row![
                    cadence_btn("2s Fast", 2),
                    cadence_btn("3s Balanced", 3),
                    cadence_btn("5s Saver", 5),
                ]
                .spacing(4),
            ]
            .spacing(6)
            .into(),
        );

        scrollable(
            column![style_card, metrics_card, behavior_card].spacing(8),
        )
        .height(Length::Fixed(420.0))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_untruncated_wrapped_names() {
        let cmd = vec![OsString::from(
            "/nix/store/abc-cosmic-applet-aurora/bin/.cosmic-applet-sysmon-wrapped",
        )];
        assert_eq!(resolve_proc_name("cosmic-applet-", &cmd), "SysMon Applet");

        let cmd2 = vec![OsString::from("/nix/store/xyz/bin/.antigravity-wrapped")];
        assert_eq!(resolve_proc_name("antigravity", &cmd2), "Antigravity");

        let cmd3 = vec![OsString::from("/nix/store/xyz/bin/cosmic-applets")];
        assert_eq!(resolve_proc_name("cosmic-applets", &cmd3), "COSMIC Applets");
    }

    #[test]
    fn defaults_match_balanced_with_net_and_mono() {
        let cfg = SysMonConfig::default();
        assert_eq!(cfg.bar_style, "graphs");
        assert!(cfg.show_cpu);
        assert!(cfg.show_cpu_temp);
        assert!(cfg.show_power);
        assert!(cfg.show_ram);
        assert!(cfg.ram_in_gib);
        assert!(cfg.show_net);
        assert!(cfg.use_mono_font);
        assert_eq!(cfg.poll_interval_secs, 3);
    }
}
