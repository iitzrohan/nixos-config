# Google Antigravity desktop application (architecture-aware).
# Uses the host's pinned nixpkgs runtime/glibc (avoiding Mesa/GBM mismatches)
# with a forward-compatible version guard when nixpkgs catches up.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  targetVersion = "2.43.1";
  targetBuildId = "4643048328658944";

  pinnedSources = {
    aarch64-linux = {
      platform = "linux-arm";
      hash = "sha256-eKc2d2F0IJxHzAALUk4K32m/PrV3F4YwpYrc/BcL0xE=";
    };
  };

  pinned = pinnedSources.${pkgs.stdenv.hostPlatform.system} or null;

  antigravityApp =
    let
      baseApp =
        if pinned == null || lib.versionAtLeast pkgs.antigravity-hub.version targetVersion then
          pkgs.antigravity-hub
        else
          pkgs.antigravity-hub.overrideAttrs (old: {
            version = targetVersion;
            src = pkgs.fetchurl {
              url = "https://storage.googleapis.com/antigravity-public/antigravity-hub/${targetVersion}-${targetBuildId}/${pinned.platform}/Antigravity.tar.gz";
              inherit (pinned) hash;
            };
            # Upstream 2.43.x renamed the main binary inside the tarball to `antigravity-app`.
            postFixup = ''
              target=$out/share/antigravity/antigravity-app
              [ -x "$target" ] || target=$out/share/antigravity/antigravity
              makeShellWrapper "$target" $out/bin/antigravity \
                "''${gappsWrapperArgs[@]}" \
                --add-flags "\''${NIXOS_OZONE_WL:+\''${WAYLAND_DISPLAY:+--ozone-platform-hint=auto --enable-features=WaylandWindowDecorations}}"
            '';
            passthru = (old.passthru or { }) // {
              buildId = targetBuildId;
            };
          });
    in
    baseApp.overrideAttrs (old: {
      # Antigravity 2.43.x sets Wayland app_id from app.asar's desktopName ("antigravity-app"),
      # while nixpkgs' antigravity-hub.desktop still declares StartupWMClass=antigravity.
      # Match them so COSMIC Dock / Wayland panels group running windows under the pinned icon.
      postFixup = (old.postFixup or "") + ''
        desktop=$out/share/applications/antigravity-hub.desktop
        if [ -f "$desktop" ] && [ -x "$out/share/antigravity/antigravity-app" ]; then
          if [ -L "$desktop" ]; then
            cp --remove-destination "$(readlink -f "$desktop")" "$desktop"
          fi
          chmod u+w "$desktop"
          sed -i 's/^StartupWMClass=antigravity$/StartupWMClass=antigravity-app/' "$desktop"
        fi
      '';
    });
in
{
  config = lib.mkIf config.my.antigravity.enable {
    environment.systemPackages = [
      antigravityApp
    ];

    # Enable native Wayland HiDPI rendering for Electron / Chromium apps.
    environment.sessionVariables.NIXOS_OZONE_WL = "1";
  };
}
