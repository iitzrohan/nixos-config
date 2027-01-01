# NixOS Configuration — Pure-Wayland Zero-Qt Multi-Host Flake

A modular, multi-host, multi-user, multi-architecture NixOS flake designed for **Aurora Silicon NixOS** (Apple Silicon Macs, `aarch64-linux`) and standard Linux machines (`x86_64-linux` / `aarch64-linux`).

Built around a **zero-Qt, zero-KDE, zero-GNOME-desktop, pure-Wayland** architecture with two cleanly selectable desktop environments per host:

1. **Native Pure-Rust COSMIC Desktop (`my.desktop.cosmic`, default on `macbook-pro-m5`)** — System76's COSMIC 1.12 (`cosmic-comp`, `cosmic-panel`, `cosmic-greeter`, `cosmic-files`, `cosmic-term`, `cosmic-settings`, `xdg-desktop-portal-cosmic`) enhanced with surgical upstream-gated patches, an authentic Obsidian/Sapphire frosted-glass theme, and our native pure-Rust Vorssaint-inspired applet suite (**System Monitor**, **Aurora Control Center**, **Clipboard History**, **macOS Battery**).
2. **Niri + Noctalia v5 (`my.desktop.niriNoctalia`)** — Preserved modularly for hosts that prefer Niri's scrollable tiling + Noctalia shell, with automatic zero-trace cleanup when switching desktops.

No Home Manager, no external flake bloat, full Bazzite-style ergonomics (`ujust` with context-aware Touch ID Polkit elevation, rootless Podman/Distrobox, declarative Flathub/Flatpak sync, native Steam/GameMode/Gamescope gaming).

---

## Highlights

- **Native Pure-Rust COSMIC Desktop (`my.desktop.cosmic`):**
  - **Compositor (`cosmic-comp` 1.12 + 7 surgical patches, auto-gated `< 1.13.0`):**
    - Backports upstream PR `#3215` deferred `TilingBlocker` attachment on `ack_configure` and fixes the 500 ms `TilingBlocker` ↔ `wl_surface.frame` deadlock so newly-mapped tiled windows open instantaneously without blinking.
    - Adds native hardware DRM 3×3 `CTM` color temperature support (`com.system76.CosmicComp/v1/color_temperature`) for zero-overhead True Tone & Night Light on Apple Silicon and standard KMS displays.
    - Adds native compositor 3- & 4-finger touchpad gestures (3-finger ↑/↓ 1:1 workspace glide with 6px direction-lock deadzone and liftoff-wobble-proof macOS/Niri thresholds, 3-finger ←/→ 1:1 scrollable strip glide in Scrolling mode or window focus in Grid mode, 4-finger ↑ Mission Control overview / ↓ Launcher & close overview / ←/→ Window Switcher) and keeps directional focus strictly within the current workspace (no accidental workspace spillover).
    - Adds native **per-app workspace assignment & sparse numbered workspaces** (`0006-workspace-assignment.patch`, live-reloaded from `com.system76.CosmicSettings.WindowRules/v1/workspace_assignment`): i3/Sway/Hyprland-style dynamic sparse slots (`Workspace.slot`, advertised natively over `ext-workspace-v1`) so only occupied or active workspaces appear in sorted numeric order (zero blank filler workspaces between `1..7`), direct logical-slot addressing for `Super + 1..9` & `MoveToWorkspace`/`SendToWorkspace`, animation-safe empty cleanup, slot-stable per-workspace tiling modes, configurable `follow_focus`, and explicit pass-through rules (PiP, Steam toasts/popups).
    - Adds native **per-workspace Scrollable Tiling & Global Scratchpad** (`0007-scrollable-tiling.patch`, plus native UI controls in `cosmic-applets` and `cosmic-settings`): Niri-style horizontal scrolling strip powered by COSMIC's built-in `Spring` physics & `RubberBand` overscroll, centered `1/2` first-column default, persistent per-app column width & maximized-state memory (`$XDG_STATE_HOME/cosmic-comp/scrolling_widths.ron`, written atomically only on change), 3-preset `Super + R` cycling (`1/3 → 1/2 → 2/3`), `Super + F` column maximize/restore (preserved seamlessly across fullscreen, minimize, close/reopen, and cross-workspace moves), `Super + -/=` width ±10%, `Super + Shift + -/=` vertical row height ±10%, mouse-edge column/row resize, `Super + E` center column, `Super + [/]` consume/expel vertical column stacking, `Super + Shift + Y` live Grid ↔ Scrolling switching, and a global i3/Sway-style round-robin Scratchpad (`Super + Z` / `Super + Shift + Z`).
  - **Native Pure-Rust Applets (`pkgs/cosmic-applet-aurora`, unified flush `360 px` COSMIC popups):**
    - **`cosmic-applet-sysmon` (Top-Left):** Cohesive native COSMIC telemetry strip using Lucide hardware glyphs (CPU, RAM, Disk), battery-matched `14 px` framed CPU micro-chart & vertical RAM capsule, compact 2-line stacked `▼`/`▲` Network & Disk throughput badge, and native COSMIC UI typography (`Adwaita Sans`) with a frosted 5-tab popover (**CPU** with hybrid P-core / E-core cluster clocks & per-core bars + clean Electron/Chromium-grouped Top 5 CPU processes, **Mem** with `/proc/meminfo` App/Kernel/Cache segmented bar + ZRAM + Top 5 RAM processes, **Power** with system/AC/3.8V-rail watts + 8-sensor Apple M5 thermal grid + Fan RPM bar + Battery Health, **Net** with dual ↓/↑ chart + local/Tailscale IP + Wi-Fi dBm + session totals/peaks, **Disk** with dual R/W chart + NVMe temp + deduplicated volume bars) and a **`⚙`** Bar Setup gear toggle (`Minimal/Balanced/Full` presets, metric toggles, idle refresh cadence `2s/3s/5s`). Uses a minimal 2-file SMC bar summary when closed.
    - **`cosmic-applet-aurora` (Top-Right Control Center) & `aurora-lid-guard`:** Frosted macOS Sequoia-style cards for **System** (Auto-Brightness + lux, True Tone + room Kelvin, hardware CTM Night Light + warmth slider, **ProMotion / Refresh Rate** `120 Hz VRR` / `120 Hz` / `60 Hz`, 80%/100% Battery Charge Limit, 3-mode Lid & Sleep Guard powered by pure-Rust `aurora-lid-guard` holding both session `org.freedesktop.ScreenSaver` + system `logind` inhibitors with warm amber top-bar Keep Awake indicator at `0.0 cs/s` idle, Boot macOS Next) and **Connect** (Tailscale + IP, AirPlay Receiver, Syncthing + UI, LAN Mouse, RustDesk incoming toggle + GUI, LocalSend, Valent, Android Mirror, Bitwarden + SSH Agent). Includes an event-driven PipeWire privacy monitor (`pw-dump -m`, `0.0 cs/s` idle).
    - **`cosmic-applet-clipboard` (Top-Right First-Class Clipboard History):** Event-driven (`wl-paste --watch`, `0.0 cs/s` idle) frosted Obsidian clipboard overlay (`Super + V`) and top-bar popover supporting **native images & screenshots** (lossless PNG + pre-scaled Retina thumbnails, SHA-256 deduplication, bounded auto-GC, 1-click View in COSMIC Viewer & Save to `~/Pictures/Clipboard`), smart **Links** (domain chip + Open), **Colors** (live color swatch), **Files** (`text/uri-list`), **Text/Code**, category filters (`All · Text · Images · Links · Pinned`), header **Pause / Incognito** mode (amber bar indicator), `Alt+1..9` quick-pick, full keyboard navigation, `0600` local persistence, and `wl-clipboard 2.3` `CLIPBOARD_STATE=sensitive` + Bitwarden exclusion.
    - **`cosmic-applet-battery` (Top-Right macOS Battery):** Native GPU-Canvas macOS Sequoia-style battery capsule with bold percentage numerals rendered **inside** the battery body (proportional fill, green + lightning bolt when charging, amber in Power Saver mode, coral red at `≤ 20%`, scaling across `XS`–`XL` and Dark/Light themes) plus a frosted popover with live ETA, Watts, health/cycles, Power Mode pills, and Display/Keyboard Brightness sliders. Driven by a zero-fork background badge watcher (`0.0 cs/s` main thread, zero idle GPU redraws).
  - **Pure Native Linux + Niri + COSMIC Keybinding Grammar (Zero Remappers):** Zero `xremap`, zero `uinput`, zero modifier split-brain — `Ctrl` stays 100% native inside apps & terminals (`Ctrl+C/V/X/Z/W/T/F/L/S`), while `Super (⌘)` cleanly owns the Window Manager, Scrollable Strip, Scratchpad, Clipboard, Workspaces, Monitors, and Screenshots across both COSMIC and Niri. Includes macOS-style `cursor_hide.while_typing: true` paired with Aurora's smart `libinput` typing guard.
  - **COSMIC Applets, Settings, Files, OSD & Native Portals:**
    - `cosmic-applets` (`0001-app-list-fix-duplicate-drag-icon.patch`, `0002-tiling-applet-scrolling-mode.patch`): Fixes duplicate dock drag icons and adds per-workspace `Floating | Grid | Scrolling` controls + live shortcut hints to COSMIC's native Tiling applet.
    - `cosmic-settings` (`0001-window-management-scrolling-tiling.patch`): Adds native **Tiling** settings (`Default tiling layout`, `Default column width`, `Center focused column`, `Always center single column`) under **Desktop → Window Management** with 2-way live sync.
    - `cosmic-files` (`0001-context-actions-submenu.patch`): Native `Share ▸` right-click submenu (**LocalSend** files & folders, **Taildrop** files + auto-zipped folders, **Valent** files) alongside `Open in Zed` and `Open in Antigravity` (`Shift+Right-Click` / `Ctrl+Shift+C` for native `Copy path`).
    - `cosmic-osd` (`0001-polkit-dialog-pam-messages-and-prompt-gating.patch`): Renders live PAM Touch ID prompts and gates password submission until PAM asks (`timeout=8 max-tries=2` fast handoff).
    - Native **`xdg-desktop-portal-cosmic` priority** (`/etc/xdg/xdg-desktop-portal/cosmic-portals.conf`) overrides Flatpak's generic `portals.conf` so Zed, Chrome, Firefox, Antigravity, and Flatpak apps all open COSMIC's native pure-Rust File Chooser.
  - **Unified Obsidian + Sapphire Theme, Typography & Frosted Glass:** Authentic `cosmic-theme` v2 dark theme (`#111114` Obsidian + `#8ab4f8` Sapphire Blue + `Compact` density + GPU frosted surfaces + `1px` active outline), `Adwaita Sans` UI + `JetBrains Mono` + `Symbols Nerd Font Mono` terminal/code typography across COSMIC Term & Zed, declarative system `dconf` dark defaults + `adw-gtk3-dark` for GTK/Electron/Flutter parity, 15 declarative floating window exceptions, and Touch ID login/lockscreen (`cosmic-greeter`).
- **Zero-Tradeoff Power, I/O & Efficiency Tuning:**
  - Btrfs `/` & `/home` mounted with `noatime,commit=60` (preserving `compress=zstd:1` and `discard=async`), `workqueue.power_efficient=1` (routes unbound kernel housekeeping onto E-cores without throttling P-core boost), ZRAM/NVMe VM sysctls (`dirty_writeback_centisecs=1500`, `dirty_expire_centisecs=6000`, `swappiness=100`, `page-cluster=0`, `vfs_cache_pressure=50`), `MaxUse=200M` journal & coredump caps, weekly `nix.gc` (14 d) & `nix.optimise`, pure blocking `aurora-lid-guard` (`0` wakeups/hr), and disabled redundant `fstrim.timer`, `ModemManager`, and `cups-browsed`.
  - Background build ergonomics: `nix-daemon` runs with `batch` CPU scheduling, `Nice = 15`, and `idle` I/O class so full-throttle builds never stutter audio or desktop animations.
- **Browsers, Passkeys, Git SSH Signing & Continuity:**
  - Declarative default browser (`my.browsers.default`), official **Google Chrome** (`aarch64-linux` + `x86_64-linux` native Wayland HiDPI, AVD VA-API hardware decode **and** encode, native ARM64 Widevine DRM, 2-finger macOS swipe, Bluetooth caBLE QR passkeys, clean managed policies) alongside **Firefox** (Aurora VA-API decode + hardware WebRTC encode).
  - **Bitwarden** (official Desktop Touch ID/Polkit unlock + SSH Agent `IdentityAgent` + auto-installed Firefox & Chrome extensions), Secure Enclave Touch ID FIDO2 (`aurora.fido`), 10-minute OpenSSH `ControlMaster` multiplexing scoped to Git forges (`github.com`, `gitlab.com`, `codeberg.org`), multi-user declarative Git SSH commit signing (`my.userGit.<user>`) + `gnupg`/`pinentry-gnome3`, zero-sudo per-user local HTTPS CA trust (`dev-trust-ca` / `ujust trust-ca` with `nssTools` + combined `SSL_CERT_FILE` bundle + unprivileged `:443` binding), **LocalSend**, **Valent**, **Tailscale** (+ folder-capable **Taildrop**), **Syncthing**, **lan-mouse**, **RustDesk** (zero-Qt Flutter UI, Apple AVE/AVD hardware H.264/HEVC codecs, on-demand incoming Wayland service), **UxPlay** (AirPlay 2), **scrcpy**, **usbmuxd/ifuse/gvfs** (USB-C iPhone files), **rclone**, and a pure-Rust modern shell (**starship** with runtime icons & color-coded git counts, **atuin**, **zoxide**, **fzf**, **rg**, **fd**, **eza**, **bat**, **mosh**).
- **Truly Modular Across Macs & Linux PCs:**
  - **Aurora Silicon Macs:** Preserves `aurora-update`, GRUB/Stage 2 trial updates, binary caches, Apple Silicon kernel, Mesa/Vulkan, AVD VA-API, `speakerguardd-v2`, Touch ID/SEP, and `aurora-flatpak-gl`.
  - **Standard Linux (`x86_64-linux` / `aarch64-linux`):** `modules/core/workstation.nix` automatically wires PipeWire, NetworkManager, Bluetooth, `hardware.graphics`, Firefox, `power-profiles-daemon`, `zramSwap`, `printing`, `udisks2`, and `fwupd` with `lib.mkDefault`.

---

## Repository Structure

```text
nixos-config/
├── flake.nix                      # Entry point with mkAuroraHost & mkLinuxHost helpers
├── flake.lock                     # Single pinned lockfile (Aurora + nixpkgs)
├── hosts/
│   ├── macbook-pro-m5/            # 14-inch MacBook Pro M5 (Mac17,2 / J704) — Native COSMIC
│   │   ├── machine.nix            # Hardware UUIDs from Aurora installer
│   │   ├── default.nix            # Feature toggles & workspace assignment rules (my.*)
│   │   └── niri.kdl               # Optional Niri output profile if switching desktops
│   └── examples/                  # Ready-to-copy host templates
│       ├── aurora-mac-mini/       # Apple Silicon desktop
│       ├── linux-laptop/          # Standard x86_64/ARM64 Linux laptop
│       └── linux-desktop/         # Standard x86_64 Linux desktop PC
├── users/
│   ├── iitzrohan.nix              # User account, groups, rootless subuid/subgid, Git signing
│   └── example.nix                # Ready-to-copy user template
├── pkgs/
│   └── cosmic-applet-aurora/      # Pure-Rust libcosmic applet suite (SysMon, Control Center, Clipboard, macOS Battery)
├── patches/
│   ├── cosmic-applets/            # Dock duplicate-icon fix + native Floating/Grid/Scrolling Tiling applet controls
│   ├── cosmic-comp/               # PR #3215 blocker fix, frame unblock, DRM CTM, gestures, workspace assignment & Scrollable Tiling + Scratchpad
│   ├── cosmic-files/              # Declarative `submenu` (Share >) support for context_actions
│   ├── cosmic-osd/                # Polkit PAM prompt gating + live Touch ID message rendering (#172)
│   └── cosmic-settings/           # Native Window Management -> Tiling controls for Scrollable Tiling
├── modules/
│   ├── options.nix                # Central `my.*` option declarations
│   ├── core/
│   │   ├── common.nix             # Base CLI, fonts, VM/workqueue sysctls, journald/coredump, nix gc/optimise, logind, nh, ujust
│   │   ├── workstation.nix        # Cross-platform desktop plumbing (PipeWire, NM, BT, Firefox, zram, on-demand CUPS)
│   │   ├── aurora.nix             # Aurora minimal profile, Btrfs noatime/commit=60, charge-limit polkit, Touch ID FIDO2, SoC temp
│   │   ├── aurora-ambient.nix     # Zero-fork Apple Silicon True Tone (hardware CTM for COSMIC & Niri)
│   │   └── flatpak.nix            # Declarative Flathub remote + Flatpak app sync
│   ├── desktop/
│   │   ├── cosmic.nix             # Native COSMIC 1.12, notch panel, dock, theme, dconf, portals, WindowRules, Share >
│   │   ├── niri-noctalia.nix      # Alternative self-contained Niri (26.04+/26.12-ready) + Noctalia v5 desktop
│   │   ├── noctalia-config.nix    # Composable Noctalia TOML generator
│   │   └── switch-cleanup.nix     # Zero-trace user profile cleanup when switching COSMIC <-> Niri+Noctalia
│   └── profiles/
│       ├── chrome.nix             # Official Google Chrome (Wayland HiDPI, VA-API decode+encode, caBLE, managed policies)
│       ├── passkeys.nix           # FIDO2 udev + Bitwarden Desktop/CLI + SSH IdentityAgent/ControlMaster + extensions
│       ├── continuity.nix         # LocalSend, Valent, Tailscale + folder Taildrop, Syncthing, lan-mouse, RustDesk, UxPlay, scrcpy
│       ├── shell.nix              # starship, atuin, zoxide, fzf, rg, fd, eza, bat, mosh
│       ├── dev.nix                # Zed, mise + nix-ld, direnv, gh, lazygit, delta, gnupg, gcloud, dev-trust-ca/nssTools, :443, userGit
│       ├── social.nix             # Native Wayland Vesktop (Discord + PipeWire audio) & official Flathub Telegram (zero-Qt NixOS)
│       ├── antigravity.nix        # Arch-aware Google Antigravity App + StartupWMClass fix
│       ├── gaming.nix             # Steam + GameMode + Gamescope + MangoHud
│       └── containers.nix         # Rootless Podman (Docker compat) + Distrobox + podman-tui
└── dotfiles/
    ├── wallpapers/                # Shared curated Obsidian / Sapphire Silk / Midnight Titanium wallpapers
    ├── cosmic/                    # Pure native COSMIC theme-dark v2 & Obsidian CosmicTerm seeds
    ├── niri/ & noctalia/          # Self-contained Niri + Noctalia v5 configs, palettes, plugins & templates
    ├── fastfetch/config.jsonc     # Obsidian/Sapphire fastfetch layout
    ├── helix/config.toml          # Writable seed config
    ├── btop/btop.conf             # Writable seed config
    └── xdg/                       # Launcher cleanup & MIME helpers
```

---

## Modular Host Options (`my.*`)

Every host declares only the features it wants inside `hosts/<name>/default.nix`:

| Option | Type / Default | Purpose |
| :--- | :--- | :--- |
| `my.hardware.laptop` | `bool` (`false`) | Enables laptop lid `logind` rules, battery charge limit, and 3-mode `aurora-lid-guard` |
| `my.hardware.powerKey` | `"lock" \| "suspend" \| "poweroff" \| "ignore"` | Short power-button action (defaults to `"lock"` on laptops, `"poweroff"` on desktops) |
| `my.hardware.lidSwitch` | `"suspend" \| "ignore" \| "lock" \| "poweroff"` | Default lid-close action on battery (runtime-overridable in Control Center) |
| `my.timezone.auto` | `bool` (`true`) | Automatic timezone via `geoclue2` + `systemd-timedated` |
| `my.desktop.cosmic.enable` | `bool` (`false`) | Native pure-Rust COSMIC 1.12, `cosmic-greeter` Touch ID, `adw-gtk3-dark`, portals, Scrollable Tiling & applets |
| `my.desktop.cosmic.notchPanel` | `bool` (`false`) | Notch-split top panel (empty center for MacBook camera notch; clock on right wing) |
| `my.desktop.cosmic.workspaceAssignments` | `[submodule]` (`[]`) | Declarative per-app workspace rules (`appid`, `title`, `workspace`, `workspaceName`, `followFocus`, `enabled`) |
| `my.desktop.niriNoctalia.enable` | `bool` (`false`) | Alternative Niri + Noctalia v5 desktop (mutually exclusive with `cosmic`) |
| `my.ambientDisplay.enable` | `bool` (`false`) | Zero-fork Apple Silicon True Tone (hardware DRM `CTM`; brightness handled by `aurora-display-light`) |
| `my.browsers.default` | `"firefox" \| "chrome"` (`"firefox"`) | Default web browser across XDG MIME handlers (`xdg-open`, COSMIC & Niri `mimeapps.list`) |
| `my.browsers.chrome.enable` | `bool` (`false`) | Official Google Chrome (native Wayland HiDPI, VA-API decode+encode, 2-finger swipe, caBLE passkeys) |
| `my.passkeys.enable` / `.bitwarden.*` | `bool` (`false`) | FIDO2 udev + official Bitwarden Desktop (autostart, Touch ID/SSH agent, `SSH_AUTH_SOCK`, Git SSH multiplexing) & browser extensions |
| `my.continuity.enable` *(+ 10 sub-toggles)* | `bool` (`false`) | LocalSend, Valent, Tailscale (+ folder Taildrop), Syncthing, `lan-mouse`, **RustDesk** (on-demand), UxPlay, `scrcpy`, iOS USB, `rclone` |
| `my.shell.modern.enable` | `bool` (`false`) | `starship` (project runtimes + git counts), `atuin`, `zoxide`, `fzf`, `ripgrep`, `fd`, `eza`, `bat`, `mosh`, `onefetch`, `dysk`, `dust` |
| `my.dev.enable` *(+ `.zed`, `.mise`, `.tools`, `.gpg`, `.gcloud`)* | `bool` (`false`) | **Zed**, **`mise`** + `nix-ld` + `nix-direnv`, `gh`, `lazygit`, `delta`, `nixd`, `nixfmt`, `gnupg`, **`gcloud`** (`google-cloud-sdk`), `nssTools` + `dev-trust-ca`, unprivileged `:443` |
| `my.social.enable` *(+ `.discord`, `.telegram`)* | `bool` (`false`) | Native Wayland **Vesktop** (ARM64/x86_64 Discord + PipeWire `venmic` audio) & official Flathub **Telegram** (`org.telegram.desktop`, zero-Qt NixOS) |
| `my.userGit.<user>.*` | `attrsOf submodule` | Multi-user declarative `~/.config/git/config`, SSH commit signing & `allowed_signers` |
| `my.flatpak.enable` / `.apps` | `bool` / `[str]` | Flathub remote + automatic system Flatpak app installation |
| `my.antigravity.enable` | `bool` (`false`) | Google Antigravity desktop app + native Wayland HiDPI + dock icon grouping |
| `my.gaming.enable` | `bool` (`false`) | Steam + GameMode + Gamescope + MangoHud |
| `my.containers.enable` | `bool` (`false`) | Rootless Podman (Docker compat), Distrobox, `podman-tui` |

---

## Fresh Install / Forking Guide

### 1. Replicate on an Apple Silicon Mac (Aurora Minimal or Desktop)

1. Install **Aurora Silicon NixOS** (Minimal profile is ideal).
2. Clone this repo (or your fork) into `~/nixos-config`:
   ```bash
   git clone <your-repo-url> ~/nixos-config
   cd ~/nixos-config
   ```
3. Copy your Mac's installer-generated `machine.nix` (contains disk UUIDs):
   ```bash
   cp /etc/nixos/machine.nix hosts/macbook-pro-m5/machine.nix
   ```
   *(For a Mac Mini / Mac Studio, copy `hosts/examples/aurora-mac-mini/` to `hosts/<your-host>/`, place `machine.nix` inside it, and register it with `mkAuroraHost` in `flake.nix`.)*
4. *(If forking)* Copy `users/example.nix` → `users/<your-username>.nix`, update the username & description, and set `users = [ "<your-username>" ];` in `flake.nix`.
5. *(Optional)* Choose your desktop inside `hosts/macbook-pro-m5/default.nix` (`my.desktop.cosmic.enable = true;` by default, or flip to `my.desktop.niriNoctalia.enable = true;` — switching later automatically cleans up the previous desktop's user configs on next login with zero leftover trace).
6. Stage and apply:
   ```bash
   git add -A
   sudo nixos-rebuild test --flake ~/nixos-config#macbook-pro-m5
   sudo nixos-rebuild switch --flake ~/nixos-config#macbook-pro-m5
   ```
7. Reboot once—your desktop theme, frosted glass, notch top bar, smart-hide dock, WindowRules, workspace assignments, native COSMIC portals, `Share ▸` context actions, GTK3 dark theme, browser policies, and Touch ID greeter all provision automatically. Run **`ujust onboard`** once for one-time logins (Touch ID, Tailscale, `gh`, `atuin`).

### 2. Adding a Standard Linux PC or Laptop (`x86_64-linux` / `aarch64-linux`)

1. Copy a starter template:
   ```bash
   cp -r hosts/examples/linux-desktop hosts/my-pc   # or linux-laptop
   cp /etc/nixos/hardware-configuration.nix hosts/my-pc/hardware-configuration.nix
   ```
2. Edit `hosts/my-pc/default.nix` to enable `my.desktop.cosmic.enable = true;` (or `my.desktop.niriNoctalia.enable = true;`) and toggle your desired `my.*` options.
3. Register it in `flake.nix` with `mkLinuxHost`, then `git add hosts/my-pc flake.nix && sudo nixos-rebuild switch --flake ~/nixos-config#my-pc`.

---

## Day-to-Day Workflow (`ujust`)

Global **`ujust`** runs from **any directory** (backed cleanly by `~/.config/just/justfile`, leaving `~/` spotless) and uses `nixos-elevate` to pick inline `sudo` in terminals or COSMIC's native frosted Touch ID Polkit dialog in GUI/non-TTY runners:

| Command | What It Does |
| :--- | :--- |
| `ujust test` | Test local edits without touching GRUB / Stage 2 |
| `ujust switch` | Build and permanently activate local edits |
| `ujust update` | Run `aurora-update` (on Macs) or flake update + switch (on PCs), plus `flatpak update` |
| `ujust rollback` | Roll back to the previous NixOS generation |
| `ujust onboard` | Interactive first-time machine setup (Touch ID, Tailscale, `gh`, `atuin`) |
| `ujust status` | One-screen health check (generation, services, Tailscale IP, power, lid mode, SSH agent) |
| `ujust displays` | List connected monitors, resolutions, refresh rates, scales, and VRR status |
| `ujust clean` | Prune old Nix generations (keeps last 5) + unused Flatpaks |
| `ujust diff` | Show `git status` and `git diff` in `~/nixos-config` |
| `ujust trust-ca <crt>` | Trust a local dev root CA (Caddy, `mkcert`) across Chrome, Antigravity, Firefox, `curl`, `k6`, Node & Go (zero `sudo`) |
| `ujust list-ca` | List trusted local dev root CAs (remove with `ujust untrust-ca <name>`) |
| `ujust boot-macos` | *(Aurora Macs only)* One-time boot into macOS on next restart |
| `ujust check-hw` | *(Aurora Macs only)* Check power profile, sleep mode, battery thresholds, and AVD VA-API |

---

## Keybindings & Touchpad Gestures (COSMIC)

Unified pure-Linux + Niri + COSMIC shortcut grammar — `Ctrl` is 100% native inside apps & terminals (`Ctrl+C/V/X/Z/W/T/F/L/S`), while `Super (⌘)` owns the Window Manager, Scrollable Strip, Scratchpad, Workspaces, Monitors & OS:

| Input | Action |
| :--- | :--- |
| Tap `Super` / `Super + Shift + Space` / `F4` | COSMIC Launcher (Spotlight) |
| `Super + Space` | App Library |
| ``Super + ` `` / `F3` | Workspaces Overview (Mission Control) |
| `Super + Return` | COSMIC Terminal |
| `Super + V` | Clipboard History Overlay |
| `Super + Q` | Close Window |
| `Super + F` / `Super + Shift + F` | Maximize Column (`1.0` toggle) / True Fullscreen |
| `Super + R` / `Super + Shift + R` | Cycle Column Width (`1/3 → 1/2 → 2/3`) / Interactive Resize Mode |
| `Super + -` / `=` | Shrink / Grow Column Width (±10%) |
| `Super + Shift + -` / `=` | Shrink / Grow Stacked Row Height (±10%) |
| `Super + E` | Center Focused Column in Viewport |
| `Super + [` / `]` | Consume / Expel Window into Left / Right Vertical Column |
| `Super + Y` / `Super + Shift + Y` | Toggle Workspace Tiling / Switch Current Workspace `Grid ↔ Scrolling` |
| `Super + Z` / `Super + Shift + Z` | Toggle / Cycle Global Scratchpad / Stash or Release Focused Window |
| `Super + M` / `Super + G` | Minimize / Toggle Window Floating |
| `Super + C` / `Super + P` | Stack Windows (Tabs) / Pin (Sticky) Window |
| `Super + WASD` / `HJKL` / `Arrows` | Focus column / window strictly within current workspace |
| `Super + Shift + WASD` / `HJKL` / `Arrows` | Move column / window within workspace |
| `Super + Tab` / `Super + Shift + Tab` | Cycle Next / Previous Workspace (loops cleanly) |
| `Super + ,` (`<`) / `Super + .` (`>`) | Previous / Next Workspace (`Shift` moves window, `Alt` sends silently) |
| `Super + Ctrl + W` / `S` | Previous / Next Workspace (`Shift` moves window) |
| `Super + 1..9` / `0` | Switch to Workspace `1..9` / Last (`Ctrl` moves window, `Alt` sends silently) |
| `Super + Alt + WASD` / `Arrows` | Focus adjacent monitor (`Shift+Alt` moves window, `Ctrl+Alt` migrates workspace) |
| `Super + Alt + -` / `=` | Screen Accessibility Zoom Out / In |
| `Super + Shift + 3` | Instant fullscreen screenshot → `~/Pictures/Screenshots` + copied to clipboard |
| `Super + Shift + 4` / `5` | Interactive COSMIC screenshot (region / window / screen) |
| `Super + Shift + 6` | Screen Recorder (`kooha`) |
| `Super + Ctrl + Q` / `Super + Escape` | Lock Screen (Touch ID unlock) |
| **3-Finger Swipe ↑ / ↓** | 1:1 Workspace Switch |
| **3-Finger Swipe ← / →** | 1:1 Scrollable Strip Glide (Scrolling mode) / Focus Window (Grid mode) |
| **4-Finger Swipe ↑ / ↓** | Open Mission Control Overview / Close Overview or Open Launcher |
| **4-Finger Swipe ← / →** | Window Switcher (`Alt + Tab`) |
