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

  useChromeDefault = config.my.browsers.default == "chrome" && config.my.browsers.chrome.enable;
  defaultBrowserDesktop = if useChromeDefault then "google-chrome.desktop" else "firefox.desktop";

  # Auto-derive pinned dock apps from enabled profiles (default browser first).
  dockFavorites =
    (
      if useChromeDefault then
        [ "google-chrome" ] ++ lib.optional config.programs.firefox.enable "firefox"
      else
        lib.optional config.programs.firefox.enable "firefox"
        ++ lib.optional config.my.browsers.chrome.enable "google-chrome"
    )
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
        let
          rightWing =
            [
              "io.github.aurora.ClipboardApplet"
              "io.github.aurora.ControlCenterApplet"
              "com.system76.CosmicAppletStatusArea"
              "com.system76.CosmicAppletTiling"
              "com.system76.CosmicAppletAudio"
              "com.system76.CosmicAppletBluetooth"
              "com.system76.CosmicAppletNetwork"
            ]
            ++ lib.optional config.my.hardware.laptop "io.github.aurora.BatteryApplet"
            ++ [ "com.system76.CosmicAppletNotifications" ]
            ++ lib.optional cfg.notchPanel "com.system76.CosmicAppletTime"
            ++ [ "com.system76.CosmicAppletPower" ];
          wingLines = lib.concatMapStringsSep "\n" (id: ''        "${id}",'') rightWing;
        in
        ''
          Some((
              [
                  "com.system76.CosmicAppletWorkspaces",
                  "io.github.aurora.SysMonApplet",
              ],
              [
          ${wingLines}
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

  # Cohesive zero-conflict keyboard shortcuts:
  # - When `my.desktop.cosmic.macosKeys = true`:
  #   - Super (Cmd)      : macOS app shortcuts via native COSMIC `xremap` (C/V/X/Z/A/S/D/F/W/T/R/L/N/P/K/B/I/U)
  #                        + core OS (Space=App Library, Shift+Space=Launcher, Tab=Workspaces, `=Overview,
  #                        Q=Close, M=Minimize, Return=Terminal, 1..9 & ,/.=Workspaces, Shift+V=Clipboard,
  #                        Shift+3/4/5/6=Capture, Ctrl+F=Fullscreen, Ctrl+Q=Lock)
  #   - Option (Alt)     : Window focus (WASD), move (Shift+WASD), Maximize (F), Fullscreen (Shift+F),
  #                        Stack (C), Float (G), Pin (P)
  #   - Super + Ctrl/Alt : Workspaces (Ctrl+1..9/W/S) & Monitors (Alt+WASD / Ctrl+Alt+Arrows)
  # - When `my.desktop.cosmic.macosKeys = false`: native Linux COSMIC layout (`Super+WASD`, `Super+V`).
  shortcutsSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1" {
    custom =
      if cfg.macosKeys then
        ''
          {
              (modifiers: [Super], key: "space"): System(AppLibrary),
              (modifiers: [Super, Shift], key: "space"): System(Launcher),
              (modifiers: [], key: "XF86Search"): System(Launcher),
              (modifiers: [Super], key: "grave"): System(WorkspaceOverview),
              (modifiers: [Super], key: "Tab"): NextWorkspace,
              (modifiers: [Super, Shift], key: "Tab"): PreviousWorkspace,
              (modifiers: [Super, Shift], key: "v"): Spawn("cosmic-applet-clipboard --toggle"),
              (modifiers: [Super, Ctrl], key: "q"): System(LockScreen),
              (modifiers: [Super, Ctrl], key: "f"): Fullscreen,

              (modifiers: [Super], key: "Return"): System(Terminal),
              (modifiers: [Super], key: "m"): Minimize,

              (modifiers: [Super], key: "a"): Disable,
              (modifiers: [Super], key: "b"): Disable,
              (modifiers: [Super], key: "c"): Disable,
              (modifiers: [Super], key: "d"): Disable,
              (modifiers: [Super], key: "f"): Disable,
              (modifiers: [Super], key: "k"): Disable,
              (modifiers: [Super], key: "l"): Disable,
              (modifiers: [Super], key: "p"): Disable,
              (modifiers: [Super], key: "s"): Disable,
              (modifiers: [Super], key: "t"): Disable,
              (modifiers: [Super], key: "v"): Disable,
              (modifiers: [Super], key: "w"): Disable,

              (modifiers: [Alt], key: "f"): Maximize,
              (modifiers: [Alt, Shift], key: "f"): Fullscreen,
              (modifiers: [Alt], key: "c"): ToggleStacking,
              (modifiers: [Alt], key: "g"): ToggleFloating,
              (modifiers: [Alt], key: "p"): ToggleSticky,

              (modifiers: [Alt], key: "w"): Focus(Up),
              (modifiers: [Alt], key: "a"): Focus(Left),
              (modifiers: [Alt], key: "s"): Focus(Down),
              (modifiers: [Alt], key: "d"): Focus(Right),
              (modifiers: [Alt, Shift], key: "w"): Move(Up),
              (modifiers: [Alt, Shift], key: "a"): Move(Left),
              (modifiers: [Alt, Shift], key: "s"): Move(Down),
              (modifiers: [Alt, Shift], key: "d"): Move(Right),

              (modifiers: [Super, Ctrl], key: "w"): PreviousWorkspace,
              (modifiers: [Super, Ctrl], key: "s"): NextWorkspace,
              (modifiers: [Super, Shift, Ctrl], key: "w"): MoveToPreviousWorkspace,
              (modifiers: [Super, Shift, Ctrl], key: "s"): MoveToNextWorkspace,

              (modifiers: [Super], key: "comma"): PreviousWorkspace,
              (modifiers: [Super], key: "period"): NextWorkspace,
              (modifiers: [Super, Shift], key: "comma"): MoveToPreviousWorkspace,
              (modifiers: [Super, Shift], key: "period"): MoveToNextWorkspace,
              (modifiers: [Super, Alt], key: "comma"): SendToPreviousWorkspace,
              (modifiers: [Super, Alt], key: "period"): SendToNextWorkspace,

              (modifiers: [Super, Alt], key: "w"): SwitchOutput(Up),
              (modifiers: [Super, Alt], key: "a"): SwitchOutput(Left),
              (modifiers: [Super, Alt], key: "s"): SwitchOutput(Down),
              (modifiers: [Super, Alt], key: "d"): SwitchOutput(Right),
              (modifiers: [Super, Shift, Alt], key: "w"): MoveToOutput(Up),
              (modifiers: [Super, Shift, Alt], key: "a"): MoveToOutput(Left),
              (modifiers: [Super, Shift, Alt], key: "s"): MoveToOutput(Down),
              (modifiers: [Super, Shift, Alt], key: "d"): MoveToOutput(Right),
              (modifiers: [Super, Ctrl, Alt], key: "Left"): MigrateWorkspaceToOutput(Left),
              (modifiers: [Super, Ctrl, Alt], key: "Right"): MigrateWorkspaceToOutput(Right),
              (modifiers: [Super, Ctrl, Alt], key: "Up"): MigrateWorkspaceToOutput(Up),
              (modifiers: [Super, Ctrl, Alt], key: "Down"): MigrateWorkspaceToOutput(Down),
              (modifiers: [Super, Ctrl, Alt], key: "w"): MigrateWorkspaceToOutput(Up),
              (modifiers: [Super, Ctrl, Alt], key: "a"): MigrateWorkspaceToOutput(Left),
              (modifiers: [Super, Ctrl, Alt], key: "s"): MigrateWorkspaceToOutput(Down),
              (modifiers: [Super, Ctrl, Alt], key: "d"): MigrateWorkspaceToOutput(Right),

              (modifiers: [Super, Shift], key: "1"): Disable,
              (modifiers: [Super, Shift], key: "2"): Disable,
              (modifiers: [Super, Shift], key: "3"): Spawn("cosmic-screenshot-fullscreen"),
              (modifiers: [Super, Shift], key: "4"): System(Screenshot),
              (modifiers: [Super, Shift], key: "5"): System(Screenshot),
              (modifiers: [Super, Shift], key: "6"): Spawn("kooha"),
              (modifiers: [Super, Shift], key: "7"): Disable,
              (modifiers: [Super, Shift], key: "8"): Disable,
              (modifiers: [Super, Shift], key: "9"): Disable,
              (modifiers: [Super, Shift], key: "0"): Disable,

              (modifiers: [Super, Ctrl], key: "1"): MoveToWorkspace(1),
              (modifiers: [Super, Ctrl], key: "2"): MoveToWorkspace(2),
              (modifiers: [Super, Ctrl], key: "3"): MoveToWorkspace(3),
              (modifiers: [Super, Ctrl], key: "4"): MoveToWorkspace(4),
              (modifiers: [Super, Ctrl], key: "5"): MoveToWorkspace(5),
              (modifiers: [Super, Ctrl], key: "6"): MoveToWorkspace(6),
              (modifiers: [Super, Ctrl], key: "7"): MoveToWorkspace(7),
              (modifiers: [Super, Ctrl], key: "8"): MoveToWorkspace(8),
              (modifiers: [Super, Ctrl], key: "9"): MoveToWorkspace(9),
              (modifiers: [Super, Ctrl], key: "0"): MoveToLastWorkspace,

              (modifiers: [Super, Alt], key: "1"): SendToWorkspace(1),
              (modifiers: [Super, Alt], key: "2"): SendToWorkspace(2),
              (modifiers: [Super, Alt], key: "3"): SendToWorkspace(3),
              (modifiers: [Super, Alt], key: "4"): SendToWorkspace(4),
              (modifiers: [Super, Alt], key: "5"): SendToWorkspace(5),
              (modifiers: [Super, Alt], key: "6"): SendToWorkspace(6),
              (modifiers: [Super, Alt], key: "7"): SendToWorkspace(7),
              (modifiers: [Super, Alt], key: "8"): SendToWorkspace(8),
              (modifiers: [Super, Alt], key: "9"): SendToWorkspace(9),
              (modifiers: [Super, Alt], key: "0"): SendToLastWorkspace,
          }''
      else
        ''
          {
              (modifiers: [Super], key: "space"): System(AppLibrary),
              (modifiers: [Super, Shift], key: "space"): System(Launcher),
              (modifiers: [], key: "XF86Search"): System(Launcher),
              (modifiers: [Super], key: "grave"): System(WorkspaceOverview),
              (modifiers: [Super], key: "Tab"): NextWorkspace,
              (modifiers: [Super, Shift], key: "Tab"): PreviousWorkspace,
              (modifiers: [Super], key: "v"): Spawn("cosmic-applet-clipboard --toggle"),
              (modifiers: [Super, Ctrl], key: "q"): System(LockScreen),

              (modifiers: [Super], key: "Return"): System(Terminal),
              (modifiers: [Super], key: "b"): Disable,

              (modifiers: [Super], key: "f"): Maximize,
              (modifiers: [Super, Shift], key: "f"): Fullscreen,
              (modifiers: [Super], key: "m"): Minimize,
              (modifiers: [Super], key: "c"): ToggleStacking,
              (modifiers: [Super], key: "p"): ToggleSticky,

              (modifiers: [Super], key: "w"): Focus(Up),
              (modifiers: [Super], key: "a"): Focus(Left),
              (modifiers: [Super], key: "s"): Focus(Down),
              (modifiers: [Super], key: "d"): Focus(Right),
              (modifiers: [Super, Shift], key: "w"): Move(Up),
              (modifiers: [Super, Shift], key: "a"): Move(Left),
              (modifiers: [Super, Shift], key: "s"): Move(Down),
              (modifiers: [Super, Shift], key: "d"): Move(Right),

              (modifiers: [Super, Ctrl], key: "w"): PreviousWorkspace,
              (modifiers: [Super, Ctrl], key: "s"): NextWorkspace,
              (modifiers: [Super, Shift, Ctrl], key: "w"): MoveToPreviousWorkspace,
              (modifiers: [Super, Shift, Ctrl], key: "s"): MoveToNextWorkspace,

              (modifiers: [Super], key: "comma"): PreviousWorkspace,
              (modifiers: [Super], key: "period"): NextWorkspace,
              (modifiers: [Super, Shift], key: "comma"): MoveToPreviousWorkspace,
              (modifiers: [Super, Shift], key: "period"): MoveToNextWorkspace,
              (modifiers: [Super, Alt], key: "comma"): SendToPreviousWorkspace,
              (modifiers: [Super, Alt], key: "period"): SendToNextWorkspace,

              (modifiers: [Super, Alt], key: "w"): SwitchOutput(Up),
              (modifiers: [Super, Alt], key: "a"): SwitchOutput(Left),
              (modifiers: [Super, Alt], key: "s"): SwitchOutput(Down),
              (modifiers: [Super, Alt], key: "d"): SwitchOutput(Right),
              (modifiers: [Super, Shift, Alt], key: "w"): MoveToOutput(Up),
              (modifiers: [Super, Shift, Alt], key: "a"): MoveToOutput(Left),
              (modifiers: [Super, Shift, Alt], key: "s"): MoveToOutput(Down),
              (modifiers: [Super, Shift, Alt], key: "d"): MoveToOutput(Right),
              (modifiers: [Super, Ctrl, Alt], key: "Left"): MigrateWorkspaceToOutput(Left),
              (modifiers: [Super, Ctrl, Alt], key: "Right"): MigrateWorkspaceToOutput(Right),
              (modifiers: [Super, Ctrl, Alt], key: "Up"): MigrateWorkspaceToOutput(Up),
              (modifiers: [Super, Ctrl, Alt], key: "Down"): MigrateWorkspaceToOutput(Down),
              (modifiers: [Super, Ctrl, Alt], key: "w"): MigrateWorkspaceToOutput(Up),
              (modifiers: [Super, Ctrl, Alt], key: "a"): MigrateWorkspaceToOutput(Left),
              (modifiers: [Super, Ctrl, Alt], key: "s"): MigrateWorkspaceToOutput(Down),
              (modifiers: [Super, Ctrl, Alt], key: "d"): MigrateWorkspaceToOutput(Right),

              (modifiers: [Super, Shift], key: "1"): Disable,
              (modifiers: [Super, Shift], key: "2"): Disable,
              (modifiers: [Super, Shift], key: "3"): Spawn("cosmic-screenshot-fullscreen"),
              (modifiers: [Super, Shift], key: "4"): System(Screenshot),
              (modifiers: [Super, Shift], key: "5"): System(Screenshot),
              (modifiers: [Super, Shift], key: "6"): Spawn("kooha"),
              (modifiers: [Super, Shift], key: "7"): Disable,
              (modifiers: [Super, Shift], key: "8"): Disable,
              (modifiers: [Super, Shift], key: "9"): Disable,
              (modifiers: [Super, Shift], key: "0"): Disable,

              (modifiers: [Super, Ctrl], key: "1"): MoveToWorkspace(1),
              (modifiers: [Super, Ctrl], key: "2"): MoveToWorkspace(2),
              (modifiers: [Super, Ctrl], key: "3"): MoveToWorkspace(3),
              (modifiers: [Super, Ctrl], key: "4"): MoveToWorkspace(4),
              (modifiers: [Super, Ctrl], key: "5"): MoveToWorkspace(5),
              (modifiers: [Super, Ctrl], key: "6"): MoveToWorkspace(6),
              (modifiers: [Super, Ctrl], key: "7"): MoveToWorkspace(7),
              (modifiers: [Super, Ctrl], key: "8"): MoveToWorkspace(8),
              (modifiers: [Super, Ctrl], key: "9"): MoveToWorkspace(9),
              (modifiers: [Super, Ctrl], key: "0"): MoveToLastWorkspace,

              (modifiers: [Super, Alt], key: "1"): SendToWorkspace(1),
              (modifiers: [Super, Alt], key: "2"): SendToWorkspace(2),
              (modifiers: [Super, Alt], key: "3"): SendToWorkspace(3),
              (modifiers: [Super, Alt], key: "4"): SendToWorkspace(4),
              (modifiers: [Super, Alt], key: "5"): SendToWorkspace(5),
              (modifiers: [Super, Alt], key: "6"): SendToWorkspace(6),
              (modifiers: [Super, Alt], key: "7"): SendToWorkspace(7),
              (modifiers: [Super, Alt], key: "8"): SendToWorkspace(8),
              (modifiers: [Super, Alt], key: "9"): SendToWorkspace(9),
              (modifiers: [Super, Alt], key: "0"): SendToLastWorkspace,
          }'';
  };

  # Note: When `my.desktop.cosmic.macosKeys = true`, `modules/desktop/macos-keys.nix` activates
  # native pure-Rust `xremap` (`cosmic` Wayland backend) so `Super` acts as macOS Cmd in apps,
  # COSMIC Terminal, and Zed while `Super+Shift+V`, `Super+Space`, `Super+Tab`, `Super+1..9`,
  # and `Option+WASD` pass cleanly to `cosmic-comp`.

  # Native COSMIC compositor window, workspace & trackpad defaults:
  # - Auto-tiling enabled per-workspace by default (`Super+Y` toggles any workspace freely)
  # - Vertical workspaces (native COSMIC default & aligns seamlessly with future scrollable tiling)
  # - MacBook trackpad defaults (natural scroll, Clickfinger, tap-to-click/drag, palm rejection)
  # - macOS-style edge snap (16px) for floating windows, click-to-focus, 3s fullscreen cursor hide
  compSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicComp/v1" {
    autotile = "true";
    autotile_behavior = "PerWorkspace";
    active_hint = "true";
    focus_follows_cursor = "false";
    cursor_follows_focus = "false";
    edge_snap_threshold = "16";
    activation_policy = "Focus";
    cursor_shake_to_find = "true";
    input_touchpad = ''
      (
          state: Enabled,
          click_method: Some(Clickfinger),
          disable_while_typing: Some(true),
          scroll_config: Some((
              method: Some(TwoFinger),
              natural_scroll: Some(true),
              scroll_button: None,
              scroll_factor: None,
          )),
          tap_config: Some((
              enabled: true,
              button_map: Some(LeftRightMiddle),
              drag: true,
              drag_lock: false,
          )),
      )'';
    workspaces = ''
      (
          workspace_mode: OutputBound,
          workspace_layout: Vertical,
          action_on_typing: None,
          workspace_wraparound: true,
      )'';
    appearance_settings = ''
      (
          clip_floating_windows: true,
          clip_tiled_windows: true,
          shadow_tiled_windows: false,
      )'';
    cursor_hide = ''
      (
          idle_timeout: None,
          fullscreen_idle_timeout: Some(3),
          while_typing: false,
          after_touch: true,
      )'';
  };

  # Float compact utility, companion, vault, quick-preview, and popup windows so they open
  # centered cleanly without reflowing tiled productivity windows (editable in COSMIC Settings ->
  # Desktop -> Window Management -> Tiling Exceptions).
  windowRulesSeedRules = mkSeedRules "%h/.config/cosmic/com.system76.CosmicSettings.WindowRules/v1" {
    tiling_exception_custom = ''
      [
          (appid: "^(?i)bitwarden$", title: ".*", enabled: true),
          (appid: "^(org\\.localsend\\.)?localsend_app$", title: ".*", enabled: true),
          (appid: "^io\\.github\\.seadve\\.Kooha$", title: ".*", enabled: true),
          (appid: "^ca\\.andyholmes\\.Valent$", title: ".*", enabled: true),
          (appid: "^scrcpy$", title: ".*", enabled: true),
          (appid: "^(?i)uxplay$", title: ".*", enabled: true),
          (appid: "^com\\.github\\.tchx84\\.Flatseal$", title: ".*", enabled: true),
          (appid: "^de\\.feschber\\.LanMouse$", title: ".*", enabled: true),
          (appid: "^com\\.system76\\.CosmicScreenshot$", title: ".*", enabled: true),
          (appid: "^com\\.system76\\.CosmicViewer$", title: ".*", enabled: true),
          (appid: "^(xdg-desktop-portal-gtk|gcr-prompter|pinentry.*)$", title: ".*", enabled: true),
          (appid: ".*", title: "(?i)^picture[- ]in[- ]picture$", enabled: true),
          (appid: "^(firefox|org\\.mozilla\\.firefox)$", title: "^(Library|About Mozilla Firefox|Page Info|Extension:.*)$", enabled: true),
          (appid: "^(chrome|crx)[-_]nngceckbapebfimnlniiiahkandclblb(-.*)?$", title: ".*", enabled: true),
          (appid: "^(google-chrome|Google-chrome|com\\.google\\.Chrome)$", title: "^(Task Manager|Bitwarden.*|Extension:.*|Sign in.*)$", enabled: true),
          (appid: "^(?i)steam$", title: "^(|Friends List|Steam Settings|Special Offers|Sign in to Steam|Properties|Screenshot Manager|Game Recording|Add Non-Steam Game|Steam - News|Steam - Self Updater|Updating Steam.*|Shader Pre-Caching.*|Launch Option.*|.*Guard.*|notificationtoasts_\\d+_desktop)$", enabled: true),
      ]'';
  };

  # Declarative per-application workspace assignments (watched & hot-reloaded live by
  # cosmic-comp's 0006-workspace-assignment.patch via com.system76.CosmicSettings.WindowRules).
  mkWorkspaceRuleRon =
    r:
    let
      wsVal = if r.workspace == null then "None" else "Some(${toString r.workspace})";
      wsNameVal = if r.workspaceName == null then "None" else "Some(${builtins.toJSON r.workspaceName})";
    in
    "    (enabled: ${lib.boolToString r.enabled}, appid: ${builtins.toJSON r.appid}, title: ${builtins.toJSON r.title}, workspace: ${wsVal}, workspace_name: ${wsNameVal}, follow_focus: ${lib.boolToString r.followFocus}),\n";

  workspaceAssignmentRon = pkgs.writeText "cosmic-workspace-assignment" (
    "[\n" + lib.concatMapStrings mkWorkspaceRuleRon cfg.workspaceAssignments + "]\n"
  );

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

  # Pure-Rust `aurora-lid-guard` binary is shipped by `pkgs.cosmic-applet-aurora` and holds
  # standard freedesktop `org.freedesktop.ScreenSaver.Inhibit` (for cosmic-idle display/lock)
  # plus `org.freedesktop.login1.Manager.Inhibit` (for lid-close/suspend) cleanly with 0 wakeups/hr.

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
    x-scheme-handler/http=${defaultBrowserDesktop}
    x-scheme-handler/https=${defaultBrowserDesktop}
    x-scheme-handler/about=${defaultBrowserDesktop}
    x-scheme-handler/unknown=${defaultBrowserDesktop}
    text/html=${defaultBrowserDesktop}
    application/xhtml+xml=${defaultBrowserDesktop}

    # Documents & PDF (native COSMIC Reader / default browser fallback)
    application/pdf=com.system76.CosmicReader.desktop;${defaultBrowserDesktop}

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
            cosmic-applets =
              if lib.versionOlder prev.cosmic-applets.version "1.13.0" then
                prev.cosmic-applets.overrideAttrs (old: {
                  patches = (old.patches or [ ]) ++ [
                    ../../patches/cosmic-applets/0001-app-list-fix-duplicate-drag-icon.patch
                  ];
                })
              else
                prev.cosmic-applets;
            cosmic-files =
              if lib.versionOlder prev.cosmic-files.version "1.13.0" then
                prev.cosmic-files.overrideAttrs (old: {
                  patches = (old.patches or [ ]) ++ [
                    ../../patches/cosmic-files/0001-context-actions-submenu.patch
                  ];
                })
              else
                prev.cosmic-files;
            cosmic-osd =
              if lib.versionOlder prev.cosmic-osd.version "1.13.0" then
                prev.cosmic-osd.overrideAttrs (old: {
                  patches = (old.patches or [ ]) ++ [
                    ../../patches/cosmic-osd/0001-polkit-dialog-pam-messages-and-prompt-gating.patch
                  ];
                })
              else
                prev.cosmic-osd;
            cosmic-comp =
              if lib.versionOlder prev.cosmic-comp.version "1.13.0" then
                prev.cosmic-comp.overrideAttrs (old: {
                  patches = (old.patches or [ ]) ++ [
                    ../../patches/cosmic-comp/0001-tiling-attach-blockers-from-ack-configure.patch
                    ../../patches/cosmic-comp/0002-tiling-send-frames-to-pending-blocked-surfaces.patch
                    ../../patches/cosmic-comp/0003-kms-hardware-color-temperature.patch
                    ../../patches/cosmic-comp/0004-touchpad-3finger-and-4finger-gestures.patch
                    ../../patches/cosmic-comp/0005-focus-no-workspace-spillover.patch
                    ../../patches/cosmic-comp/0006-workspace-assignment.patch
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

    # Ensure COSMIC's native pure-Rust portal (FileChooser, Screenshot, ScreenCast, Settings,
    # Access, RemoteDesktop) wins over `/etc/xdg/xdg-desktop-portal/portals.conf` (`default=gtk`
    # from Aurora's flatpak module), keeping `gtk` only as fallback for Print/AppChooser/Inhibit.
    xdg.portal.config.cosmic = {
      default = [
        "cosmic"
        "gtk"
      ];
      "org.freedesktop.impl.portal.Secret" = [
        "oo7-portal"
        "gnome-keyring"
      ];
    };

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
      fprintAuth = lib.mkIf config.services.fprintd.enable (lib.mkForce true);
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

    # Tune Polkit's pam_fprintd handoff (8s / 2 tries instead of default 30s) so Touch ID
    # approves in one tap while password fallback arrives briskly (e.g. clamshell / typing).
    security.pam.services.polkit-1.rules.auth.fprintd.args = lib.mkIf config.services.fprintd.enable [
      "timeout=8"
      "max-tries=2"
    ];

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

    systemd.user.services.aurora-lid-guard = {
      description = "Aurora Sleep & Laptop Lid Guard (COSMIC)";
      partOf = [ "graphical-session.target" ];
      after = [
        "graphical-session.target"
        "dbus.socket"
      ];
      wantedBy = [ "graphical-session.target" ];
      serviceConfig = {
        ExecStart = "${pkgs.cosmic-applet-aurora}/bin/aurora-lid-guard";
        Restart = "on-failure";
        RestartSec = 3;
      };
    };

    # Declarative user helpers, COSMIC Files context actions, and clean App Library.
    # Panel, Dock, AppList, CosmicComp, and WindowRules use writable `C` seeds with explicit
    # `user group` ownership (required by systemd 262+ so non-root `systemd-tmpfiles --user`
    # copies from read-only root-owned `/nix/store` files with mode 0644 and exit code 0).
    systemd.user.tmpfiles.users = lib.genAttrs config.my.users (
      user:
      let
        group = config.users.users.${user}.group;
      in
      {
        rules = map (lib.replaceStrings [ " 0644 - - - " ] [ " 0644 ${user} ${group} - " ]) (
          [
            "d %h/Pictures/Screenshots 0755 - - -"
            "d %h/.config/cosmic/com.system76.CosmicFiles/v1 0755 - - -"
            "L+ %h/.config/cosmic/com.system76.CosmicFiles/v1/context_actions - - - - ${cosmicContextActions}"
            "d %h/.config/cosmic/com.system76.CosmicSettings.WindowRules/v1 0755 - - -"
            "L+ %h/.config/cosmic/com.system76.CosmicSettings.WindowRules/v1/workspace_assignment - - - - ${workspaceAssignmentRon}"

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
          ++ compSeedRules
          ++ windowRulesSeedRules
        );
      }
    );
  };
}
