{
  description = "atlaswm - a Wayland compositor with an infinite 2D plane";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems
        (system: f nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            rust-analyzer
            pkg-config
          ];

          buildInputs = with pkgs; [
            # Smithay system dependencies
            libxkbcommon
            libinput
            udev
            seatd
            mesa # GBM (drivers)
            libgbm # GBM dev headers + pkg-config
            libglvnd # EGL/GL
            wayland # winit/wayland backend for nested testing
            pixman
            libdisplay-info
          ];

          # Let the winit backend find EGL and wayland libs at runtime
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
            libglvnd
            wayland
            libxkbcommon
            libgbm
          ]);

          RUST_BACKTRACE = "1";

          # nix develop clobbers SHELL with a readline-less stdenv bash;
          # terminals spawned inside a nested atlaswm inherit it and end up
          # with no line editing (no arrow-key history) and a mangled
          # prompt. Restore the user's login shell.
          shellHook = ''
            export SHELL="$(getent passwd "$USER" | cut -d: -f7)"
          '';
        };
      });
    };
}
