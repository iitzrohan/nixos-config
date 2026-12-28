# Aurora Silicon NixOS integration (Apple Silicon Macs only).
{
  config,
  lib,
  pkgs,
  ...
}:
let
  useMinimal = config.my.desktop.niriNoctalia.enable || config.my.desktop.cosmic.enable;
  # Beats Aurora's `lib.mkDefault` (1000) while still letting individual host files
  # override cleanly with normal priority (100).
  mkAuroraDefault = lib.mkOverride 900;

  # Tightly-scoped battery charge limit helper (80% Preserve / 100% Full) for macsmc-battery.
  auroraChargeLimit = pkgs.writeShellApplication {
    name = "aurora-charge-limit";
    runtimeInputs = [ pkgs.coreutils ];
    text = ''
      threshold="/sys/class/power_supply/macsmc-battery/charge_control_end_threshold"
      case "''${1:-}" in
        80|100)
          [ -w "$threshold" ] || { echo "aurora-charge-limit: $threshold not writable" >&2; exit 1; }
          printf '%s\n' "$1" > "$threshold"
          ;;
        *)
          echo "Usage: aurora-charge-limit <80|100>" >&2
          exit 2
          ;;
      esac
    '';
  };
in
{
  config = lib.mkIf config.my.isAurora {
    environment.systemPackages = [ auroraChargeLimit ];

    # Allow active local `wheel` sessions to toggle ONLY the 80%/100% battery charge limit
    # without nagging for a password, while keeping `aurora-bless` Touch ID authenticated.
    security.polkit.extraConfig = ''
      polkit.addRule(function(action, subject) {
        if (action.id == "org.freedesktop.policykit.exec" &&
            action.lookup("program") == "/run/current-system/sw/bin/aurora-charge-limit" &&
            subject.local && subject.active && subject.isInGroup("wheel")) {
          return polkit.Result.YES;
        }
      });
    '';
    # First-boot PAM disk-rekey hooks are done after initial installation.
    aurora.firstboot.passwordHooks = mkAuroraDefault false;

    # Teach `sudo aurora-update` to update this host's flake repo directly.
    aurora.update.flake = mkAuroraDefault "${config.my.flakeDir}#${config.my.hostName}";

    # Disable HDMI-CEC TV daemon by default (removes the last Qt6/v4l-utils closure).
    # Override with `aurora.cec.enable = true;` in a host file if you use TV HDMI-CEC.
    aurora.cec.enable = mkAuroraDefault false;

    # NVMe longevity & Btrfs write efficiency: avoid read-triggered atime metadata writes
    # and coalesce Btrfs transaction commits to 60s (appends cleanly to Aurora's compress=zstd:1).
    fileSystems."/".options = [
      "noatime"
      "commit=60"
    ];
    fileSystems."/home".options = [
      "noatime"
      "commit=60"
    ];

    # Aurora Btrfs already uses kernel `discard=async`; weekly bulk fstrim is redundant wear.
    services.fstrim.enable = mkAuroraDefault false;

    # Apple Silicon Macs have no cellular WWAN modem; drop idle ModemManager (~24 MiB RAM).
    networking.modemmanager.enable = mkAuroraDefault false;

    # Keep CUPS socket-activated on demand without idle `cups-browsed` mDNS polling (~26 MiB RAM).
    services.printing.browsed.enable = mkAuroraDefault false;

    # When running Niri + Noctalia, switch Aurora to `minimal` so zero GNOME/KDE
    # packages are pulled in, while preserving Aurora's Apple Silicon stack.
    aurora.desktop = lib.mkIf useMinimal (lib.mkForce "minimal");

    # Keep Apple Center Stage / camera framing under Aurora `minimal`.
    aurora.cameraDenoise.framing.enable = lib.mkIf useMinimal (mkAuroraDefault true);

    # Expose Apple Secure Enclave + Touch ID as a hardware FIDO2/U2F passkey & SSH key
    # whenever the passkeys profile is enabled on Apple Silicon.
    aurora.fido.enable = lib.mkIf config.my.passkeys.enable (mkAuroraDefault true);

    # Provide a boot-stable `temp1_input` path for Apple Silicon's SoC die sensor so
    # desktop monitors (Noctalia requires a `temp*_input` basename) never break if hwmonN renumbers.
    services.udev.extraRules = ''
      ACTION=="add|change", SUBSYSTEM=="hwmon", ATTR{name}=="macsmc_soc_die", RUN+="${pkgs.coreutils}/bin/mkdir -p /run/aurora-soc", RUN+="${pkgs.coreutils}/bin/ln -sfn /sys%p/temp1_input /run/aurora-soc/temp1_input"
    '';

    system.activationScripts.auroraSocTemp = ''
      for d in /sys/class/hwmon/hwmon*; do
        if [ -r "$d/name" ] && [ "$(cat "$d/name")" = "macsmc_soc_die" ] && [ -r "$d/temp1_input" ]; then
          ${pkgs.coreutils}/bin/mkdir -p /run/aurora-soc
          ${pkgs.coreutils}/bin/ln -sfn "$(${pkgs.coreutils}/bin/readlink -f "$d/temp1_input")" /run/aurora-soc/temp1_input
          break
        fi
      done
    '';
  };
}
