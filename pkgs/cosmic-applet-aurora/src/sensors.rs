use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default)]
pub struct HardwareSensors {
    pub cpu_temp_c: Option<f32>,
    pub soc_die_temp_c: Option<f32>,
    pub p_cluster_temp_c: Option<f32>,
    pub e_cluster_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub nand_temp_c: Option<f32>,
    pub wifi_temp_c: Option<f32>,
    pub ambient_temp_c: Option<f32>,
    pub system_power_w: Option<f32>,
    pub ac_power_w: Option<f32>,
    pub rail_power_w: Option<f32>,
    pub heatpipe_power_w: Option<f32>,
    pub fan_rpm: Option<u32>,
    pub fan_max_rpm: Option<u32>,
    pub battery: Option<BatteryTelemetry>,
    pub ambient_lux: Option<f32>,
    pub ambient_kelvin: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct BatteryTelemetry {
    pub capacity_pct: u32,
    pub status: String,
    pub health_pct: Option<f32>,
    pub energy_now_wh: Option<f32>,
    pub energy_full_wh: Option<f32>,
    pub energy_design_wh: Option<f32>,
    pub cycle_count: Option<u32>,
    pub power_w: Option<f32>,
    pub voltage_v: Option<f32>,
    pub temp_c: Option<f32>,
    pub charge_limit_pct: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct MemBreakdown {
    pub total_gib: f64,
    pub used_gib: f64,
    pub app_gib: f64,
    pub cache_gib: f64,
    pub kernel_gib: f64,
    pub available_gib: f64,
    pub swap_used_gib: f64,
    pub swap_total_gib: f64,
}

#[derive(Debug, Clone)]
pub struct WifiLink {
    pub iface: String,
    pub signal_dbm: i32,
    pub quality_pct: u8,
}

#[derive(Debug, Clone, Default)]
pub struct CpuClusterTopology {
    /// True for Performance (P) cores on hybrid CPUs (Apple Silicon, Intel hybrid, etc.)
    pub is_perf_core: Vec<bool>,
    pub has_hybrid: bool,
    pub p_max_ghz: f32,
    pub e_max_ghz: f32,
}

#[derive(Debug, Clone, Default)]
pub struct SensorPaths {
    pub smc_hwmon: Option<PathBuf>,
    pub soc_die_hwmon: Option<PathBuf>,
    pub generic_cpu_hwmon: Option<PathBuf>,
    pub battery_dir: Option<PathBuf>,
    pub als_dir: Option<PathBuf>,
    pub cpu_temp_files: Vec<PathBuf>,
    pub p_cluster_temp_files: Vec<PathBuf>,
    pub e_cluster_temp_files: Vec<PathBuf>,
    pub gpu_temp_files: Vec<PathBuf>,
    pub nand_temp_file: Option<PathBuf>,
    pub wifi_temp_file: Option<PathBuf>,
    pub ambient_temp_file: Option<PathBuf>,
    pub sys_power_file: Option<PathBuf>,
    pub ac_power_file: Option<PathBuf>,
    pub rail_power_file: Option<PathBuf>,
    pub heatpipe_power_file: Option<PathBuf>,
    pub fan_file: Option<PathBuf>,
    pub fan_max_file: Option<PathBuf>,
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_f32(path: &Path) -> Option<f32> {
    read_trimmed(path)?.parse::<f32>().ok()
}

fn read_u32(path: &Path) -> Option<u32> {
    read_trimmed(path)?.parse::<u32>().ok()
}

fn max_temp_c(files: &[PathBuf]) -> Option<f32> {
    files
        .iter()
        .filter_map(|p| read_f32(p))
        .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))))
        .map(|mc| mc / 1000.0)
}

impl SensorPaths {
    pub fn discover() -> Self {
        let mut paths = Self::default();

        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let dir = entry.path();
                let Some(name) = read_trimmed(&dir.join("name")) else {
                    continue;
                };
                match name.as_str() {
                    "macsmc_hwmon" => paths.smc_hwmon = Some(dir),
                    "macsmc_soc_die" => paths.soc_die_hwmon = Some(dir),
                    "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "acpitz" => {
                        if paths.generic_cpu_hwmon.is_none() {
                            paths.generic_cpu_hwmon = Some(dir);
                        }
                    }
                    _ => {}
                }
            }
        }

        if let Some(smc) = paths.smc_hwmon.clone()
            && let Ok(entries) = fs::read_dir(&smc)
        {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if let Some(prefix) = name.strip_suffix("_label") {
                    let Some(label) = read_trimmed(&entry.path()) else {
                        continue;
                    };
                    let input = smc.join(format!("{prefix}_input"));
                    if !input.exists() {
                        continue;
                    }
                    let lower = label.to_lowercase();
                    if prefix.starts_with("temp") {
                        if lower.contains("p-cluster") {
                            paths.p_cluster_temp_files.push(input.clone());
                            paths.cpu_temp_files.push(input);
                        } else if lower.contains("e-cluster") {
                            paths.e_cluster_temp_files.push(input.clone());
                            paths.cpu_temp_files.push(input);
                        } else if lower.contains("cpu") {
                            paths.cpu_temp_files.push(input);
                        } else if lower.contains("gpu") {
                            paths.gpu_temp_files.push(input);
                        } else if lower.contains("nand") {
                            paths.nand_temp_file = Some(input);
                        } else if lower.contains("wifi") || lower.contains("wlan") {
                            paths.wifi_temp_file = Some(input);
                        } else if lower.contains("ambient") {
                            paths.ambient_temp_file = Some(input);
                        }
                    } else if prefix.starts_with("power") {
                        if lower.contains("total system") {
                            paths.sys_power_file = Some(input);
                        } else if lower.contains("ac input") {
                            paths.ac_power_file = Some(input);
                        } else if lower.contains("3.8 v rail") || lower.contains("rail") {
                            paths.rail_power_file = Some(input);
                        } else if lower.contains("heatpipe") {
                            paths.heatpipe_power_file = Some(input);
                        }
                    } else if prefix.starts_with("fan") && paths.fan_file.is_none() {
                        paths.fan_file = Some(input);
                        let max_f = smc.join(format!("{prefix}_max"));
                        if max_f.exists() {
                            paths.fan_max_file = Some(max_f);
                        }
                    }
                }
            }
            if paths.fan_file.is_none() && smc.join("fan1_input").exists() {
                paths.fan_file = Some(smc.join("fan1_input"));
            }
            if paths.fan_max_file.is_none() && smc.join("fan1_max").exists() {
                paths.fan_max_file = Some(smc.join("fan1_max"));
            }
        }

        // Discover battery (prefer Apple Silicon macsmc-battery, fallback to BAT*).
        let mac_bat = PathBuf::from("/sys/class/power_supply/macsmc-battery");
        if mac_bat.exists() {
            paths.battery_dir = Some(mac_bat);
        } else if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let p = entry.path();
                if read_trimmed(&p.join("type")).as_deref() == Some("Battery") {
                    paths.battery_dir = Some(p);
                    break;
                }
            }
        }

        // Discover Apple Silicon ALS (lux + ambient color temp).
        if let Ok(entries) = fs::read_dir("/sys/bus/iio/devices") {
            for entry in entries.flatten() {
                let p = entry.path();
                if read_trimmed(&p.join("name")).as_deref() == Some("aop-sensors-als") {
                    paths.als_dir = Some(p);
                    break;
                }
            }
        }

        paths
    }

    fn read_cpu_temp(&self) -> (Option<f32>, Option<f32>) {
        // On Apple Silicon, `macsmc_soc_die/temp1_input` returns the exact hardware max
        // die temperature in a single SMC read — skip the 18 redundant per-cluster sensors.
        if let Some(ref soc_dir) = self.soc_die_hwmon
            && let Some(mc) = read_f32(&soc_dir.join("temp1_input"))
        {
            let c = mc / 1000.0;
            return (Some(c), Some(c));
        }

        let cpu = if !self.cpu_temp_files.is_empty() {
            max_temp_c(&self.cpu_temp_files)
        } else if let Some(ref gen_dir) = self.generic_cpu_hwmon {
            read_f32(&gen_dir.join("temp1_input")).map(|mc| mc / 1000.0)
        } else {
            None
        };

        (None, cpu)
    }

    pub fn read_nand_temp(&self) -> Option<f32> {
        self.nand_temp_file
            .as_ref()
            .and_then(|p| read_f32(p))
            .map(|mc| mc / 1000.0)
    }

    /// Minimal 2-file read for the idle top-bar battery badge (`capacity` + `status`).
    pub fn read_battery_badge(&self) -> Option<(u32, bool)> {
        let bdir = self.battery_dir.as_ref()?;
        let capacity_pct = read_u32(&bdir.join("capacity"))?;
        let status = read_trimmed(&bdir.join("status")).unwrap_or_default();
        Some((capacity_pct, status.eq_ignore_ascii_case("Charging")))
    }

    /// Full battery telemetry read (skips all CPU/GPU/NAND/fan/ALS SMC sensors).
    pub fn read_battery(&self) -> Option<BatteryTelemetry> {
        let bdir = self.battery_dir.as_ref()?;
        let capacity_pct = read_u32(&bdir.join("capacity")).unwrap_or(0);
        let status = read_trimmed(&bdir.join("status")).unwrap_or_else(|| "Unknown".into());
        let cycle_count = read_u32(&bdir.join("cycle_count"));
        let voltage_v = read_f32(&bdir.join("voltage_now")).map(|v| v / 1_000_000.0);
        let energy_now_wh = read_f32(&bdir.join("energy_now"))
            .map(|v| v / 1_000_000.0)
            .or_else(|| {
                let charge_ah = read_f32(&bdir.join("charge_now"))? / 1_000_000.0;
                Some(charge_ah * voltage_v?)
            });
        let energy_full_wh = read_f32(&bdir.join("energy_full"))
            .map(|v| v / 1_000_000.0)
            .or_else(|| {
                let charge_ah = read_f32(&bdir.join("charge_full"))? / 1_000_000.0;
                Some(charge_ah * voltage_v?)
            });
        let energy_design_wh =
            read_f32(&bdir.join("energy_full_design")).map(|v| v / 1_000_000.0);
        let health_pct = match (energy_full_wh, energy_design_wh) {
            (Some(f), Some(d)) if d > 0.0 => Some((f / d) * 100.0),
            _ => match (
                read_f32(&bdir.join("charge_full")),
                read_f32(&bdir.join("charge_full_design")),
            ) {
                (Some(f), Some(d)) if d > 0.0 => Some((f / d) * 100.0),
                _ => None,
            },
        };
        let power_w = read_f32(&bdir.join("power_now")).map(|v| v.abs() / 1_000_000.0);
        let temp_c = read_f32(&bdir.join("temp")).map(|v| v / 10.0);
        let charge_limit_pct = read_u32(&bdir.join("charge_control_end_threshold"));

        Some(BatteryTelemetry {
            capacity_pct,
            status,
            health_pct,
            energy_now_wh,
            energy_full_wh,
            energy_design_wh,
            cycle_count,
            power_w,
            voltage_v,
            temp_c,
            charge_limit_pct,
        })
    }

    /// Lightweight top-bar sensor read when the SysMon popover is closed:
    /// reads ONLY the enabled top-bar metrics (2 SMC reads by default on M5 instead of 40+).
    pub fn read_bar_summary(
        &self,
        need_cpu_temp: bool,
        need_gpu_temp: bool,
        need_power: bool,
        need_fan: bool,
    ) -> HardwareSensors {
        let mut out = HardwareSensors::default();

        if need_cpu_temp {
            let (soc, cpu) = self.read_cpu_temp();
            out.soc_die_temp_c = soc;
            out.cpu_temp_c = cpu;
        }

        if need_gpu_temp && !self.gpu_temp_files.is_empty() {
            out.gpu_temp_c = max_temp_c(&self.gpu_temp_files);
        }

        if need_power {
            if let Some(ref p) = self.sys_power_file
                && let Some(uw) = read_f32(p)
            {
                out.system_power_w = Some(uw / 1_000_000.0);
            } else if let Some(ref bdir) = self.battery_dir
                && let Some(uw) = read_f32(&bdir.join("power_now"))
            {
                out.system_power_w = Some(uw.abs() / 1_000_000.0);
            }
        }

        if need_fan && let Some(ref fan) = self.fan_file {
            out.fan_rpm = read_u32(fan);
        }

        out
    }

    /// Full hardware SMC & battery snapshot (called only when Power tab or Control Center is open).
    pub fn read(&self) -> HardwareSensors {
        let mut out = HardwareSensors::default();

        let (soc, cpu) = self.read_cpu_temp();
        out.soc_die_temp_c = soc;
        out.cpu_temp_c = cpu;
        out.p_cluster_temp_c = max_temp_c(&self.p_cluster_temp_files);
        out.e_cluster_temp_c = max_temp_c(&self.e_cluster_temp_files);
        out.gpu_temp_c = max_temp_c(&self.gpu_temp_files);
        out.nand_temp_c = self.read_nand_temp();
        out.wifi_temp_c = self
            .wifi_temp_file
            .as_ref()
            .and_then(|p| read_f32(p))
            .map(|mc| mc / 1000.0);
        out.ambient_temp_c = self
            .ambient_temp_file
            .as_ref()
            .and_then(|p| read_f32(p))
            .map(|mc| mc / 1000.0);

        if let Some(ref p) = self.sys_power_file
            && let Some(uw) = read_f32(p)
        {
            out.system_power_w = Some(uw / 1_000_000.0);
        }

        if let Some(ref p) = self.ac_power_file
            && let Some(uw) = read_f32(p)
        {
            out.ac_power_w = Some(uw / 1_000_000.0);
        }

        if let Some(ref p) = self.rail_power_file
            && let Some(uw) = read_f32(p)
        {
            out.rail_power_w = Some(uw / 1_000_000.0);
        }

        if let Some(ref p) = self.heatpipe_power_file
            && let Some(uw) = read_f32(p)
        {
            out.heatpipe_power_w = Some(uw / 1_000_000.0);
        }

        if let Some(ref fan) = self.fan_file {
            out.fan_rpm = read_u32(fan);
        }
        if let Some(ref fan_max) = self.fan_max_file {
            out.fan_max_rpm = read_u32(fan_max);
        }

        out.battery = self.read_battery();
        if out.system_power_w.is_none()
            && let Some(ref b) = out.battery
        {
            out.system_power_w = b.power_w;
        }

        if let Some(ref als) = self.als_dir {
            out.ambient_lux = read_f32(&als.join("in_illuminance_input"));
            out.ambient_kelvin = read_f32(&als.join("in_colortemp_input")).map(|v| v.round() as u32);
        }

        out
    }
}

/// Discover hybrid P-core / E-core topology directly from sysfs `scaling_max_freq` (once at startup).
pub fn discover_cpu_clusters(num_cpus: usize) -> CpuClusterTopology {
    let mut freqs_khz: Vec<u64> = Vec::with_capacity(num_cpus);
    for i in 0..num_cpus {
        let p = format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_max_freq");
        let f = fs::read_to_string(&p)
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        freqs_khz.push(f);
    }

    let max_khz = freqs_khz.iter().copied().max().unwrap_or(0);
    let min_khz = freqs_khz
        .iter()
        .copied()
        .filter(|&f| f > 0)
        .min()
        .unwrap_or(0);

    // Hybrid topology exists when high-frequency cores exceed low-frequency cores by >10%
    let has_hybrid = max_khz > 0 && min_khz > 0 && max_khz > (min_khz + min_khz / 10);
    let threshold = if has_hybrid {
        min_khz + (max_khz - min_khz) / 2
    } else {
        u64::MAX
    };

    let is_perf_core = freqs_khz.iter().map(|&f| f >= threshold).collect();
    CpuClusterTopology {
        is_perf_core,
        has_hybrid,
        p_max_ghz: max_khz as f32 / 1_000_000.0,
        e_max_ghz: min_khz as f32 / 1_000_000.0,
    }
}

/// Parse `/proc/meminfo` cleanly in pure Rust for accurate App / File Cache / Kernel / Available / Swap metrics.
pub fn parse_meminfo(content: &str) -> MemBreakdown {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;
    let mut shmem_kb = 0u64;
    let mut anon_kb = 0u64;
    let mut s_reclaim_kb = 0u64;
    let mut s_unreclaim_kb = 0u64;
    let mut kstack_kb = 0u64;
    let mut pagetables_kb = 0u64;
    let mut swap_total_kb = 0u64;
    let mut swap_free_kb = 0u64;

    for line in content.lines() {
        let Some((k, rest)) = line.split_once(':') else {
            continue;
        };
        let val = rest
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        match k {
            "MemTotal" => total_kb = val,
            "MemAvailable" => avail_kb = val,
            "Buffers" => buffers_kb = val,
            "Cached" => cached_kb = val,
            "Shmem" => shmem_kb = val,
            "AnonPages" => anon_kb = val,
            "SReclaimable" => s_reclaim_kb = val,
            "SUnreclaim" => s_unreclaim_kb = val,
            "KernelStack" => kstack_kb = val,
            "PageTables" => pagetables_kb = val,
            "SwapTotal" => swap_total_kb = val,
            "SwapFree" => swap_free_kb = val,
            _ => {}
        }
    }

    const KIB_PER_GIB: f64 = 1024.0 * 1024.0;
    let used_kb = total_kb.saturating_sub(avail_kb);
    let app_kb = anon_kb.saturating_add(shmem_kb);
    let cache_kb = buffers_kb
        .saturating_add(cached_kb)
        .saturating_add(s_reclaim_kb)
        .saturating_sub(shmem_kb);
    let kernel_kb = s_unreclaim_kb
        .saturating_add(kstack_kb)
        .saturating_add(pagetables_kb);
    let swap_used_kb = swap_total_kb.saturating_sub(swap_free_kb);

    MemBreakdown {
        total_gib: total_kb as f64 / KIB_PER_GIB,
        used_gib: used_kb as f64 / KIB_PER_GIB,
        app_gib: app_kb as f64 / KIB_PER_GIB,
        cache_gib: cache_kb as f64 / KIB_PER_GIB,
        kernel_gib: kernel_kb as f64 / KIB_PER_GIB,
        available_gib: avail_kb as f64 / KIB_PER_GIB,
        swap_used_gib: swap_used_kb as f64 / KIB_PER_GIB,
        swap_total_gib: swap_total_kb as f64 / KIB_PER_GIB,
    }
}

pub fn read_mem_breakdown() -> Option<MemBreakdown> {
    let raw = fs::read_to_string("/proc/meminfo").ok()?;
    Some(parse_meminfo(&raw))
}

/// Read live Wi-Fi signal strength from `/proc/net/wireless` with zero subprocess overhead.
pub fn parse_proc_wireless(content: &str) -> Option<WifiLink> {
    for line in content.lines().skip(2) {
        let Some((iface_raw, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface_raw.trim();
        if iface.is_empty() {
            continue;
        }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let level_f = cols[2].trim_end_matches('.').parse::<f32>().ok()?;
        let dbm = if level_f <= 0.0 {
            level_f.round() as i32
        } else {
            // Some drivers report unsigned RSSI offset by 256
            (level_f.round() as i32) - 256
        };
        // Standard Wi-Fi dBm -> quality percentage mapping (-90 dBm = 0%, -40 dBm = 100%)
        let quality_pct = (((dbm + 90).clamp(0, 50) as f32 / 50.0) * 100.0).round() as u8;
        return Some(WifiLink {
            iface: iface.to_string(),
            signal_dbm: dbm,
            quality_pct,
        });
    }
    None
}

pub fn read_wifi_link() -> Option<WifiLink> {
    let raw = fs::read_to_string("/proc/net/wireless").ok()?;
    parse_proc_wireless(&raw)
}

pub fn format_bytes_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1_000_000_000.0 {
        format!("{:.1}G/s", bytes_per_sec / 1_000_000_000.0)
    } else if bytes_per_sec >= 1_000_000.0 {
        format!("{:.1}M/s", bytes_per_sec / 1_000_000.0)
    } else if bytes_per_sec >= 1_000.0 {
        format!("{:.0}K/s", bytes_per_sec / 1_000.0)
    } else {
        format!("{:.0}B/s", bytes_per_sec)
    }
}

pub fn format_bytes_short(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1_000_000_000.0 {
        format!("{:.1}G", bytes_per_sec / 1_000_000_000.0)
    } else if bytes_per_sec >= 100_000_000.0 {
        format!("{:.0}M", bytes_per_sec / 1_000_000.0)
    } else if bytes_per_sec >= 1_000_000.0 {
        format!("{:.1}M", bytes_per_sec / 1_000_000.0)
    } else if bytes_per_sec >= 1_000.0 {
        format!("{:.0}K", bytes_per_sec / 1_000.0)
    } else {
        format!("{:.0}B", bytes_per_sec)
    }
}

pub fn format_bytes_total(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn sparkline(samples: &[f32], max_val: f32) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let scale = max_val.max(1.0);
    samples
        .iter()
        .map(|&v| {
            let norm = (v / scale).clamp(0.0, 1.0);
            let idx = ((norm * 7.0).round() as usize).min(7);
            BARS[idx]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_meminfo_breakdown() {
        let sample = "\
MemTotal:       30868272 kB
MemFree:        19017504 kB
MemAvailable:   22752192 kB
Buffers:           11584 kB
Cached:          6132976 kB
AnonPages:       4030096 kB
Shmem:           1272048 kB
SReclaimable:     150672 kB
SUnreclaim:       171504 kB
KernelStack:       16384 kB
PageTables:        49152 kB
SwapTotal:       8388592 kB
SwapFree:        8126448 kB
";
        let m = parse_meminfo(sample);
        assert!((m.total_gib - 29.438).abs() < 0.02);
        assert!((m.used_gib - 7.740).abs() < 0.02);
        assert!((m.app_gib - 5.056).abs() < 0.02);
        assert!((m.cache_gib - 4.790).abs() < 0.02);
        assert!((m.swap_total_gib - 8.0).abs() < 0.05);
        assert!((m.swap_used_gib - 0.25).abs() < 0.02);
    }

    #[test]
    fn parses_proc_wireless_signal() {
        let sample = "\
Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE
 face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22
  wld0: 0000   46.  -64.  -256        0      0      0    123      0        0
";
        let link = parse_proc_wireless(sample).expect("parse wifi");
        assert_eq!(link.iface, "wld0");
        assert_eq!(link.signal_dbm, -64);
        assert_eq!(link.quality_pct, 52);
    }
}
