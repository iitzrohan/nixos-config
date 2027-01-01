# Modular Social & Messaging Profile (Zero-Qt NixOS closure, native ARM64 + x86_64 Wayland).
# - Discord: Native `pkgs.vesktop` (Electron + PipeWire `venmic` screen-share audio, native Wayland HiDPI).
# - Telegram: Official Flathub `org.telegram.desktop` (reuses GNOME Platform runtime, keeps Qt out of NixOS).
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.my.social;
in
{
  config = lib.mkMerge [
    (lib.mkIf cfg.discord.enable {
      environment.systemPackages = [ pkgs.vesktop ];
      environment.sessionVariables.NIXOS_OZONE_WL = lib.mkDefault "1";
    })

    (lib.mkIf cfg.telegram.enable {
      my.flatpak = {
        enable = lib.mkDefault true;
        apps = [ "org.telegram.desktop" ];
      };
    })
  ];
}
