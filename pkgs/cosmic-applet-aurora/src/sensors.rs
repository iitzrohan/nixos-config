use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default)]
pub struct HardwareSensors {
    pub cpu_temp_c: Option<f32>,
    pub soc_die_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub nand_temp_c: Option<f32>,
    pub system_power_w: Option<f32>,
    pub ac_power_w: Option<f32>,
    pub fan_rpm: Option<u32>,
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
pub struct SensorPaths {
    pub smc_hwmon: Option<PathBuf>,
    pub soc_die_hwmon: Option<PathBuf>,
    pub generic_cpu_hwmon: Option<PathBuf>,
    pub battery_dir: Option<PathBuf>,
    pub als_dir: Option<PathBuf>,
    pub cpu_temp_files: Vec<PathBuf>,
    pub gpu_temp_files: Vec<PathBuf>,
    pub nand_temp_file: Option<PathBuf>,
    pub sys_power_file: Option<PathBuf>,
    pub ac_power_file: Option<PathBuf>,
    pub fan_file: Option<PathBuf>,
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
                        if lower.contains("cpu") || lower.contains("p-cluster") || lower.contains("e-cluster") {
                            paths.cpu_temp_files.push(input);
                        } else if lower.contains("gpu") {
                            paths.gpu_temp_files.push(input);
                        } else if lower.contains("nand") {
                            paths.nand_temp_file = Some(input);
                        }
                    } else if prefix.starts_with("power") {
                        if lower.contains("total system") {
                            paths.sys_power_file = Some(input);
                        } else if lower.contains("ac input") {
                            paths.ac_power_file = Some(input);
                        }
                    } else if prefix.starts_with("fan") && paths.fan_file.is_none() {
                        paths.fan_file = Some(input);
                    }
                }
            }
            if paths.fan_file.is_none() && smc.join("fan1_input").exists() {
                paths.fan_file = Some(smc.join("fan1_input"));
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
            self.cpu_temp_files
                .iter()
                .filter_map(|p| read_f32(p))
                .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))))
                .map(|mc| mc / 1000.0)
        } else if let Some(ref gen_dir) = self.generic_cpu_hwmon {
            read_f32(&gen_dir.join("temp1_input")).map(|mc| mc / 1000.0)
        } else {
            None
        };

        (None, cpu)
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
            let max_mc = self
                .gpu_temp_files
                .iter()
                .filter_map(|p| read_f32(p))
                .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
            out.gpu_temp_c = max_mc.map(|mc| mc / 1000.0);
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

    pub fn read(&self) -> HardwareSensors {
        let mut out = HardwareSensors::default();

        let (soc, cpu) = self.read_cpu_temp();
        out.soc_die_temp_c = soc;
        out.cpu_temp_c = cpu;

        if !self.gpu_temp_files.is_empty() {
            let max_mc = self
                .gpu_temp_files
                .iter()
                .filter_map(|p| read_f32(p))
                .fold(None::<f32>, |acc, v| Some(acc.map_or(v, |a| a.max(v))));
            out.gpu_temp_c = max_mc.map(|mc| mc / 1000.0);
        }

        if let Some(ref nand) = self.nand_temp_file
            && let Some(mc) = read_f32(nand)
        {
            out.nand_temp_c = Some(mc / 1000.0);
        }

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

        if let Some(ref fan) = self.fan_file {
            out.fan_rpm = read_u32(fan);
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
    if bytes_per_sec >= 1_000_000.0 {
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
