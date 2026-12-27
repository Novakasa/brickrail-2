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
            ]
          );
          RUST_SRC_PATH = "${pkgs.rust.packages.stable.rustPlatform.rustLibSrc}";
        };
      }
    );
}
