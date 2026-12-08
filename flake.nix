{
  description = "doze - Modular and composable audio plugin abstraction layer for Rust";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      nixpkgs,
      flake-utils,
      rust-overlay,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
        rust = pkgs.rust-bin.selectLatestNightlyWith (
          toolchain:
          toolchain.minimal.override {
            extensions = [
              "cargo"
              "rust-src"
              "rustfmt"
              "clippy"
            ];
          }
        );

        nativeBuildInputs = with pkgs; [
          pkg-config
          clang
          llvm
          rust
        ];

        # Runtime deps for winit (Slint example) plus headless GUI testing.
        # `packages` only extends PATH; winit dlopens X11/Wayland at runtime, so
        # each shell also appends `makeLibraryPath guiInputs` to LD_LIBRARY_PATH.
        guiInputs = with pkgs; [
          libGL
          libglvnd
          mesa
          libx11
          libxcursor
          libxrandr
          libxi
          libxinerama
          libxxf86vm
          libxkbcommon
          wayland
          fontconfig
          freetype
          xvfb
          xvfb-run
        ];
      in
      {
        devShells = {
          default = pkgs.mkShell {
            inherit nativeBuildInputs;
            packages = guiInputs ++ [ pkgs.rust-analyzer ];

            shellHook = ''
              export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath guiInputs}:$LD_LIBRARY_PATH"
            '';

            RUST_LOG = "debug";
            RUST_BACKTRACE = "1";
          };
          validate = pkgs.mkShell {
            packages = [ pkgs.pluginval ];
          };
          agent = pkgs.mkShell {
            packages = guiInputs ++ [
              pkgs.rust-analyzer
              pkgs.soundcraft
            ];
          };
        };
      }
    );
}
