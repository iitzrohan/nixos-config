# Modular Developer IDE & Polyglot Toolchain Profile.
# Provisions Zed Editor (pure Rust + Vulkan GPUI, live Noctalia theme sync),
# mise + nix-ld + nix-direnv (so downloaded Node/Python/Go/Bun/LSP binaries run natively
# on NixOS), and Git/Nix CLI tooling (gh, lazygit, delta, nixd, nixfmt). Zero Qt.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.my.dev;

  # Build per-user tmpfiles rules for declarative Git identity, SSH signing & public key.
  # Private keys stay encrypted in Bitwarden; only public keys & Git config live in the store.
  mkUserGitRules =
    username: gitCfg:
    let
      effectiveSigningKey =
        if gitCfg.signingKey != null then
          gitCfg.signingKey
        else if gitCfg.signingFormat == "ssh" && gitCfg.sshPublicKey != null then
          "~/.ssh/id_ed25519.pub"
        else
          null;

      hasUserGitConfig =
        gitCfg.userName != null || gitCfg.userEmail != null || effectiveSigningKey != null;

      userGitConfig = pkgs.writeText "git-config-${username}" (
        lib.optionalString hasUserGitConfig (
          "[user]\n"
          + lib.optionalString (gitCfg.userName != null) "\tname = ${gitCfg.userName}\n"
          + lib.optionalString (gitCfg.userEmail != null) "\temail = ${gitCfg.userEmail}\n"
          + lib.optionalString (effectiveSigningKey != null) "\tsigningkey = ${effectiveSigningKey}\n"
        )
        + lib.optionalString (effectiveSigningKey != null) (
          "\n[gpg]\n"
          + "\tformat = ${gitCfg.signingFormat}\n"
          + lib.optionalString
            (gitCfg.signingFormat == "ssh" && gitCfg.sshPublicKey != null && gitCfg.userEmail != null)
            ("\n[gpg \"ssh\"]\n" + "\tallowedSignersFile = ~/.ssh/allowed_signers\n")
          + lib.optionalString gitCfg.signCommits "\n[commit]\n\tgpgsign = true\n\n[tag]\n\tgpgsign = true\n"
        )
      );

      sshPublicKeyFile = pkgs.writeText "id_ed25519-${username}.pub" "${gitCfg.sshPublicKey}\n";
      allowedSignersFile = pkgs.writeText "allowed_signers-${username}" "${gitCfg.userEmail} ${gitCfg.sshPublicKey}\n";
    in
    lib.optionals hasUserGitConfig [
      "d %h/.config/git 0755 - - -"
      "L+ %h/.config/git/config - - - - ${userGitConfig}"
    ]
    ++ lib.optionals (gitCfg.sshPublicKey != null) (
      [
        "d %h/.ssh 0700 - - -"
        "L+ %h/.ssh/id_ed25519.pub - - - - ${sshPublicKeyFile}"
      ]
      ++ lib.optional (gitCfg.userEmail != null)
        "L+ %h/.ssh/allowed_signers - - - - ${allowedSignersFile}"
    );

  activeUserGit = lib.filterAttrs (u: _: builtins.elem u config.my.users) config.my.userGit;

  zedSettings = pkgs.writeText "zed-settings.json" (
    builtins.toJSON {
      theme = {
        mode = "dark";
        dark = "Noctalia";
        light = "One Light";
      };
      ui_font_family = "Adwaita Sans";
      ui_font_size = 14;
      buffer_font_family = "JetBrains Mono";
      buffer_font_size = 13.5;
      telemetry = {
        diagnostics = false;
        metrics = false;
      };
      auto_update = false;
      terminal = {
        font_family = "JetBrains Mono";
        font_size = 13;
      };
      languages = {
        Nix = {
          language_servers = [ "nixd" ];
          formatter = {
            external = {
              command = "nixfmt";
            };
          };
        };
      };
    }
  );

  zedKeymapMacos = pkgs.writeText "zed-keymap.json" (
    builtins.toJSON [
      {
        context = "Terminal";
        bindings = {
          "ctrl-c" = "terminal::Copy";
          "ctrl-v" = "terminal::Paste";
          "super-c" = [
            "terminal::SendKeystroke"
            "ctrl-c"
          ];
        };
      }
    ]
  );

  # Standard NixOS-native per-user local dev CA trust manager (Caddy, mkcert, step).
  # Keeps machine-generated local CAs out of NixOS Git repos while trusting them across:
  # - Chrome (~/.pki/nssdb) & Firefox (~/.mozilla/firefox/*/cert9.db) via NSS `certutil`
  # - OpenSSL, curl, k6, Go, Python, Rust & Node via combined XDG user CA bundle + SSL_CERT_FILE
  # Zero sudo, zero NixOS rebuilds per project, and auto-refreshed against NixOS system CA updates.
  devTrustCaScript = pkgs.writeShellApplication {
    name = "dev-trust-ca";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.findutils
      pkgs.gnused
      pkgs.nssTools
      pkgs.openssl
      pkgs.systemd
    ];
    text = ''
      set -euo pipefail

      ca_dir="''${XDG_DATA_HOME:-$HOME/.local/share}/dev-ca"
      certs_dir="$ca_dir/certs"
      bundle="$ca_dir/ca-bundle.crt"
      sys_bundle="/etc/ssl/certs/ca-certificates.crt"

      usage() {
        cat <<'EOF'
Usage:
  dev-trust-ca add <cert.crt> [name]   Trust a local dev root CA (Chrome, Firefox, CLI/OpenSSL)
  dev-trust-ca remove <name>           Remove a trusted local dev root CA
  dev-trust-ca list                    List trusted local dev root CAs
  dev-trust-ca rebuild                 Refresh combined CA bundle from current NixOS system CAs
EOF
      }

      sanitize_name() {
        printf '%s' "$1" | tr '[:upper:]' '[:lower:]' | sed -E 's/[^a-z0-9._-]+/-/g; s/^-+//; s/-+$//'
      }

      sync_session_env() {
        if [ -r "$bundle" ]; then
          systemctl --user set-environment \
            "SSL_CERT_FILE=$bundle" \
            "CURL_CA_BUNDLE=$bundle" \
            "REQUESTS_CA_BUNDLE=$bundle" \
            "NIX_SSL_CERT_FILE=$bundle" 2>/dev/null || true
        else
          systemctl --user unset-environment \
            SSL_CERT_FILE CURL_CA_BUNDLE REQUESTS_CA_BUNDLE NIX_SSL_CERT_FILE 2>/dev/null || true
        fi
      }

      rebuild_bundle() {
        shopt -s nullglob
        local certs=("$certs_dir"/*.crt)
        if [ "''${#certs[@]}" -eq 0 ]; then
          rm -f "$bundle"
          sync_session_env
          return 0
        fi
        mkdir -p "$ca_dir"
        local tmp
        tmp="$(mktemp "$ca_dir/.ca-bundle.XXXXXX")"
        cat "$sys_bundle" > "$tmp"
        for c in "''${certs[@]}"; do
          printf '\n' >> "$tmp"
          cat "$c" >> "$tmp"
        done
        chmod 0644 "$tmp"
        mv -f "$tmp" "$bundle"
        sync_session_env
      }

      nss_add_to_db() {
        local db="$1" nick="$2" cert="$3"
        mkdir -p "$db"
        if [ ! -f "$db/cert9.db" ]; then
          certutil -d "sql:$db" -N --empty-password >/dev/null 2>&1 || true
        fi
        certutil -d "sql:$db" -D -n "$nick" >/dev/null 2>&1 || true
        certutil -d "sql:$db" -A -t "C,," -n "$nick" -i "$cert"
      }

      nss_remove_from_db() {
        local db="$1" nick="$2"
        if [ -f "$db/cert9.db" ]; then
          certutil -d "sql:$db" -D -n "$nick" >/dev/null 2>&1 || true
        fi
      }

      cmd="''${1:-}"
      case "$cmd" in
        add)
          cert_in="''${2:-}"
          raw_name="''${3:-}"
          if [ -z "$cert_in" ] || [ ! -r "$cert_in" ]; then
            echo "Error: certificate file not found or unreadable: ''${cert_in:-<missing>}" >&2
            usage >&2
            exit 2
          fi
          if ! openssl x509 -in "$cert_in" -noout >/dev/null 2>&1; then
            echo "Error: '$cert_in' is not a valid PEM X.509 certificate (do not pass private keys)." >&2
            exit 1
          fi
          if [ -z "$raw_name" ]; then
            cn="$(openssl x509 -in "$cert_in" -noout -subject -nameopt compat 2>/dev/null \
              | sed -nE 's/.*CN=([^/,]+).*/\1/p' | head -n1 || true)"
            raw_name="''${cn:-$(basename "$cert_in" .crt)}"
          fi
          name="$(sanitize_name "$raw_name")"
          [ -n "$name" ] || name="local-dev-ca"
          nick="dev-ca:$name"

          mkdir -p "$certs_dir"
          target="$certs_dir/$name.crt"
          openssl x509 -in "$cert_in" -out "$target"
          chmod 0644 "$target"

          rebuild_bundle

          # Chrome / Chromium / Playwright NSS database
          nss_add_to_db "$HOME/.pki/nssdb" "$nick" "$target"
          echo "Trusted in Chrome/Chromium NSS (~/.pki/nssdb) as '$nick'"

          # Firefox profiles (both legacy ~/.mozilla/firefox and XDG ~/.config/mozilla/firefox)
          for ff_root in "$HOME/.mozilla/firefox" "''${XDG_CONFIG_HOME:-$HOME/.config}/mozilla/firefox"; do
            if [ -d "$ff_root" ]; then
              while IFS= read -r db_file; do
                prof_dir="$(dirname "$db_file")"
                nss_add_to_db "$prof_dir" "$nick" "$target"
                echo "Trusted in Firefox profile ($prof_dir) as '$nick'"
              done < <(find "$ff_root" -maxdepth 2 -name cert9.db 2>/dev/null)
            fi
          done

          echo "Updated user CA bundle: $bundle"
          echo "Subject: $(openssl x509 -in "$target" -noout -subject -nameopt compat)"
          if [ "''${SSL_CERT_FILE:-}" != "$bundle" ]; then
            echo ""
            echo "New terminals & apps inherit SSL_CERT_FILE automatically."
            echo "In this already-open terminal, run:"
            echo "  export SSL_CERT_FILE=\"$bundle\" CURL_CA_BUNDLE=\"$bundle\" REQUESTS_CA_BUNDLE=\"$bundle\""
          fi
          ;;

        remove)
          raw_name="''${2:-}"
          if [ -z "$raw_name" ]; then
            usage >&2
            exit 2
          fi
          name="$(sanitize_name "$raw_name")"
          nick="dev-ca:$name"
          rm -f "$certs_dir/$name.crt"
          nss_remove_from_db "$HOME/.pki/nssdb" "$nick"
          for ff_root in "$HOME/.mozilla/firefox" "''${XDG_CONFIG_HOME:-$HOME/.config}/mozilla/firefox"; do
            if [ -d "$ff_root" ]; then
              while IFS= read -r db_file; do
                nss_remove_from_db "$(dirname "$db_file")" "$nick"
              done < <(find "$ff_root" -maxdepth 2 -name cert9.db 2>/dev/null)
            fi
          done
          rebuild_bundle
          echo "Removed local dev CA '$name' from Chrome/Firefox NSS and user CA bundle."
          ;;

        list)
          shopt -s nullglob
          certs=("$certs_dir"/*.crt)
          if [ "''${#certs[@]}" -eq 0 ]; then
            echo "No local dev CAs trusted yet. Run: ujust trust-ca <path/to/root.crt>"
            exit 0
          fi
          for c in "''${certs[@]}"; do
            name="$(basename "$c" .crt)"
            subj="$(openssl x509 -in "$c" -noout -subject -nameopt compat 2>/dev/null || echo unknown)"
            exp="$(openssl x509 -in "$c" -noout -enddate 2>/dev/null | sed 's/^notAfter=//' || echo unknown)"
            printf '  %-36s  expires: %-24s  %s\n' "$name" "$exp" "$subj"
          done
          ;;

        rebuild)
          rebuild_bundle
          ;;

        *)
          usage >&2
          exit 2
          ;;
      esac
    '';
  };
in
{
  config = lib.mkMerge [
    # --- 1. Zed Editor (Pure Rust + Vulkan/GPUI, 120 Hz Wayland, Zero Qt) ---
    (lib.mkIf cfg.zed.enable {
      environment.systemPackages = [ pkgs.zed-editor ];

      programs.bash.interactiveShellInit = ''
        alias zed='zeditor'
      '';

      systemd.user.tmpfiles.users = lib.genAttrs config.my.users (
        user:
        let
          group = config.users.users.${user}.group;
        in
        {
          rules = [
            "d %h/.config/zed 0755 - - -"
            "d %h/.config/zed/themes 0755 - - -"
            "C %h/.config/zed/settings.json 0644 ${user} ${group} - ${zedSettings}"
          ]
          ++ lib.optionals (
            (config.my.desktop.cosmic.enable && config.my.desktop.cosmic.macosKeys)
            || (config.my.desktop.niriNoctalia.enable && config.my.desktop.niriNoctalia.macosKeys)
          ) [
            "C %h/.config/zed/keymap.json 0644 ${user} ${group} - ${zedKeymapMacos}"
          ]
          ++ lib.optionals config.my.desktop.niriNoctalia.enable [
            "d %h/.config/noctalia/templates/zed 0755 - - -"
            "L+ %h/.config/noctalia/templates/zed/noctalia.json - - - - ${../../dotfiles/noctalia/templates/zed/noctalia.json}"
          ];
        }
      );
    })

    # --- 2. mise + nix-ld + nix-direnv (Polyglot Runtimes Native on NixOS) ---
    (lib.mkIf cfg.mise.enable {
      environment.systemPackages = [ pkgs.mise ];

      # Enable nix-ld so pre-built toolchains downloaded by `mise` (Node, Python, Go, Bun,
      # UV, Zed language servers) execute seamlessly on NixOS without linker errors.
      programs.nix-ld = {
        enable = true;
        libraries = with pkgs; [
          stdenv.cc.cc
          zlib
          zstd
          openssl
          curl
          expat
          libffi
          sqlite
          icu
          ncurses
          glib
          xz
          bzip2
          libxml2
        ];
      };

      # Seamless per-project devShells & .envrc integration
      programs.direnv = {
        enable = true;
        nix-direnv.enable = true;
      };

      programs.bash.interactiveShellInit = ''
        if command -v mise >/dev/null 2>&1; then
          eval "$(mise activate bash)"
        fi
      '';
    })

    # --- 3. Git, GitHub CLI, Local HTTPS CA Trust & Nix Language Tooling ---
    (lib.mkIf cfg.tools.enable {
      environment.systemPackages = with pkgs; [
        gh
        lazygit
        delta
        nixd
        nixfmt
        nssTools
        openssl
        devTrustCaScript
      ];

      # Match macOS dev ergonomics: allow local HTTPS proxies (Caddy, Vite, etc.) to bind
      # port 443 natively without re-running `sudo setcap` after every `mise` upgrade.
      boot.kernel.sysctl."net.ipv4.ip_unprivileged_port_start" = lib.mkDefault 443;

      # Export the user's combined NixOS + local dev CA bundle when present (zero overhead
      # when unused; never overrides an explicit project NODE_EXTRA_CA_CERTS such as mise.toml).
      environment.extraInit = ''
        _dev_ca_bundle="''${XDG_DATA_HOME:-$HOME/.local/share}/dev-ca/ca-bundle.crt"
        if [ -r "$_dev_ca_bundle" ]; then
          export SSL_CERT_FILE="$_dev_ca_bundle"
          export CURL_CA_BUNDLE="$_dev_ca_bundle"
          export REQUESTS_CA_BUNDLE="$_dev_ca_bundle"
          export NIX_SSL_CERT_FILE="$_dev_ca_bundle"
          if [ -z "''${NODE_EXTRA_CA_CERTS:-}" ]; then
            export NODE_EXTRA_CA_CERTS="$_dev_ca_bundle"
          fi
        fi
        unset _dev_ca_bundle
      '';

      programs.bash.shellInit = ''
        _dev_ca_bundle="''${XDG_DATA_HOME:-$HOME/.local/share}/dev-ca/ca-bundle.crt"
        if [ -r "$_dev_ca_bundle" ]; then
          export SSL_CERT_FILE="$_dev_ca_bundle"
          export CURL_CA_BUNDLE="$_dev_ca_bundle"
          export REQUESTS_CA_BUNDLE="$_dev_ca_bundle"
          export NIX_SSL_CERT_FILE="$_dev_ca_bundle"
          if [ -z "''${NODE_EXTRA_CA_CERTS:-}" ]; then
            export NODE_EXTRA_CA_CERTS="$_dev_ca_bundle"
          fi
        fi
        unset _dev_ca_bundle
      '';

      # Keep the user's combined CA bundle synced with updated NixOS system roots on login/switch.
      # No-op (unit skipped entirely) until at least one local dev CA is added via `ujust trust-ca`.
      systemd.user.services.dev-ca-refresh = {
        description = "Refresh User Dev CA Bundle Against NixOS System Roots";
        wantedBy = [ "default.target" ];
        unitConfig.ConditionPathIsDirectory = "%h/.local/share/dev-ca/certs";
        serviceConfig = {
          Type = "oneshot";
          ExecStart = "${devTrustCaScript}/bin/dev-trust-ca rebuild";
        };
      };

      programs.git.config = {
        core.pager = lib.mkDefault "delta";
        interactive.diffFilter = lib.mkDefault "delta --color-only";
        delta = {
          navigate = lib.mkDefault true;
          dark = lib.mkDefault true;
          line-numbers = lib.mkDefault true;
        };
        merge.conflictstyle = lib.mkDefault "zdiff3";
      };
    })

    # --- 4. GnuPG & Wayland/GCR4 Pinentry (Zero Qt, Zero GTK2) ---
    # SSH auth stays strictly with Bitwarden's SSH agent (enableSSHSupport = false).
    (lib.mkIf cfg.gpg.enable {
      environment.systemPackages = [ pkgs.gnupg ];
      programs.gnupg.agent = {
        enable = true;
        enableSSHSupport = false;
        pinentryPackage = pkgs.pinentry-gnome3;
      };
    })

    # --- 5. Declarative Multi-User Git Identity, SSH Signing & Public Keys ---
    # Each user in `my.userGit.<username>` gets isolated ~/.config/git/config & ~/.ssh/*.pub.
    (lib.mkIf (activeUserGit != { }) {
      systemd.user.tmpfiles.users = lib.mapAttrs (username: gitCfg: {
        rules = mkUserGitRules username gitCfg;
      }) activeUserGit;
    })
  ];
}
