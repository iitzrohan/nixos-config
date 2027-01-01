# Central declaration of custom `my.*` feature toggles and host/user metadata.
{ config, lib, ... }:
let
  inherit (lib) mkEnableOption mkOption types;
  continuityDefault = config.my.continuity.enable;
  passkeysDefault = config.my.passkeys.enable;
  devDefault = config.my.dev.enable;
in
{
  options.my = {
    hostName = mkOption {
      type = types.str;
      description = "System hostname and flake configuration name.";
    };

    isAurora = mkOption {
      type = types.bool;
      default = false;
      description = "Whether this host runs Aurora Silicon NixOS on Apple Silicon.";
    };

    primaryUser = mkOption {
      type = types.str;
      description = "Primary user owning the local flake repository.";
    };

    users = mkOption {
      type = types.listOf types.str;
      default = [ ];
      description = "List of human user accounts enabled on this host.";
    };

    flakeDir = mkOption {
      type = types.str;
      description = "Absolute path to this flake repository on the host.";
    };

    timezone.auto = mkOption {
      type = types.bool;
      default = true;
      description = "Automatically detect and update system timezone via geoclue2 + systemd-timedated.";
    };

    hardware = {
      laptop = mkOption {
        type = types.bool;
        default = false;
        description = "Enable laptop power/lid management (logind lid rules and Caffeine/Clamshell lid guard).";
      };

      powerKey = mkOption {
        type = types.enum [
          "lock"
          "suspend"
          "poweroff"
          "ignore"
        ];
        default = if config.my.hardware.laptop then "lock" else "poweroff";
        description = "Action taken by systemd-logind on short power-button press.";
      };

      lidSwitch = mkOption {
        type = types.enum [
          "suspend"
          "ignore"
          "lock"
          "poweroff"
        ];
        default = "suspend";
        description = "Default systemd-logind action when closing the laptop lid on battery.";
      };

      lidSwitchExternalPower = mkOption {
        type = types.enum [
          "suspend"
          "ignore"
          "lock"
          "poweroff"
        ];
        default = "suspend";
        description = "Default systemd-logind action when closing the laptop lid on AC power.";
      };

      lidSwitchDocked = mkOption {
        type = types.enum [
          "ignore"
          "suspend"
          "lock"
        ];
        default = "ignore";
        description = "Default systemd-logind action when closing the laptop lid with an external display attached.";
      };
    };

    desktop.niriNoctalia = {
      enable = mkEnableOption "Pure-Wayland Zero-Qt desktop (Niri + Noctalia v5 + COSMIC apps)";

      notchBar = mkOption {
        type = types.bool;
        default = false;
        description = "Use the 37px notch-aware Noctalia top bar (empty center) and bottom OSDs.";
      };

      barMode = mkOption {
        type = types.enum [
          "smart"
          "always"
          "hidden"
        ];
        default = "smart";
        description = "Default Top Bar visibility mode (smart auto-hide, always visible, or hidden).";
      };

      dockMode = mkOption {
        type = types.enum [
          "smart"
          "always"
          "hidden"
        ];
        default = "smart";
        description = "Default Bottom Dock visibility mode (smart auto-hide, always visible, or hidden).";
      };

      dockPinned = mkOption {
        type = types.nullOr (types.listOf types.str);
        default = null;
        description = "Optional custom list of desktop IDs pinned to the dock (null = auto-derived from enabled profiles).";
      };

      palette = mkOption {
        type = types.str;
        default = "Obsidian";
        description = "Default Noctalia custom color palette name.";
      };

      wallpaper = mkOption {
        type = types.path;
        default = ../dotfiles/wallpapers/obsidian.jpg;
        description = "Default wallpaper path synced to desktop and Noctalia Greeter.";
      };

      hostNiriConfig = mkOption {
        type = types.nullOr types.path;
        default = null;
        description = "Optional per-host Niri KDL snippet symlinked to ~/.config/niri/host.kdl.";
      };
    };

    desktop.cosmic = {
      enable = mkEnableOption "Native pure-Rust COSMIC desktop environment (cosmic-comp, cosmic-panel, cosmic-settings, cosmic-greeter; zero Qt, zero GNOME desktop)";

      notchPanel = mkOption {
        type = types.bool;
        default = false;
        description = "Seed a notch-aware COSMIC top panel (empty center applet zone so widgets split cleanly around a display notch).";
      };

      workspaceAssignments = mkOption {
        type = types.listOf (
          types.submodule {
            options = {
              appid = mkOption {
                type = types.str;
                description = "Regex matching the Wayland app_id or X11 WM_CLASS.";
              };
              title = mkOption {
                type = types.str;
                default = ".*";
                description = "Regex matching the window title.";
              };
              workspace = mkOption {
                type = types.nullOr types.ints.positive;
                default = null;
                description = "1-based target workspace number (null with null workspaceName acts as a pass-through exception).";
              };
              workspaceName = mkOption {
                type = types.nullOr types.str;
                default = null;
                description = "Optional pinned workspace name (upstream pop-os/cosmic-comp#2214 format).";
              };
              followFocus = mkOption {
                type = types.bool;
                default = true;
                description = "Switch to the assigned workspace when a matching window opens (false opens silently in the background).";
              };
              enabled = mkOption {
                type = types.bool;
                default = true;
                description = "Whether this workspace assignment rule is enabled.";
              };
            };
          }
        );
        default = [ ];
        description = "Declarative per-application workspace assignment rules for cosmic-comp (first match wins).";
      };
    };

    browsers = {
      default = mkOption {
        type = types.enum [
          "firefox"
          "chrome"
        ];
        default = "firefox";
        description = "Default web browser for XDG MIME handlers (`xdg-open`, COSMIC/Niri `mimeapps.list`).";
      };

      chrome.enable = mkEnableOption "Official Google Chrome (native Wayland HiDPI, VA-API, 2-finger macOS swipe, Bluetooth caBLE passkeys)";
    };

    passkeys = {
      enable = mkEnableOption "Cross-platform FIDO2/WebAuthn passkey support (hardware keys + Bitwarden)";

      bitwarden = {
        enable = mkOption {
          type = types.bool;
          default = passkeysDefault;
          description = "Install official Bitwarden Desktop (Touch ID / Polkit unlock + SSH agent) and auto-install Bitwarden browser extensions.";
        };

        autostart = mkOption {
          type = types.bool;
          default = true;
          description = "Start Bitwarden Desktop in the background tray at login via systemd (always uses current Nix store path).";
        };

        sshAgent = mkOption {
          type = types.bool;
          default = true;
          description = "Point SSH_AUTH_SOCK to Bitwarden's Touch ID SSH agent (~/.bitwarden-ssh-agent.sock).";
        };
      };
    };

    continuity = {
      enable = mkEnableOption "Cross-device Continuity & Sync suite (macOS / Linux / Android / iOS)";

      localsend.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "LocalSend LAN file/text drops (AirDrop replacement across Mac, Linux, iOS, Android).";
      };

      valent.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "Valent zero-Qt KDE Connect client (Android/iOS clipboard, notifications, SMS, media control).";
      };

      tailscale.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "Tailscale WireGuard mesh VPN with non-root operator control for Noctalia UI toggling.";
      };

      syncthing = {
        enable = mkOption {
          type = types.bool;
          default = continuityDefault;
          description = "Syncthing E2E-encrypted peer-to-peer folder sync across Linux, macOS, Android, and iOS.";
        };

        autostart = mkOption {
          type = types.bool;
          default = false;
          description = "Auto-start Syncthing at login (false = on-demand toggle in Noctalia Connect tab).";
        };
      };

      lanMouse.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "lan-mouse pure-Rust Wayland software KVM (Universal Control across Mac, Linux, Windows).";
      };

      airplay.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "UxPlay on-demand AirPlay 2 receiver (mirror iPhone/iPad screen & audio to a Niri window).";
      };

      androidMirror.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "scrcpy + ADB udev rules for ultra-low-latency Android screen & audio mirroring.";
      };

      iosUsb.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "usbmuxd + libimobiledevice + ifuse + gvfs for USB-C iPhone/iPad access in COSMIC Files.";
      };

      cloudMount.enable = mkOption {
        type = types.bool;
        default = continuityDefault;
        description = "rclone for on-demand Google Drive / OneDrive / S3 / WebDAV mounts.";
      };

      rustdesk = {
        enable = mkOption {
          type = types.bool;
          default = continuityDefault;
          description = "RustDesk zero-Qt remote desktop client (Flutter UI) with on-demand Wayland incoming service.";
        };

        autostart = mkOption {
          type = types.bool;
          default = false;
          description = "Start the background RustDesk incoming-connection service at boot (false = on-demand toggle in Control Center, 0% RAM when off).";
        };

        openFirewall = mkOption {
          type = types.bool;
          default = true;
          description = "Open TCP 21118 (direct LAN/Tailscale IP access) and UDP 21119 (LAN discovery) in the firewall.";
        };
      };
    };

    shell.modern.enable = mkEnableOption "Pure-Rust/Go modern shell (starship, atuin synced history, zoxide, fzf, rg, fd, eza, bat, mosh)";

    dev = {
      enable = mkEnableOption "Developer IDE & polyglot toolchain suite (Zed, mise + nix-ld, direnv, gh, lazygit, delta, nixd, nixfmt)";

      zed.enable = mkOption {
        type = types.bool;
        default = devDefault;
        description = "Install Zed Editor (pure Rust/Vulkan GPUI) with live Noctalia theme sync and Nix LSP.";
      };

      mise.enable = mkOption {
        type = types.bool;
        default = devDefault;
        description = "Install mise polyglot version manager + nix-ld (runs downloaded Node/Python/Go/Bun binaries natively on NixOS) + nix-direnv.";
      };

      tools.enable = mkOption {
        type = types.bool;
        default = devDefault;
        description = "Install GitHub CLI (gh), lazygit, delta git pager, nixd LSP, and nixfmt.";
      };

      gpg.enable = mkOption {
        type = types.bool;
        default = devDefault;
        description = "Install GnuPG (`gpg`) and `gpg-agent` with GCR4/Wayland `pinentry-gnome3` (zero Qt, zero GTK2).";
      };

      gcloud = {
        enable = mkEnableOption "Google Cloud CLI (`gcloud`, `gsutil`, `bq`)";

        components = mkOption {
          type = types.listOf types.str;
          default = [ ];
          description = "Optional extra `google-cloud-sdk.components` names (e.g. `gke-gcloud-auth-plugin`, `cloud-sql-proxy`, `kubectl`).";
        };
      };
    };

    social = {
      enable = mkEnableOption "Social & messaging clients (native Wayland Vesktop for Discord + official Flathub Telegram)";

      discord.enable = mkOption {
        type = types.bool;
        default = config.my.social.enable;
        description = "Install Vesktop (native ARM64/x86_64 Wayland Discord client with PipeWire screen-share audio, zero Qt).";
      };

      telegram.enable = mkOption {
        type = types.bool;
        default = config.my.social.enable;
        description = "Install official Flathub Telegram Desktop (org.telegram.desktop, native ARM64/x86_64, keeps NixOS zero-Qt).";
      };
    };

    userGit = mkOption {
      type = types.attrsOf (
        types.submodule {
          options = {
            userName = mkOption {
              type = types.nullOr types.str;
              default = null;
              description = "User's Git author name (set inside users/<name>.nix).";
            };

            userEmail = mkOption {
              type = types.nullOr types.str;
              default = null;
              description = "User's Git author email (set inside users/<name>.nix).";
            };

            sshPublicKey = mkOption {
              type = types.nullOr types.str;
              default = null;
              description = "User's public SSH key deployed to ~/.ssh/id_ed25519.pub and ~/.ssh/allowed_signers.";
            };

            signingFormat = mkOption {
              type = types.enum [
                "ssh"
                "openpgp"
              ];
              default = "ssh";
              description = "Git commit/tag signing format ('ssh' integrates seamlessly with Bitwarden SSH agent).";
            };

            signingKey = mkOption {
              type = types.nullOr types.str;
              default = null;
              description = "Optional explicit Git signing key (defaults to ~/.ssh/id_ed25519.pub when sshPublicKey is set).";
            };

            signCommits = mkOption {
              type = types.bool;
              default = true;
              description = "Automatically sign Git commits and tags when a signing key is configured.";
            };
          };
        }
      );
      default = { };
      description = "Per-user declarative Git identity, SSH commit signing, and public key config keyed by username.";
    };

    flatpak = {
      enable = mkEnableOption "Declarative Flathub remote and Flatpak app sync";

      apps = mkOption {
        type = types.listOf types.str;
        default = [ "com.github.tchx84.Flatseal" ];
        description = "Flathub application IDs ensured installed automatically.";
      };
    };

    antigravity.enable = mkEnableOption "Google Antigravity desktop application";
    gaming.enable = mkEnableOption "Steam, GameMode, Gamescope, MangoHud, and GPU/VA-API tools";
    containers.enable = mkEnableOption "Rootless Podman (Docker compat), Distrobox, and podman-tui";
    ambientDisplay.enable = mkEnableOption "Apple Silicon True Tone ambient white-point adjustment (works alongside Aurora native auto-brightness)";
  };
}
