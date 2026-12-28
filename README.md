# NixOS Configuration — Pure-Wayland Zero-Qt Multi-Host Flake

A modular, multi-host, multi-user, multi-architecture NixOS flake designed for **Aurora Silicon NixOS** (Apple Silicon Macs, `aarch64-linux`) and standard Linux machines (`x86_64-linux` / `aarch64-linux`).

Built around a **zero-Qt, zero-GNOME-desktop, pure-Wayland** architecture with two cleanly selectable desktop environments per host:

1. **Native Pure-Rust COSMIC Desktop (`my.desktop.cosmic`, default on `macbook-pro-m5`)** — System76's COSMIC 1.12 (`cosmic-comp`, `cosmic-panel`, `cosmic-greeter`, `cosmic-files`, `cosmic-term`, `cosmic-settings`, `xdg-desktop-portal-cosmic`) enhanced with surgical upstream-style patches, an authentic Obsidian/Sapphire frosted-glass theme, and our native pure-Rust Vorssaint-inspired applet suite (**System Monitor**, **Aurora Control Center**, **Clipboard History**, **macOS Battery**).
2. **Niri + Noctalia v5 (`my.desktop.niriNoctalia`)** — Preserved modularly for hosts that prefer Niri's scrollable tiling + Noctalia shell.

No Home Manager, no external flake bloat, full Bazzite-style ergonomics (`ujust`, rootless Podman/Distrobox, declarative Flathub/Flatpak sync, native Steam/GameMode/Gamescope gaming).

---

## Highlights

- **Native Pure-Rust COSMIC Desktop (`my.desktop.cosmic`):**
  - **Compositor (`cosmic-comp` 1.12 + 5 surgical patches, auto-gated `< 1.13.0`):**
    - Backports upstream PR `#3215` deferred `TilingBlocker` attachment on `ack_configure`.
    - Fixes the 500 ms `TilingBlocker` ↔ `wl_surface.frame` deadlock so newly-mapped tiled windows open instantaneously without blinking.
    - Adds native hardware DRM 3×3 `CTM` color temperature support (`com.system76.CosmicComp/v1/color_temperature`) for zero-overhead True Tone & Night Light on Apple Silicon and standard KMS displays.
    - Adds native compositor 3- & 4-finger touchpad gestures (3-finger ↑/↓ 1:1 workspace glide, 3-finger ←/→ focus window, 4-finger ↑ Mission Control overview / ↓ Launcher & close overview / ←/→ Window Switcher) and keeps directional window focus strictly within the current workspace (no accidental workspace spillover).
  - **Native Pure-Rust Applets (`pkgs/cosmic-applet-aurora`):**
    - **`cosmic-applet-sysmon` (Top-Left):** Vorssaint / iStat Menus-inspired telemetry strip with crisp tinted vector icons, live GPU Canvas mini CPU sparkline, RAM fill bar, compact 2-line stacked `↓ / ↑` network rates, plus a frosted popover with smooth GPU area charts (CPU, RAM, Power), Apple Silicon M5 SMC sensors (SoC die/GPU/NVMe temps, watts, fan RPM, battery health & cycles), Top Processes, and customizable Bar Style (*Graphs* / *Icons* / *Text*).
    - **`cosmic-applet-aurora` (Top-Right Control Center):** Frosted macOS Sequoia-style cards for **System** (Auto-Brightness + lux, True Tone + room Kelvin, hardware CTM Night Light + warmth slider, **ProMotion / Refresh Rate** `120 Hz VRR` / `120 Hz` / `60 Hz`, 80%/100% Battery Charge Limit, 3-mode Lid & Sleep Guard, Boot macOS Next) and **Connect** (Tailscale + IP, AirPlay Receiver, Syncthing + UI, LAN Mouse, LocalSend, Valent, Android Mirror, Bitwarden + SSH Agent). Includes an event-driven PipeWire privacy monitor (`pw-dump -m`, 0% idle CPU) that defers Camera/Mic dots to Aurora's unforgeable kernel `capture_privacy` notch indicator on Apple Silicon while showing Screen Share/Recording + exact `"In Use"` app names (and all 3 dots automatically on standard Linux hosts).
    - **`cosmic-applet-clipboard` (Top-Right Clipboard History):** Event-driven (`wl-paste --watch`, 0% idle CPU) frosted clipboard history (`Super + V` overlay + top-bar menu) with search, pinning, 0600 local persistence, and automatic password-manager exclusion (`x-kde-passwordManagerHint` / Bitwarden).
    - **`cosmic-applet-battery` (Top-Right macOS Battery):** Native GPU-Canvas macOS Sequoia-style rounded battery capsule with bold percentage numerals rendered **inside** the battery body (proportional fill, green + lightning bolt when charging, amber in Power Saver mode, coral red at `≤ 20%`, scaling across `XS`–`XL` and Dark/Light themes) plus a frosted popover with live ETA, Watts, health/cycles, Power Mode pills, and Display/Keyboard Brightness sliders.
  - **COSMIC Files (`cosmic-files` + `0001-context-actions-submenu.patch`):** Adds native `submenu` (`menu::Item::Folder`) support to declarative `context_actions` so right-clicking files or folders shows one clean **`Share ▸`** submenu (**LocalSend** native files & folders, **Taildrop** files + auto-zipped folders, **Valent** files) alongside `Open in Zed` and `Open in Antigravity` (keeping native `Shift+Right-Click` / `Ctrl+Shift+C` for `Copy path`).
  - **Unified Obsidian + Sapphire Theme & Frosted Glass:** Authentic `cosmic-theme` v2 dark theme (`#111114` Obsidian + `#8ab4f8` Sapphire Blue + `Compact` density + GPU `frosted_panel` / `frosted_applets` / `frosted_system_interface` + `1px` active outline), `adw-gtk3-dark` so GTK3/Electron/Flutter apps (LocalSend, Bitwarden, Antigravity menus) match seamlessly, declarative floating window rules for compact utility/PiP windows, Touch ID login/lockscreen (`cosmic-greeter` + `X11_BASE_RULES_XML`), and macOS screenshot/recording shortcuts (`Super+Shift+3/4/5/6/S`).
- **Passkeys, Chrome, Git SSH Signing & Continuity:** Official **Google Chrome** (`aarch64-linux` + `x86_64-linux` native Wayland HiDPI, VA-API, 2-finger macOS swipe, Bluetooth caBLE QR passkeys), **Bitwarden** (Desktop Touch ID/Polkit unlock + SSH Agent `IdentityAgent` + `rbw` + auto-installed Firefox & Chrome extensions), Secure Enclave Touch ID FIDO2 (`aurora.fido`), multi-user declarative Git SSH commit signing (`my.userGit.<user>`) + `gnupg`/`pinentry-gnome3`, **LocalSend**, **Valent**, **Tailscale** (+ folder-capable **Taildrop**), **Syncthing**, **lan-mouse**, **UxPlay** (AirPlay 2), **scrcpy**, **usbmuxd/ifuse/gvfs** (USB-C iPhone files), **rclone**, and a pure-Rust modern shell (**starship**, **atuin**, **zoxide**, **fzf**, **rg**, **fd**, **eza**, **bat**, **mosh**).
- **Truly Modular Across Macs & Linux PCs:**
  - **Aurora Silicon Macs:** Preserves `sudo aurora-update`, GRUB/Stage 2 trial updates, binary caches, Apple Silicon kernel, Mesa/Vulkan, AVD VA-API, `speakerguardd-v2`, Touch ID/SEP, and `aurora-flatpak-gl`.
  - **Standard Linux (`x86_64-linux` / `aarch64-linux`):** `modules/core/workstation.nix` automatically wires PipeWire, NetworkManager, Bluetooth, `hardware.graphics`, Firefox, `power-profiles-daemon`, `zramSwap`, `printing`, `udisks2`, and `fwupd` with `lib.mkDefault`.
  - **Background Build Ergonomics:** `nix-daemon` runs with `batch` CPU scheduling, `Nice = 15`, and `idle` I/O class so full-throttle local builds never stutter audio or desktop animations.

---

## Repository Structure

```text
nixos-config/
├── flake.nix                      # Entry point with mkAuroraHost & mkLinuxHost helpers
├── flake.lock                     # Single pinned lockfile (Aurora + nixpkgs)
├── hosts/
│   ├── macbook-pro-m5/            # 14-inch MacBook Pro M5 (Mac17,2 / J704) — Native COSMIC
│   │   ├── machine.nix            # Hardware UUIDs from Aurora installer
│   │   ├── default.nix            # Feature toggles (my.*)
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
│   ├── cosmic-comp/               # PR #3215 blocker fix, frame unblock, hardware DRM CTM, gestures & strict focus
│   ├── cosmic-files/              # Declarative `submenu` (Share >) support for context_actions
│   └── cosmic-osd/                # Polkit PAM prompt gating + live Touch ID message rendering (#172)
├── modules/
│   ├── options.nix                # Central `my.*` option declarations
│   ├── core/
│   │   ├── common.nix             # Base CLI, fonts, journald, nix-daemon sched, logind, nh, ujust
│   │   ├── workstation.nix        # Cross-platform desktop plumbing (PipeWire, NM, BT, Firefox, zram)
│   │   ├── aurora.nix             # Aurora minimal profile, charge-limit polkit, Touch ID FIDO2, SoC temp
│   │   ├── aurora-ambient.nix     # Zero-fork Apple Silicon True Tone (hardware CTM for COSMIC & Niri)
│   │   └── flatpak.nix            # Declarative Flathub remote + Flatpak app sync
│   ├── desktop/
│   │   ├── cosmic.nix             # Native COSMIC 1.12, notch panel, dock, theme, dconf, WindowRules, Share >
│   │   ├── niri-noctalia.nix      # Alternative self-contained Niri + Noctalia v5 desktop
│   │   ├── noctalia-config.nix    # Composable Noctalia TOML generator
│   │   └── switch-cleanup.nix     # Zero-trace user profile cleanup when switching COSMIC <-> Niri+Noctalia
│   └── profiles/
│       ├── chrome.nix             # Official Google Chrome (Wayland HiDPI, VA-API, caBLE)
│       ├── passkeys.nix           # FIDO2 udev + Bitwarden Desktop/CLI + SSH IdentityAgent + extensions
│       ├── continuity.nix         # LocalSend, Valent, Tailscale + folder Taildrop, Syncthing, lan-mouse, UxPlay, scrcpy
│       ├── shell.nix              # starship, atuin, zoxide, fzf, rg, fd, eza, bat, mosh
│       ├── dev.nix                # Zed, mise + nix-ld, direnv, gh, lazygit, delta, gnupg, userGit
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
    └── xdg/                       # Launcher cleanup helpers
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
| `my.desktop.cosmic.enable` | `bool` (`false`) | Native pure-Rust COSMIC 1.12, `cosmic-greeter` Touch ID, `adw-gtk3-dark`, patches & applets |
| `my.desktop.cosmic.notchPanel` | `bool` (`false`) | Notch-split top panel (empty center for MacBook camera notch; clock on right wing) |
| `my.desktop.niriNoctalia.enable` | `bool` (`false`) | Alternative Niri + Noctalia v5 desktop (mutually exclusive with `my.desktop.cosmic`) |
| `my.ambientDisplay.enable` | `bool` (`false`) | Zero-fork Apple Silicon True Tone (hardware DRM `CTM`; brightness handled by `aurora-display-light`) |
| `my.browsers.chrome.enable` | `bool` (`false`) | Official Google Chrome (native Wayland HiDPI, VA-API, 2-finger swipe, caBLE passkeys) |
| `my.passkeys.enable` / `.bitwarden.*` | `bool` (`false`) | FIDO2 udev + Bitwarden Desktop (autostart, Touch ID/SSH agent, `SSH_AUTH_SOCK`), `rbw`, extensions |
| `my.continuity.enable` *(+ 9 sub-toggles)* | `bool` (`false`) | LocalSend, Valent, Tailscale (+ folder Taildrop), Syncthing, `lan-mouse`, UxPlay, `scrcpy`, iOS USB, `rclone` |
| `my.shell.modern.enable` | `bool` (`false`) | `starship`, `atuin`, `zoxide`, `fzf`, `ripgrep`, `fd`, `eza`, `bat`, `mosh`, `onefetch`, `dysk`, `dust` |
| `my.dev.enable` *(+ `.zed`, `.mise`, `.tools`, `.gpg`)* | `bool` (`false`) | **Zed**, **`mise`** + `nix-ld` + `nix-direnv`, `gh`, `lazygit`, `delta`, `nixd`, `nixfmt`, `gnupg` |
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
7. Reboot once—your desktop theme, frosted glass, notch top bar, smart-hide dock, WindowRules, `Share ▸` context actions, GTK3 dark theme, browser policies, and Touch ID greeter all provision automatically. Run **`ujust onboard`** once for one-time logins (Touch ID, Tailscale, `gh`, `atuin`).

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

Global **`ujust`** runs from **any directory** (backed cleanly by `~/.config/just/justfile`, leaving `~/` spotless):

| Command | What It Does |
| :--- | :--- |
| `ujust test` | Test local edits without touching GRUB / Stage 2 |
| `ujust switch` | Build and permanently activate local edits |
| `ujust update` | Run `sudo aurora-update` (on Macs) or flake update + switch (on PCs), plus `flatpak update` |
| `ujust rollback` | Roll back to the previous NixOS generation |
| `ujust onboard` | Interactive first-time machine setup (Touch ID, Tailscale, `gh`, `atuin`) |
| `ujust status` | One-screen health check (generation, services, Tailscale IP, power, lid mode, SSH agent) |
| `ujust displays` | List connected monitors, resolutions, refresh rates, scales, and VRR status |
| `ujust clean` | Prune old Nix generations (keeps last 5 / 7 days) + unused Flatpaks |
| `ujust diff` | Show `git status` and `git diff` in `~/nixos-config` |
| `ujust boot-macos` | *(Aurora Macs only)* One-time boot into macOS on next restart |
| `ujust check-hw` | *(Aurora Macs only)* Check power profile, sleep mode, battery thresholds, and AVD VA-API |

---

## Custom Keybindings (COSMIC)

In addition to COSMIC's built-in shortcuts (`Super` Launcher, `Super+1..9` switch workspace, `Super+T` Terminal, `Super+F` Files, `Super+Q` close, `Super+G` float, `Super+Y` toggle tiling):

| Shortcut | Action |
| :--- | :--- |
| `Super + Shift + 3` | Instant fullscreen screenshot → `~/Pictures/Screenshots` + copied to clipboard |
| `Super + Shift + 4` / `5` / `S` | Interactive COSMIC screenshot (region / window / screen) |
| `Super + Shift + 6` | Screen Recorder (`kooha`) |
| `Super + Shift + L` | Lock Screen (Touch ID unlock; alongside `Super + Escape`) |
| `Super + V` | Toggle Clipboard History (`cosmic-applet-clipboard --toggle`) |
| `F4` (`XF86Search`) | Spotlight-style COSMIC Launcher |
| `Super + Ctrl + 1..9` | Move focused window to Workspace `1..9` |
