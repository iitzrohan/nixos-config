use std::{
    ffi::CString,
    fs::{self, OpenOptions},
    io::Read,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use zbus::{blocking::Connection, zvariant::OwnedFd};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LidMode {
    Suspend,
    Awake,
    Clamshell,
}

impl LidMode {
    fn from_runtime_str(s: &str) -> Option<Self> {
        match s.trim() {
            "awake" | "caffeine" => Some(Self::Awake),
            _ => None,
        }
    }

    fn from_persistent_str(s: &str) -> Self {
        match s.trim() {
            "clamshell" | "ignore" => Self::Clamshell,
            _ => Self::Suspend,
        }
    }
}

fn resolve_mode(runtime_raw: Option<&str>, persistent_raw: Option<&str>) -> LidMode {
    if let Some(mode) = runtime_raw.and_then(LidMode::from_runtime_str) {
        return mode;
    }
    persistent_raw
        .map(LidMode::from_persistent_str)
        .unwrap_or(LidMode::Suspend)
}

fn runtime_base_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_default();
            PathBuf::from(home).join(".local/state")
        })
        .join("aurora-controls")
}

fn read_effective_mode() -> LidMode {
    let runtime_file = runtime_base_dir().join("aurora-controls/lid_mode");
    let persistent_file = state_dir().join("lid_mode");
    let runtime_raw = fs::read_to_string(&runtime_file).ok();
    let persistent_raw = fs::read_to_string(&persistent_file).ok();
    resolve_mode(runtime_raw.as_deref(), persistent_raw.as_deref())
}

/// Migrate legacy persistent `awake`/`caffeine` to `suspend` at daemon startup so
/// Keep Awake is strictly session-scoped and always resets safely across reboots.
fn clean_legacy_persistent_awake() {
    let persistent_file = state_dir().join("lid_mode");
    if let Ok(raw) = fs::read_to_string(&persistent_file)
        && matches!(raw.trim(), "awake" | "caffeine")
    {
        let _ = fs::write(&persistent_file, "suspend\n");
    }
}

fn create_private_fifo(path: &Path) -> std::io::Result<()> {
    unsafe extern "C" {
        fn mkfifo(pathname: *const std::ffi::c_char, mode: u32) -> std::ffi::c_int;
    }
    let _ = fs::remove_file(path);
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid fifo path"))?;
    // SAFETY: c_path is a valid NUL-terminated path string; 0o600 restricts access to the user.
    let rc = unsafe { mkfifo(c_path.as_ptr(), 0o600) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

struct ActiveLocks {
    mode: LidMode,
    /// Open FD returned by org.freedesktop.login1.Manager.Inhibit; dropping closes & releases lock.
    logind_fd: Option<OwnedFd>,
    /// Open session D-Bus connection + cookie for org.freedesktop.ScreenSaver.Inhibit.
    /// Keeping the connection alive keeps cosmic-idle inhibited; UnInhibit + drop releases it.
    screensaver: Option<(Connection, u32)>,
}

impl ActiveLocks {
    fn new() -> Self {
        Self {
            mode: LidMode::Suspend,
            logind_fd: None,
            screensaver: None,
        }
    }

    fn release_all(&mut self) {
        if let Some((conn, cookie)) = self.screensaver.take() {
            let _ = conn.call_method(
                Some("org.freedesktop.ScreenSaver"),
                "/org/freedesktop/ScreenSaver",
                Some("org.freedesktop.ScreenSaver"),
                "UnInhibit",
                &(cookie,),
            );
            drop(conn);
        }
        self.logind_fd = None;
        self.mode = LidMode::Suspend;
    }

    fn acquire_logind(&mut self, what: &str, why: &str) {
        let res: Result<OwnedFd, zbus::Error> = (|| {
            let conn = Connection::system()?;
            let reply = conn.call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "Inhibit",
                &(what, "Aurora Control Center", why, "block"),
            )?;
            reply.body().deserialize()
        })();
        match res {
            Ok(fd) => self.logind_fd = Some(fd),
            Err(err) => eprintln!("aurora-lid-guard: failed to acquire logind inhibitor ({what}): {err}"),
        }
    }

    fn acquire_screensaver(&mut self, why: &str) {
        // Retry briefly during early login while cosmic-idle claims org.freedesktop.ScreenSaver.
        for attempt in 0..10 {
            let res: Result<(Connection, u32), zbus::Error> = (|| {
                let conn = Connection::session()?;
                let reply = conn.call_method(
                    Some("org.freedesktop.ScreenSaver"),
                    "/org/freedesktop/ScreenSaver",
                    Some("org.freedesktop.ScreenSaver"),
                    "Inhibit",
                    &("Aurora Control Center", why),
                )?;
                let cookie: u32 = reply.body().deserialize()?;
                Ok((conn, cookie))
            })();
            match res {
                Ok(pair) => {
                    self.screensaver = Some(pair);
                    return;
                }
                Err(err) => {
                    if attempt == 9 {
                        eprintln!(
                            "aurora-lid-guard: failed to acquire org.freedesktop.ScreenSaver inhibitor: {err}"
                        );
                    } else {
                        thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        }
    }

    fn apply(&mut self, want: LidMode) {
        let healthy = match want {
            LidMode::Suspend => self.logind_fd.is_none() && self.screensaver.is_none(),
            LidMode::Awake => self.logind_fd.is_some() && self.screensaver.is_some(),
            LidMode::Clamshell => self.logind_fd.is_some() && self.screensaver.is_none(),
        };
        if self.mode == want && healthy {
            return;
        }

        self.release_all();
        self.mode = want;

        match want {
            LidMode::Suspend => {}
            LidMode::Awake => {
                self.acquire_logind("sleep:idle:handle-lid-switch", "Keep Awake mode enabled");
                self.acquire_screensaver("Keep Awake mode enabled");
            }
            LidMode::Clamshell => {
                self.acquire_logind("handle-lid-switch:sleep", "Clamshell lid-closed mode enabled");
            }
        }
    }
}

impl Drop for ActiveLocks {
    fn drop(&mut self) {
        self.release_all();
    }
}

fn main() {
    let _ = fs::create_dir_all(state_dir());
    clean_legacy_persistent_awake();

    let fifo_path = runtime_base_dir().join("aurora-lid-guard.wake");
    if let Err(err) = create_private_fifo(&fifo_path) {
        eprintln!("aurora-lid-guard: mkfifo {:?} failed: {err}", fifo_path);
        std::process::exit(1);
    }

    let mut fifo = match OpenOptions::new().read(true).write(true).open(&fifo_path) {
        Ok(f) => f,
        Err(err) => {
            eprintln!("aurora-lid-guard: open {:?} failed: {err}", fifo_path);
            std::process::exit(1);
        }
    };

    let mut locks = ActiveLocks::new();
    let mut buf = [0u8; 64];

    loop {
        locks.apply(read_effective_mode());
        // Pure event-driven blocking read (0 wakeups/hr); wakes instantly via wake_fifo.
        match fifo.read(&mut buf) {
            Ok(0) => thread::sleep(Duration::from_millis(200)),
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => {
                eprintln!("aurora-lid-guard: fifo read error: {err}");
                thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_session_awake_over_persistent_modes() {
        assert_eq!(resolve_mode(None, None), LidMode::Suspend);
        assert_eq!(resolve_mode(None, Some("suspend\n")), LidMode::Suspend);
        assert_eq!(resolve_mode(None, Some("clamshell\n")), LidMode::Clamshell);
        assert_eq!(resolve_mode(None, Some("ignore")), LidMode::Clamshell);
        // Legacy persistent awake must never keep the laptop awake after reboot.
        assert_eq!(resolve_mode(None, Some("awake\n")), LidMode::Suspend);
        assert_eq!(resolve_mode(None, Some("caffeine")), LidMode::Suspend);
        // Active session runtime override wins over suspend or clamshell.
        assert_eq!(
            resolve_mode(Some("awake\n"), Some("suspend\n")),
            LidMode::Awake
        );
        assert_eq!(
            resolve_mode(Some("awake\n"), Some("clamshell\n")),
            LidMode::Awake
        );
    }
}
