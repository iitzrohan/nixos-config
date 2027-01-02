# Zero-trace declarative desktop switcher (COSMIC <-> Niri+Noctalia).
# Runs before `systemd-tmpfiles-setup.service` on user login.
# - On normal boots of the same desktop: exits in <1ms without touching user settings.
# - When switching desktops (`my.desktop.cosmic` <-> `my.desktop.niriNoctalia`):
#   cleanly removes the previous desktop's managed config/state/cache/symlinks so
#   `systemd-tmpfiles-setup.service` provisions the new desktop with zero leftover trace.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  isCosmic = config.my.desktop.cosmic.enable;
  isNiri = config.my.desktop.niriNoctalia.enable;
  activeProfile =
    if isCosmic then
      "cosmic"
    else if isNiri then
      "niri-noctalia"
    else
      null;

  syncScript = pkgs.writeShellApplication {
    name = "aurora-desktop-profile-sync";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.findutils
    ];
    text = ''
      target="${activeProfile}"
      state_dir="''${XDG_STATE_HOME:-$HOME/.local/state}"
      cfg_dir="''${XDG_CONFIG_HOME:-$HOME/.config}"
      cache_dir="''${XDG_CACHE_HOME:-$HOME/.cache}"
      data_dir="''${XDG_DATA_HOME:-$HOME/.local/share}"
      marker="$state_dir/aurora-desktop-profile"

      mkdir -p "$state_dir"
      prev=""
      if [ -r "$marker" ]; then
        IFS= read -r prev < "$marker" || true
      fi

      if [ "$prev" = "$target" ]; then
        exit 0
      fi

      if [ "$target" = "cosmic" ] && [ "$prev" = "niri-noctalia" ]; then
        # Clean all Niri + Noctalia managed configs, caches, and overrides
        rm -rf \
          "$cfg_dir/niri" \
          "$cfg_dir/noctalia" \
          "$state_dir/noctalia" \
          "$cache_dir/noctalia"
        rm -f \
          "$cfg_dir/zed/themes/noctalia.json" \
          "$state_dir/aurora-controls/display_refresh" \
          "$cfg_dir/gtk-3.0/noctalia.css" \
          "$cfg_dir/gtk-3.0/noctalia-extensions.css" \
          "$cfg_dir/gtk-3.0/gtk.css.bak" \
          "$cfg_dir/gtk-4.0/noctalia.css" \
          "$cfg_dir/gtk-4.0/noctalia-extensions.css" \
          "$cfg_dir/gtk-4.0/gtk.css.bak" \
          "$data_dir/applications/dev.noctalia.Noctalia.desktop" \
          "$data_dir/applications/de.feschber.LanMouse.desktop" \
          "$data_dir/applications/syncthing-ui.desktop" \
          "$data_dir/applications/scrcpy.desktop"

        # Remove Niri-managed COSMIC app symlinks & Noctalia-generated theme files
        # so systemd-tmpfiles seeds fresh writable native COSMIC configs immediately after.
        if [ -d "$cfg_dir/cosmic" ]; then
          find "$cfg_dir/cosmic" -type l -delete
          rm -rf \
            "$cfg_dir/cosmic/com.system76.CosmicTheme.Dark" \
            "$cfg_dir/cosmic/com.system76.CosmicTheme.Dark.Builder" \
            "$cfg_dir/cosmic/com.system76.CosmicTheme.Mode" \
            "$cfg_dir/cosmic/com.system76.CosmicTk" \
            "$cfg_dir/cosmic/com.system76.CosmicTerm"
        fi
      elif [ "$target" = "niri-noctalia" ] && [ "$prev" = "cosmic" ]; then
        # Clean all native COSMIC DE configs, runtime states, and GTK theme symlinks
        # so systemd-tmpfiles + Noctalia provision a spotless Niri+Noctalia session.
        rm -rf \
          "$cfg_dir/cosmic/com.system76.CosmicPanel" \
          "$cfg_dir/cosmic/com.system76.CosmicPanel.Panel" \
          "$cfg_dir/cosmic/com.system76.CosmicPanel.Dock" \
          "$cfg_dir/cosmic/com.system76.CosmicAppList" \
          "$cfg_dir/cosmic/com.system76.CosmicBackground" \
          "$cfg_dir/cosmic/com.system76.CosmicBackground.Dark" \
          "$cfg_dir/cosmic/com.system76.CosmicBackground.Light" \
          "$cfg_dir/cosmic/com.system76.CosmicComp" \
          "$cfg_dir/cosmic/com.system76.CosmicSettings.Shortcuts" \
          "$cfg_dir/cosmic/com.system76.CosmicSettings.WindowRules" \
          "$cfg_dir/cosmic/com.system76.CosmicTheme.Dark" \
          "$cfg_dir/cosmic/com.system76.CosmicTheme.Dark.Builder" \
          "$cfg_dir/cosmic/com.system76.CosmicTheme.Mode" \
          "$cfg_dir/cosmic/com.system76.CosmicTk" \
          "$cfg_dir/cosmic/com.system76.CosmicTerm" \
          "$cfg_dir/cosmic/com.system76.CosmicFiles" \
          "$cfg_dir/cosmic/io.github.aurora.SysMonApplet" \
          "$state_dir/cosmic-comp" \
          "$state_dir/aurora-controls/clipboard-images" \
          "$cfg_dir/gtk-4.0/cosmic"
        rm -f \
          "$cfg_dir/gtk-3.0/gtk.css" \
          "$cfg_dir/gtk-4.0/gtk.css" \
          "$state_dir/aurora-controls/clipboard.json" \
          "$state_dir/aurora-controls/night_light" \
          "$state_dir/aurora-controls/night_light_temp"
      fi

      printf '%s\n' "$target" > "$marker"
    '';
  };
in
{
  config = lib.mkIf (activeProfile != null) {
    systemd.user.services.aurora-desktop-profile-sync = {
      description = "Zero-trace desktop profile switch cleanup (${activeProfile})";
      wantedBy = [ "basic.target" ];
      before = [
        "systemd-tmpfiles-setup.service"
        "basic.target"
        "graphical-session-pre.target"
      ];
      conflicts = [ "shutdown.target" ];
      unitConfig = {
        DefaultDependencies = false;
        ConditionUser = "!@system";
      };
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "${syncScript}/bin/aurora-desktop-profile-sync";
      };
    };
  };
}
