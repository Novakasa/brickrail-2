{
  description = "brickrail-2";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      nixpkgs,
      rust-overlay,
      flake-utils,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };
        inherit (pkgs) lib;
        isLinux = lib.strings.hasInfix "linux" system;

        # Native and wasm32 targets: the core compiles to both.
        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          extensions = [
            "rust-src"
            "rust-analyzer"
          ];
          targets = [ "wasm32-unknown-unknown" ];
        };
      in
      {
        devShells.default = pkgs.mkShell {
          buildInputs = [
            rustToolchain
            pkgs.nodejs
            pkgs.just
            # Must match the wasm-bindgen version in brickrail-wasm.
            pkgs.wasm-bindgen-cli
            pkgs.markdownlint-cli2
          ]
          ++ lib.optionals isLinux (
            with pkgs;
            [
              # btleplug reaches BlueZ over D-Bus.
              pkg-config
              dbus
              # Pybricks hub tooling.
              uv
              mpremote
              # The desktop app's webview and what it links against.
              webkitgtk_4_1
              gtk3
              libsoup_3
              openssl
              librsvg
            ]
          );
          # A webview outside a wrapped program finds neither the settings
          # schemas of GTK nor the TLS module of GIO by itself.
          shellHook = lib.optionalString isLinux ''
            export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:${pkgs.gtk3}/share/gsettings-schemas/${pkgs.gtk3.name}''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
            export GIO_MODULE_DIR="${pkgs.glib-networking}/lib/gio/modules"
          '';
          RUST_SRC_PATH = "${pkgs.rust.packages.stable.rustPlatform.rustLibSrc}";
        };
      }
    );
}
