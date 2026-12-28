{
  lib,
  rustPlatform,
  libcosmicAppHook,
  pkg-config,
  libxkbcommon,
}:
rustPlatform.buildRustPackage {
  pname = "cosmic-applet-aurora";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./src
      ./data
    ];
  };

  cargoHash = "sha256-8bosHaVo3bn2phaZbROB+MUdP6YddAui06LvMz/hKzM=";

  nativeBuildInputs = [
    libcosmicAppHook
    pkg-config
  ];

  buildInputs = [
    libxkbcommon
  ];

  postInstall = ''
    install -Dm644 data/io.github.aurora.SysMonApplet.desktop \
      -t $out/share/applications
    install -Dm644 data/io.github.aurora.ControlCenterApplet.desktop \
      -t $out/share/applications
    install -Dm644 data/io.github.aurora.ClipboardApplet.desktop \
      -t $out/share/applications
    install -Dm644 data/io.github.aurora.BatteryApplet.desktop \
      -t $out/share/applications
  '';

  meta = {
    description = "Native COSMIC Apple Silicon M5 System Monitor and Control Center applets";
    license = lib.licenses.gpl3Only;
    platforms = lib.platforms.linux;
  };
}
