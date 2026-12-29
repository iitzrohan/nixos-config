# Modern Pure-Rust/Go Terminal Ergonomics & Cross-Device Synced Shell History.
# Zero GTK, zero Qt; wired declaratively into bash for every user in `my.users`.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.my.shell.modern;

  starshipConfig = pkgs.writeText "starship.toml" ''
    # Obsidian + Sapphire developer prompt (project runtimes + clear git counts)
    add_newline = false
    format = "$directory$git_branch$git_status$nodejs$bun$deno$rust$python$golang$java$zig$c$terraform$docker_context$nix_shell$cmd_duration$character"

    [character]
    success_symbol = "[❯](bold #8ab4f8)"
    error_symbol = "[❯](bold #f87171)"

    [directory]
    format = "[$path]($style)[$read_only]($read_only_style) "
    style = "bold #8ab4f8"
    truncation_length = 3
    truncation_symbol = "…/"
    read_only = " 󰌾"

    [git_branch]
    format = "[$symbol$branch(:$remote_branch)]($style) "
    symbol = " "
    style = "bold #c4b5fd"

    [git_status]
    format = "([$all_status$ahead_behind]($style))"
    style = "#fbbf24"
    conflicted = "[!$count](bold #f87171) "
    staged = "[+$count](bold #6ee7b7) "
    modified = "[~$count](#fbbf24) "
    deleted = "[-$count](#f87171) "
    renamed = "[»$count](#c4b5fd) "
    untracked = "[?$count](#94a3b8) "
    stashed = "[≡$count](#67e8f9) "
    ahead = "[↑$count](#6ee7b7) "
    behind = "[↓$count](#f87171) "
    diverged = "[↑$ahead_count↓$behind_count](#fbbf24) "

    [nodejs]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #6ee7b7"

    [bun]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #fde68a"

    [deno]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #67e8f9"

    [rust]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #fb923c"

    [python]
    symbol = " "
    format = '[$symbol$pyenv_prefix($version )(\($virtualenv\) )]($style)'
    style = "bold #fcd34d"

    [golang]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #67e8f9"

    [java]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #f87171"

    [zig]
    symbol = " "
    format = "[$symbol($version )]($style)"
    style = "bold #fbbf24"

    [c]
    symbol = " "
    format = "[$symbol($version(-$name) )]($style)"
    style = "bold #8ab4f8"

    [terraform]
    symbol = "󱁢 "
    format = "[$symbol$workspace ]($style)"
    style = "bold #c4b5fd"

    [docker_context]
    symbol = " "
    format = "[$symbol$context ]($style)"
    style = "bold #7dd3fc"

    [nix_shell]
    symbol = " "
    format = '[$symbol$state( \($name\)) ]($style)'
    style = "bold #67e8f9"

    [cmd_duration]
    min_time = 2000
    format = "[󱎫 $duration]($style) "
    style = "#94a3b8"
  '';

  atuinConfig = pkgs.writeText "atuin-config.toml" ''
    # Encrypted cross-device shell history (`atuin register` or `atuin login` to sync)
    auto_sync = true
    sync_frequency = "5m"
    search_mode = "fuzzy"
    filter_mode = "global"
    filter_mode_shell_up_key_binding = "directory"
    style = "compact"
    inline_height = 18
    show_preview = true
    enter_accept = true
  '';
in
{
  config = lib.mkIf cfg.enable {
    environment.systemPackages = with pkgs; [
      starship
      atuin
      zoxide
      fzf
      ripgrep
      fd
      eza
      bat
      mosh
      onefetch
      dysk
      dust
    ];

    programs.bash.interactiveShellInit = ''
      # Modern Rust shell integrations (guarded so non-interactive subshells stay clean)
      if command -v starship >/dev/null 2>&1; then
        eval "$(starship init bash)"
      fi
      if command -v zoxide >/dev/null 2>&1; then
        eval "$(zoxide init bash)"
      fi
      if command -v atuin >/dev/null 2>&1; then
        eval "$(atuin init bash)"
      fi
      if command -v fzf >/dev/null 2>&1; then
        eval "$(fzf --bash)"
      fi

      alias ls='eza --icons=auto --group-directories-first'
      alias ll='eza -la --icons=auto --group-directories-first --git'
      alias lt='eza --tree --level=2 --icons=auto'
      alias cat='bat --paging=never --style=plain'
    '';

    systemd.user.tmpfiles.users = lib.genAttrs config.my.users (
      user:
      let
        group = config.users.users.${user}.group;
      in
      {
        rules = [
          "d %h/.config 0755 - - -"
          "L+ %h/.config/starship.toml - - - - ${starshipConfig}"
          "d %h/.config/atuin 0755 - - -"
          "C %h/.config/atuin/config.toml 0644 ${user} ${group} - ${atuinConfig}"
        ];
      }
    );
  };
}
