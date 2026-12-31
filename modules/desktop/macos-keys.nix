# Shared native Wayland macOS Command (Super) shortcut remapper (`xremap`).
# Automatically selects the active compositor's native pure-Rust Wayland focus backend:
#   - `cosmic` (`zcosmic_toplevel_info_v1`) when `my.desktop.cosmic.macosKeys = true`
#   - `niri`   (native Niri IPC)            when `my.desktop.niriNoctalia.macosKeys = true`
#
# Uses `exact_match: true` on every block so compositor bindings (`Super+Shift+V` Clipboard,
# `Super+Ctrl+F` Fullscreen, `Super+Space`, `Super+Tab`, `Super+1..9`, `Super+Shift+3/4/5/6`)
# pass directly to the compositor untouched while GUI apps, standalone terminals, and Zed's
# integrated terminal all deliver genuine macOS Cmd ergonomics (`0.0 cs/s` idle).
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cosmicEnabled = config.my.desktop.cosmic.enable && config.my.desktop.cosmic.macosKeys;
  niriEnabled = config.my.desktop.niriNoctalia.enable && config.my.desktop.niriNoctalia.macosKeys;
  enabled = cosmicEnabled || niriEnabled;
  desktop = if cosmicEnabled then "cosmic" else "niri";

  xremapPkg = pkgs.xremap.override { withVariant = desktop; };

  xremapConfig = pkgs.writeText "xremap-${desktop}-macos.yml" ''
    keymap:
      - name: macOS Terminal Shortcuts (keep physical Ctrl+C/D/R/Z native)
        exact_match: true
        application:
          only:
            - com.system76.CosmicTerm
            - Alacritty
            - kitty
            - com.mitchellh.ghostty
            - foot
            - org.wezfurlong.wezterm
        remap:
          Super-c: C-Shift-c
          Super-v: C-Shift-v
          Super-t: C-Shift-t
          Super-w: C-Shift-w
          Super-f: C-Shift-f
          Super-n: C-Shift-n
          Super-k: C-l
          Super-equal: C-equal
          Super-minus: C-minus
          Super-0: C-0

      - name: macOS Zed Shortcuts (zero-caveat integrated terminal via keymap.json)
        exact_match: true
        application:
          only:
            - dev.zed.Zed
            - zed
        remap:
          # Route physical Ctrl+C -> Super+C so Zed's Terminal context sends SIGINT (\u0003)
          # while Cmd+C sends Ctrl+C for Copy everywhere (Editor, Search, and Integrated Terminal).
          C-c: Super-c
          Super-c: C-c
          Super-v: C-v
          Super-x: C-x
          Super-z: C-z
          Super-Shift-z: C-Shift-z
          Super-a: C-a
          Super-s: C-s
          Super-Shift-s: C-Shift-s
          Super-d: C-d
          Super-f: C-f
          Super-Shift-f: C-Shift-f
          Super-w: C-w
          Super-Shift-w: C-Shift-w
          Super-t: C-t
          Super-Shift-t: C-Shift-t
          Super-r: C-r
          Super-l: C-l
          Super-n: C-n
          Super-Shift-n: C-Shift-n
          Super-p: C-p
          Super-Shift-p: C-Shift-p
          Super-k: C-k
          Super-b: C-b
          Super-slash: C-slash
          Super-equal: C-equal
          Super-minus: C-minus
          Super-0: C-0
          Super-leftbrace: C-leftbrace
          Super-rightbrace: C-rightbrace

      - name: macOS GUI App Shortcuts (Chrome, Firefox, Antigravity, COSMIC apps)
        exact_match: true
        application:
          not:
            - com.system76.CosmicTerm
            - Alacritty
            - kitty
            - com.mitchellh.ghostty
            - foot
            - org.wezfurlong.wezterm
            - dev.zed.Zed
            - zed
        remap:
          Super-c: C-c
          Super-v: C-v
          Super-x: C-x
          Super-z: C-z
          Super-Shift-z: C-Shift-z
          Super-a: C-a
          Super-s: C-s
          Super-Shift-s: C-Shift-s
          Super-d: C-d
          Super-f: C-f
          Super-Shift-f: C-Shift-f
          Super-w: C-w
          Super-Shift-w: C-Shift-w
          Super-t: C-t
          Super-Shift-t: C-Shift-t
          Super-r: C-r
          Super-Shift-r: C-Shift-r
          Super-l: C-l
          Super-n: C-n
          Super-Shift-n: C-Shift-n
          Super-p: C-p
          Super-Shift-p: C-Shift-p
          Super-k: C-k
          Super-b: C-b
          Super-i: C-i
          Super-u: C-u
          Super-slash: C-slash
          Super-equal: C-equal
          Super-minus: C-minus
          Super-0: C-0
          Super-leftbrace: Alt-Left
          Super-rightbrace: Alt-Right

      - name: macOS Option Word Navigation & Deletion (non-terminals)
        exact_match: true
        application:
          not:
            - com.system76.CosmicTerm
            - Alacritty
            - kitty
            - com.mitchellh.ghostty
            - foot
            - org.wezfurlong.wezterm
        remap:
          Alt-Left: C-Left
          Alt-Right: C-Right
          Alt-Shift-Left: C-Shift-Left
          Alt-Shift-Right: C-Shift-Right
          Alt-BackSpace: C-BackSpace
  '';
in
{
  config = lib.mkIf enabled {
    hardware.uinput.enable = true;

    # Priority 70 ensures TAG+="uaccess" runs BEFORE systemd's 73-seat-late.rules so the
    # active desktop session user gets live keyboard & uinput ACLs automatically.
    services.udev.packages = [
      (pkgs.writeTextDir "etc/udev/rules.d/70-xremap-uaccess.rules" ''
        KERNEL=="event*", ENV{ID_INPUT_KEYBOARD}=="1", TAG+="uaccess"
        KERNEL=="uinput", TAG+="uaccess"
      '')
    ];

    users.users = lib.genAttrs config.my.users (_: {
      extraGroups = [ "input" ];
    });

    environment.systemPackages = [ xremapPkg ];

    systemd.user.services.xremap = {
      description = "Native Wayland macOS Command Shortcut Remapper (xremap-${desktop})";
      partOf = [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      wantedBy = [ "graphical-session.target" ];
      serviceConfig = {
        ExecStart = "${xremapPkg}/bin/xremap --desktop ${desktop} --no-window-logging --watch=device ${xremapConfig}";
        Restart = "on-failure";
        RestartSec = 2;
      };
    };
  };
}
