# Native Pure-Rust COSMIC Desktop Environment (Zero Qt, Zero GNOME Desktop).
# Enables System76's official COSMIC session (cosmic-comp, cosmic-panel, cosmic-settings,
# cosmic-greeter, cosmic-applets, cosmic-launcher, cosmic-osd, cosmic-notifications,
# xdg-desktop-portal-cosmic) with Apple Silicon M5 Touch ID PAM, cached UI packages,
# Aurora trackpad libinput for cosmic-comp, and declarative COSMIC Files context actions.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.my.desktop.cosmic;
  cont = config.my.continuity;

  # Auto-derive pinned dock apps from enabled profiles (matching Noctalia's dock list).
  dockFavorites =
    lib.optional config.programs.firefox.enable "firefox"
    ++ lib.optional config.my.browsers.chrome.enable "google-chrome"
    ++ lib.optional config.my.antigravity.enable "antigravity-hub"
    ++ lib.optional config.my.dev.zed.enable "dev.zed.Zed"
    ++ [
      "com.system76.CosmicTerm"
      "com.system76.CosmicFiles"
      "com.system76.CosmicStore"
    ]
    ++ lib.optional config.my.gaming.enable "steam";

  dockFavoritesRon = pkgs.writeText "cosmic-dock-favorites" (
    "[\n" + lib.concatMapStrings (id: "    \"${id}\",\n") dockFavorites + "]\n"
  );

  # Notch-aware top panel + smart-hide floating bottom dock seeds (writable `C` copies).
  # Including `com.system76.CosmicPanel/v1/entries` prevents cosmic-panel's first-run
  # initializer from overwriting custom Panel/Dock files on a brand-new install.
  mkSeedRules =
    targetDir: files:
    [ "d ${targetDir} 0755 - - -" ]
    ++ lib.mapAttrsToList (
      name: content:
      "C ${targetDir}/${name} 0644 - - - ${pkgs.writeText "cosmic-seed-${name}" (content + "\n")}"
    ) files;

  panelEntriesRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicPanel/v1" {
    entries = ''
      [
          "Panel",
          "Dock",
      ]'';
  };

  panelCommonDefaults = {
    anchor_gap = "false";
    autohide_behavior = ''
      (
          wait_time: 1000,
          transition_time: 200,
          handle_size: 4,
          unhide_delay: 200,
      )'';
    autohover_delay_ms = "Some(500)";
    background = "ThemeDefault";
    border_radius_override = "None";
    border_width = "0.0";
    keep_style_on_maximize = "false";
    keyboard_interactivity = "OnDemand";
    layer = "Top";
    margin = "0";
    opacity = "1.0";
    output = "All";
    padding_overlap = "0.5";
    padding_override = "None";
    size_center = "None";
    size_wings = "None";
    spacing = "0";
  };

  panelSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicPanel.Panel/v1" (
    panelCommonDefaults
    // {
      anchor = "Top";
      autohide = "Never";
      exclusive_zone = "true";
      expand_to_edges = "true";
      name = ''"Panel"'';
      opacity = "0.92";
      size = if cfg.notchPanel then "S" else "XS";
      size_wings = if cfg.notchPanel then "Some((Some(XS), Some(XS)))" else "None";
      padding_override = if cfg.notchPanel then "Some(4)" else "None";
      plugins_center =
        if cfg.notchPanel then "Some([])" else ''Some(["com.system76.CosmicAppletTime"])'';
      plugins_wings =
        if cfg.notchPanel then
          ''
            Some((
                [
                    "com.system76.CosmicAppletWorkspaces",
                    "io.github.aurora.SysMonApplet",
                ],
                [
                    "io.github.aurora.ClipboardApplet",
                    "io.github.aurora.ControlCenterApplet",
                    "com.system76.CosmicAppletStatusArea",
                    "com.system76.CosmicAppletTiling",
                    "com.system76.CosmicAppletAudio",
                    "com.system76.CosmicAppletBluetooth",
                    "com.system76.CosmicAppletNetwork",
                    "io.github.aurora.BatteryApplet",
                    "com.system76.CosmicAppletNotifications",
                    "com.system76.CosmicAppletTime",
                    "com.system76.CosmicAppletPower",
                ],
            ))''
        else
          ''
            Some((
                [
                    "com.system76.CosmicAppletWorkspaces",
                    "io.github.aurora.SysMonApplet",
                ],
                [
                    "io.github.aurora.ClipboardApplet",
                    "io.github.aurora.ControlCenterApplet",
                    "com.system76.CosmicAppletStatusArea",
                    "com.system76.CosmicAppletTiling",
                    "com.system76.CosmicAppletAudio",
                    "com.system76.CosmicAppletBluetooth",
                    "com.system76.CosmicAppletNetwork",
                    "io.github.aurora.BatteryApplet",
                    "com.system76.CosmicAppletNotifications",
                    "com.system76.CosmicAppletPower",
                ],
            ))'';
    }
  );

  dockSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicPanel.Dock/v1" (
    panelCommonDefaults
    // {
      anchor = "Bottom";
      anchor_gap = "true";
      autohide = "OnOverlap";
      exclusive_zone = "false";
      expand_to_edges = "false";
      margin = "6";
      name = ''"Dock"'';
      opacity = "0.90";
      size = "M";
      plugins_center = ''
        Some([
            "com.system76.CosmicPanelAppButton",
            "com.system76.CosmicAppList",
            "com.system76.CosmicAppletMinimize",
        ])'';
      plugins_wings = "None";
    }
  );

  backgroundSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicBackground.Dark/v1" {
    same-on-all = "true";
    all = ''
      (
          output: "all",
          source: Path("/run/current-system/sw/share/backgrounds/aurora/obsidian.jpg"),
          filter_by_theme: false,
          rotation_frequency: 900,
          transition_duration: 500,
      )'';
  };

  # macOS screenshot/screen-recording ergonomics (Super+Shift+3/4/5/6/S) + Super+Ctrl+1..9
  # window-to-workspace movement (matching Niri muscle memory) + Apple F4 Spotlight launcher.
  shortcutsSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1" {
    custom = ''
      {
          (modifiers: [Super, Shift], key: "3"): Spawn("cosmic-screenshot-fullscreen"),
          (modifiers: [Super, Shift], key: "4"): System(Screenshot),
          (modifiers: [Super, Shift], key: "5"): System(Screenshot),
          (modifiers: [Super, Shift], key: "6"): Spawn("kooha"),
          (modifiers: [Super, Shift], key: "s"): System(Screenshot),
          (modifiers: [Super, Shift], key: "l"): System(LockScreen),
          (modifiers: [Super], key: "v"): Spawn("cosmic-applet-clipboard --toggle"),
          (modifiers: [], key: "XF86Search"): System(Launcher),
          (modifiers: [Super, Ctrl], key: "1"): MoveToWorkspace(1),
          (modifiers: [Super, Ctrl], key: "2"): MoveToWorkspace(2),
          (modifiers: [Super, Ctrl], key: "3"): MoveToWorkspace(3),
          (modifiers: [Super, Ctrl], key: "4"): MoveToWorkspace(4),
          (modifiers: [Super, Ctrl], key: "5"): MoveToWorkspace(5),
          (modifiers: [Super, Ctrl], key: "6"): MoveToWorkspace(6),
          (modifiers: [Super, Ctrl], key: "7"): MoveToWorkspace(7),
          (modifiers: [Super, Ctrl], key: "8"): MoveToWorkspace(8),
          (modifiers: [Super, Ctrl], key: "9"): MoveToWorkspace(9),
      }'';
  };

  # Float compact utility/dialog windows so they open centered cleanly instead of stretching
  # into half-screen tiles (matching our Niri floating ergonomics).
  windowRulesSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicSettings.WindowRules/v1" {
    tiling_exception_custom = ''
      [
          (appid: "^(org\\.localsend\\.)?localsend_app$", title: ".*", enabled: true),
          (appid: "^io\\.github\\.seadve\\.Kooha$", title: ".*", enabled: true),
          (appid: "^ca\\.andyholmes\\.Valent$", title: ".*", enabled: true),
          (appid: "^scrcpy$", title: ".*", enabled: true),
          (appid: "^com\\.github\\.tchx84\\.Flatseal$", title: ".*", enabled: true),
          (appid: "^de\\.feschber\\.LanMouse$", title: ".*", enabled: true),
          (appid: "^(steam|Steam)$", title: "^(Friends List|Steam Settings|Special Offers|Sign in to Steam|Properties|Screenshot Manager|Game Recording|Add Non-Steam Game|.*Guard.*)$", enabled: true),
          (appid: ".*", title: "^Picture-in-Picture$", enabled: true),
      ]'';
  };

  # Ensure GTK3 / Electron / Flutter apps (LocalSend, Bitwarden, Antigravity menus) inherit
  # adw-gtk3-dark so COSMIC's `apply_theme_global` CSS variables theme them seamlessly in dark mode.
  gtk3SettingsSeed = pkgs.writeText "cosmic-gtk3-settings.ini" ''
    [Settings]
    gtk-theme-name=adw-gtk3-dark
    gtk-icon-theme-name=Cosmic
    gtk-font-name=Adwaita Sans 10
    gtk-application-prefer-dark-theme=1
  '';

  gtk4SettingsSeed = pkgs.writeText "cosmic-gtk4-settings.ini" ''
    [Settings]
    gtk-icon-theme-name=Cosmic
    gtk-font-name=Adwaita Sans 10
    gtk-application-prefer-dark-theme=1
  '';

  # Fullscreen screenshot helper for Super+Shift+3: saves to ~/Pictures/Screenshots AND
  # copies the PNG straight to the Wayland clipboard (matching macOS/Niri ergonomics).
  fullscreenShotScript = pkgs.writeShellApplication {
    name = "cosmic-screenshot-fullscreen";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.cosmic-screenshot
      pkgs.libnotify
      pkgs.wl-clipboard
    ];
    text = ''
      dir="$HOME/Pictures/Screenshots"
      mkdir -p "$dir"
      path="$(cosmic-screenshot --interactive=false --notify=false --save-dir "$dir")"
      if [ -n "$path" ] && [ -f "$path" ]; then
        wl-copy --type image/png < "$path" >/dev/null 2>&1 || true
        notify-send -e -t 3000 -i com.system76.CosmicScreenshot "Screenshot Saved & Copied" "$path" >/dev/null 2>&1 || true
      fi
    '';
  };

  # Event-driven 3-mode laptop lid & sleep guard (zero-fork pure Bash + systemd-inhibit):
  #   ~/.local/state/aurora-controls/lid_mode:
  #     "suspend"   -> normal logind lid & idle suspend (no inhibitor)
  #     "awake"     -> inhibit idle + sleep + lid-close (Caffeine / Keep Awake)
  #     "clamshell" -> inhibit lid-close + sleep (stay awake with lid closed)
  auroraLidGuard = pkgs.writeShellApplication {
    name = "aurora-lid-guard";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.systemd
    ];
    text = ''
      state_dir="''${XDG_STATE_HOME:-$HOME/.local/state}/aurora-controls"
      mkdir -p "$state_dir"
      mode_file="$state_dir/lid_mode"

      wake_fifo="''${XDG_RUNTIME_DIR:-/tmp}/aurora-lid-guard.wake"
      rm -f "$wake_fifo"
      mkfifo -m 600 "$wake_fifo"
      exec 3<>"$wake_fifo"

      inhibitor_pid=""
      current_mode=""

      stop_inhibitor() {
        if [ -n "$inhibitor_pid" ] && kill -0 "$inhibitor_pid" 2>/dev/null; then
          kill "$inhibitor_pid" 2>/dev/null || true
          wait "$inhibitor_pid" 2>/dev/null || true
        fi
        inhibitor_pid=""
      }

      trap 'stop_inhibitor; exec 3>&-; rm -f "$wake_fifo"' EXIT INT TERM

      apply_mode() {
        local want="suspend" raw=""
        if [ -r "$mode_file" ]; then
          IFS= read -r raw < "$mode_file" || true
          raw="''${raw//[[:space:]]/}"
          case "$raw" in
            awake|caffeine)   want="awake" ;;
            clamshell|ignore) want="clamshell" ;;
            *)                want="suspend" ;;
          esac
        fi

        if [ "$want" = "$current_mode" ]; then
          if [ "$want" = "suspend" ] || { [ -n "$inhibitor_pid" ] && kill -0 "$inhibitor_pid" 2>/dev/null; }; then
            return
          fi
        fi

        stop_inhibitor
        current_mode="$want"

        case "$want" in
          awake)
            systemd-inhibit \
              --what=idle:sleep:handle-lid-switch \
              --who="Aurora Control Center" \
              --why="Keep Awake mode enabled" \
              sleep infinity &
            inhibitor_pid="$!"
            ;;
          clamshell)
            systemd-inhibit \
              --what=handle-lid-switch:sleep \
              --who="Aurora Control Center" \
              --why="Clamshell lid-closed mode enabled" \
              sleep infinity &
            inhibitor_pid="$!"
            ;;
        esac
      }

      while true; do
        apply_mode
        # Sleep inside Bash with zero forks; wakes immediately when applet writes wake_fifo.
        IFS= read -r -t 30 -u 3 || true
      done
    '';
  };

  # Compact density, global GTK theme sync, and minimalist macOS-style window headers.
  tkSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicTk/v1" {
    interface_density = "Compact";
    header_size = "Compact";
    show_minimize = "false";
    show_maximize = "false";
    apply_theme_global = "true";
  };

  themeModeSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicTheme.Mode/v1" {
    is_dark = "true";
  };

  # Seed authentic cosmic-theme v2 Obsidian Dark + Sapphire Blue + Compact + GPU Frosted Glass
  # (generated by cosmic-theme's ThemeBuilder so all widgets, buttons, and blur layers match).
  mkDirSeedRules =
    targetDir: srcDir:
    [ "d ${targetDir} 0755 - - -" ]
    ++ lib.mapAttrsToList (
      name: _: "C ${targetDir}/${name} 0644 - - - ${srcDir}/${name}"
    ) (lib.filterAttrs (_: type: type == "regular") (builtins.readDir srcDir));

  themeDarkSeedRules =
    mkDirSeedRules "%h/.config/cosmic/com.system76.CosmicTheme.Dark/v2"
      ../../dotfiles/cosmic/theme-dark/com.system76.CosmicTheme.Dark/v2
    ++ mkDirSeedRules "%h/.config/cosmic/com.system76.CosmicTheme.Dark.Builder/v2"
      ../../dotfiles/cosmic/theme-dark/com.system76.CosmicTheme.Dark.Builder/v2;

  filesTabSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicFiles/v1" {
    tab = ''
      (
          folders_first: true,
          icon_sizes: (
              list: 75,
              grid: 85,
          ),
          show_hidden: false,
          single_click: false,
          view: List,
      )'';
  };

  termSeedRules = [
    "d %h/.config/cosmic/com.system76.CosmicTerm/v1 0755 - - -"
    "C %h/.config/cosmic/com.system76.CosmicTerm/v1/color_schemes_dark 0644 - - - ${../../dotfiles/cosmic/term-color-schemes-dark}"
    "C %h/.config/cosmic/com.system76.CosmicTerm/v1/show_headerbar 0644 - - - ${../../dotfiles/cosmic/term-show-headerbar}"
    "C %h/.config/cosmic/com.system76.CosmicTerm/v1/syntax_theme_dark 0644 - - - ${../../dotfiles/cosmic/term-syntax-theme-obsidian}"
    "C %h/.config/cosmic/com.system76.CosmicTerm/v1/font_name 0644 - - - ${../../dotfiles/cosmic/term-font-name}"
    "C %h/.config/cosmic/com.system76.CosmicTerm/v1/font_size 0644 - - - ${../../dotfiles/cosmic/term-font-size}"
    "C %h/.config/cosmic/com.system76.CosmicTerm/v1/tab_new_inherit_working_directory 0644 - - - ${../../dotfiles/cosmic/term-inherit-cwd}"
  ];

  # Share our curated dark Obsidian/Titanium wallpapers cleanly under /run/current-system/sw/share/backgrounds
  # so they appear natively inside COSMIC Settings -> Wallpaper and work for any username.
  auroraWallpapers = pkgs.runCommandLocal "aurora-cosmic-wallpapers" { } ''
    mkdir -p $out/share/backgrounds/aurora
    cp ${../../dotfiles/wallpapers/obsidian.jpg} $out/share/backgrounds/aurora/obsidian.jpg
    cp ${../../dotfiles/wallpapers/sapphire-silk.jpg} $out/share/backgrounds/aurora/sapphire-silk.jpg
    cp ${../../dotfiles/wallpapers/midnight-titanium.jpg} $out/share/backgrounds/aurora/midnight-titanium.jpg
  '';

  mkContextAction =
    {
      name,
      selection,
      command,
      submenu ? null,
      confirm ? false,
    }:
    ''
      (
          name: "${name}",
          ${lib.optionalString (submenu != null) ''submenu: Some("${submenu}"),''}
          confirm: ${if confirm then "true" else "false"},
          selection: ${selection},
          steps: [
              "${command}",
          ],
      ),
    '';

  # Clean Finder-style right-click actions: Share submenu groups LocalSend (files & folders),
  # Taildrop (files directly, folders auto-zipped), and Valent (files) cleanly without menu bloat.
  # Native `Copy path` (Ctrl+Shift+C / Shift+Right-Click) is already built into COSMIC Files 1.12.
  cosmicContextActions = pkgs.writeText "cosmic-files-context-actions" (
    "[\n"
    + lib.concatStrings (
      lib.optional cont.localsend.enable (mkContextAction {
        name = "LocalSend";
        submenu = "Share";
        selection = "Any";
        command = "localsend_app %F";
      })
      ++ lib.optional cont.valent.enable (mkContextAction {
        name = "Valent (Phone)";
        submenu = "Share";
        selection = "Files";
        command = "valent %U";
      })
      ++ lib.optional cont.tailscale.enable (mkContextAction {
        name = "Taildrop";
        submenu = "Share";
        selection = "Any";
        command = "taildrop-send %F";
      })
      ++ lib.optional config.my.dev.zed.enable (mkContextAction {
        name = "Open in Zed";
        selection = "Any";
        command = "zeditor %F";
      })
      ++ lib.optional config.my.antigravity.enable (mkContextAction {
        name = "Open in Antigravity";
        selection = "Any";
        command = "antigravity %F";
      })
    )
    + "]\n"
  );

  mpvConfig = pkgs.writeText "mpv.conf" (
    if config.my.isAurora then
      ''
        # Apple Silicon AVD hardware video decode via libva-v4l2-request-avd
        hwdec=vaapi
        vo=gpu-next
        gpu-context=wayland
      ''
    else
      ''
        hwdec=auto-safe
        vo=gpu-next
        gpu-context=wayland
      ''
  );

  mimeappsCosmic = pkgs.writeText "mimeapps-cosmic.list" ''
    [Default Applications]
    # Web & HTML
    x-scheme-handler/http=firefox.desktop
    x-scheme-handler/https=firefox.desktop
    x-scheme-handler/about=firefox.desktop
    x-scheme-handler/unknown=firefox.desktop
    text/html=firefox.desktop
    application/xhtml+xml=firefox.desktop

    # Documents & PDF (native COSMIC Reader / Firefox fallback)
    application/pdf=com.system76.CosmicReader.desktop;firefox.desktop

    # Folders
    inode/directory=com.system76.CosmicFiles.desktop

    # Text & Code
    text/plain=com.system76.CosmicEdit.desktop
    text/markdown=com.system76.CosmicEdit.desktop
    application/json=com.system76.CosmicEdit.desktop
    application/toml=com.system76.CosmicEdit.desktop
    application/xml=com.system76.CosmicEdit.desktop
    text/x-shellscript=com.system76.CosmicEdit.desktop
    text/x-nix=com.system76.CosmicEdit.desktop

    # Images (native COSMIC Viewer)
    image/png=com.system76.CosmicViewer.desktop
    image/jpeg=com.system76.CosmicViewer.desktop
    image/webp=com.system76.CosmicViewer.desktop
    image/gif=com.system76.CosmicViewer.desktop
    image/svg+xml=com.system76.CosmicViewer.desktop
    image/avif=com.system76.CosmicViewer.desktop
    image/bmp=com.system76.CosmicViewer.desktop
    image/tiff=com.system76.CosmicViewer.desktop

    # Video & Audio (native Wayland mpv with AVD hardware decode)
    video/mp4=mpv.desktop
    video/x-matroska=mpv.desktop
    video/webm=mpv.desktop
    video/quicktime=mpv.desktop
    video/x-msvideo=mpv.desktop
    video/ogg=mpv.desktop
    audio/mpeg=mpv.desktop
    audio/flac=mpv.desktop
    audio/ogg=mpv.desktop
    audio/mp4=mpv.desktop
    audio/wav=mpv.desktop
    audio/opus=mpv.desktop
  '';
in
{
  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = !config.my.desktop.niriNoctalia.enable;
        message = "Enable either my.desktop.cosmic or my.desktop.niriNoctalia (not both at once, since both manage greetd).";
      }
    ];

    # 1. On Aurora Apple Silicon hosts, pull COSMIC's Rust/Iced UI components from the exact
    #    same pinned nixpkgs without Aurora's Mesa/PipeWire overlay so they fetch 100% pre-built
    #    from cache.nixos.org (loading Aurora's /run/opengl-driver at runtime).
    #    Intentionally leave `cosmic-comp` on Aurora's `pkgs` so the compositor builds with
    #    Aurora's Apple Magic Trackpad `libinput` patch series.
    # 2. Apply surgical cosmic-comp 1.12.x tiling fixes (upstream PR #3215 deferred TilingBlocker
    #    + unblocking wl_surface.frame callbacks for newly-mapped tiled windows waiting in a
    #    pending TilingBlocker so they open smoothly instead of stalling for the 500ms timeout).
    nixpkgs.overlays =
      lib.optional config.my.isAurora (
        _final: prev:
        let
          basePkgs = import prev.path {
            system = prev.stdenv.hostPlatform.system;
          };
        in
        {
          inherit (basePkgs)
            cosmic-app-library
            cosmic-applets
            cosmic-bg
            cosmic-edit
            cosmic-files
            cosmic-greeter
            cosmic-idle
            cosmic-launcher
            cosmic-monitor
            cosmic-notifications
            cosmic-osd
            cosmic-osk
            cosmic-panel
            cosmic-player
            cosmic-randr
            cosmic-reader
            cosmic-screenshot
            cosmic-session
            cosmic-settings
            cosmic-settings-daemon
            cosmic-store
            cosmic-term
            cosmic-theme-bundles
            cosmic-viewer
            cosmic-workspaces-epoch
            xdg-desktop-portal-cosmic
            ;
        }
      )
      ++ [
        (
          _final: prev: {
            cosmic-applet-aurora =
              let
                appletPkgs =
                  if config.my.isAurora then
                    import prev.path { system = prev.stdenv.hostPlatform.system; }
                  else
                    prev;
              in
              appletPkgs.callPackage ../../pkgs/cosmic-applet-aurora/package.nix { };
            cosmic-files =
              if lib.versionOlder prev.cosmic-files.version "1.13.0" then
                prev.cosmic-files.overrideAttrs (old: {
                  patches = (old.patches or [ ]) ++ [
                    ../../patches/cosmic-files/0001-context-actions-submenu.patch
                  ];
                })
              else
                prev.cosmic-files;
            cosmic-comp =
              if lib.versionOlder prev.cosmic-comp.version "1.13.0" then
                prev.cosmic-comp.overrideAttrs (old: {
                  patches = (old.patches or [ ]) ++ [
                    ../../patches/cosmic-comp/0001-tiling-attach-blockers-from-ack-configure.patch
                    ../../patches/cosmic-comp/0002-tiling-send-frames-to-pending-blocked-surfaces.patch
                    ../../patches/cosmic-comp/0003-kms-hardware-color-temperature.patch
                  ];
                })
              else
                prev.cosmic-comp;
          }
        )
      ];

    # --- Native COSMIC Desktop & Greeter (Pure Rust/Iced, Wayland-native) ---
    services.desktopManager.cosmic.enable = true;
    services.displayManager.cosmic-greeter.enable = true;

    # Declarative system dconf dark-theme defaults so Electron, Flutter, GTK3, and portal-aware
    # apps start in Obsidian dark mode on very first boot of any fresh machine.
    programs.dconf = {
      enable = true;
      profiles.user.databases = [
        {
          settings."org/gnome/desktop/interface" = {
            color-scheme = "prefer-dark";
            gtk-theme = "adw-gtk3-dark";
          };
        }
      ];
    };

    # Keep the closure 100% Zero Qt, Zero screen-reader bloat, and let Aurora manage M5
    # Apple Silicon P/E-core scheduling, unified GPU, and SMC power natively.
    qt.enable = lib.mkForce false;
    services.orca.enable = lib.mkForce false;
    services.system76-scheduler.enable = lib.mkIf config.my.isAurora (lib.mkForce false);
    services.switcherooControl.enable = lib.mkIf config.my.isAurora (lib.mkForce false);
    services.acpid.enable = lib.mkIf config.my.isAurora (lib.mkForce false);

    environment.cosmic.excludePackages = with pkgs; [
      networkmanagerapplet
      cosmic-initial-setup
    ];

    # --- PAM: Boot Password -> GNOME Keyring + Touch ID Arm; Lockscreen -> Touch ID ---
    security.pam.services.greetd.enableGnomeKeyring = true;

    security.pam.services.cosmic-greeter = {
      enableGnomeKeyring = true;
      fprintAuth = lib.mkForce true;
    }
    // lib.optionalAttrs config.my.isAurora (
      let
        unix = config.security.pam.services.cosmic-greeter.rules.auth.unix;
      in
      {
        rules.auth = {
          unix.control = lib.mkForce "[success=ok new_authtok_reqd=ok default=2]";
          aurora-touchid-rearm = {
            inherit (unix) enable;
            order = unix.order + 1;
            control = "optional";
            modulePath = "${pkgs.aurora-touchid-rearm}/lib/security/pam_aurora_touchid.so";
          };
          aurora-touchid-rearm-done = {
            inherit (unix) enable;
            order = unix.order + 2;
            control = "sufficient";
            modulePath = "${pkgs.pam}/lib/security/pam_permit.so";
          };
        };
      }
    );

    # Avoid cold-boot fprintd race in cosmic-greeter (pop-os/cosmic-greeter#507), and pass
    # NixOS XKB rules XML paths directly to greetd so cosmic-greeter renders the keyboard
    # layout label ("us") instead of a blank button on the login screen.
    systemd.services.greetd = {
      after = lib.mkIf config.services.fprintd.enable [ "fprintd.service" ];
      environment = {
        X11_BASE_RULES_XML = "${config.services.xserver.xkb.dir}/rules/base.xml";
        X11_EXTRA_RULES_XML = "${config.services.xserver.xkb.dir}/rules/base.extras.xml";
      };
    };

    environment.systemPackages = with pkgs; [
      adw-gtk3
      mpv
      kooha
      fullscreenShotScript
      auroraWallpapers
      # Native pure-Rust Vorssaint-style M5 System Monitor & Aurora Control Center applets
      cosmic-applet-aurora
    ];

    systemd.user.services.aurora-lid-guard = lib.mkIf config.my.hardware.laptop {
      description = "Aurora 3-Mode Laptop Lid & Sleep Guard (COSMIC)";
      partOf = [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      wantedBy = [ "graphical-session.target" ];
      serviceConfig = {
        ExecStart = "${auroraLidGuard}/bin/aurora-lid-guard";
        Restart = "on-failure";
        RestartSec = 3;
      };
    };

    # Declarative user helpers, COSMIC Files context actions, and clean App Library.
    # Panel, Dock, and AppList favorites use writable `C` seeds so first boot is 100%
    # notch-ready and declarative on fresh machines while staying fully editable in COSMIC Settings.
    systemd.user.tmpfiles.users = lib.genAttrs config.my.users (_: {
      rules =
        [
          "d %h/Pictures/Screenshots 0755 - - -"
          "d %h/.config/cosmic/com.system76.CosmicFiles/v1 0755 - - -"
          "L+ %h/.config/cosmic/com.system76.CosmicFiles/v1/context_actions - - - - ${cosmicContextActions}"

          # Profile-derived pinned dock apps (writable seed)
          "d %h/.config/cosmic/com.system76.CosmicAppList/v1 0755 - - -"
          "C %h/.config/cosmic/com.system76.CosmicAppList/v1/favorites 0644 - - - ${dockFavoritesRon}"

          # GTK3/GTK4 dark theme seeds so Electron, Flutter, and GTK3 apps match COSMIC Obsidian
          "d %h/.config/gtk-3.0 0755 - - -"
          "C %h/.config/gtk-3.0/settings.ini 0644 - - - ${gtk3SettingsSeed}"
          "d %h/.config/gtk-4.0 0755 - - -"
          "C %h/.config/gtk-4.0/settings.ini 0644 - - - ${gtk4SettingsSeed}"
          "r %h/.config/gtk-3.0/noctalia.css - - - -"
          "r %h/.config/gtk-3.0/noctalia-extensions.css - - - -"
          "r %h/.config/gtk-3.0/gtk.css.bak - - - -"
          "r %h/.config/gtk-4.0/noctalia.css - - - -"
          "r %h/.config/gtk-4.0/noctalia-extensions.css - - - -"
          "r %h/.config/gtk-4.0/gtk.css.bak - - - -"

          # Hardware video decode & XDG MIME defaults
          "d %h/.config/mpv 0755 - - -"
          "L+ %h/.config/mpv/mpv.conf - - - - ${mpvConfig}"
          "L+ %h/.config/mimeapps.list - - - - ${mimeappsCosmic}"

          # Clean App Library (hide TUI/web-UI/duplicate entries; remove stale Niri-era hides)
          "d %h/.local/share/applications 0755 - - -"
          "L+ %h/.local/share/applications/cups.desktop - - - - ${../../dotfiles/xdg/hidden.desktop}"
          "L+ %h/.local/share/applications/Helix.desktop - - - - ${../../dotfiles/xdg/hidden.desktop}"
          "L+ %h/.local/share/applications/btop.desktop - - - - ${../../dotfiles/xdg/hidden.desktop}"
          "L+ %h/.local/share/applications/scrcpy-console.desktop - - - - ${../../dotfiles/xdg/hidden.desktop}"
          "r %h/.local/share/applications/dev.noctalia.Noctalia.desktop - - - -"
          "r %h/.local/share/applications/de.feschber.LanMouse.desktop - - - -"
          "r %h/.local/share/applications/syncthing-ui.desktop - - - -"
          "r %h/.local/share/applications/scrcpy.desktop - - - -"
        ]
        ++ panelEntriesRules
        ++ panelSeedRules
        ++ dockSeedRules
        ++ tkSeedRules
        ++ themeModeSeedRules
        ++ themeDarkSeedRules
        ++ filesTabSeedRules
        ++ termSeedRules
        ++ backgroundSeedRules
        ++ shortcutsSeedRules
        ++ windowRulesSeedRules;
    });
  };
}
