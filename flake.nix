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
      # Buildable package: the compositor + atlasctl, plus the greeter
      # session entry installed to share/wayland-sessions. The binary is
      # wrapped with the runtime libraries Smithay needs (EGL/GBM/wayland/
      # xkbcommon) so it works when launched by a display manager. NVIDIA's
      # EGL comes from the system driver (/run/opengl-driver) at run time.
      #
      # Build:   nix build .#atlaswm
      # Install: add `inputs.atlaswm.packages.${system}.default` to your
      #          NixOS `services.displayManager.sessionPackages` (or to
      #          environment.systemPackages + a greetd sessions dir), then
      #          pick "atlaswm" at the greeter. See README "Run as a session".
      packages = forAllSystems (pkgs: {
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.atlaswm;
        atlaswm = pkgs.rustPlatform.buildRustPackage {
          pname = "atlaswm";
          version = "0.1.0";
          src = ./.;
          # Vendor from the committed lockfile — no cargoHash to maintain.
          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = with pkgs; [ pkg-config makeWrapper ];

          buildInputs = with pkgs; [
            libxkbcommon
            libinput
            udev
            seatd
            mesa
            libgbm
            libglvnd
            wayland
            pixman
            libdisplay-info
          ];

          # Smithay loads EGL/GBM/wayland/xkbcommon via dlopen, so they must
          # be on the runtime library path of the installed binary.
          postInstall = ''
            install -Dm644 ${./wayland-sessions/atlaswm.desktop} \
              "$out/share/wayland-sessions/atlaswm.desktop"
            wrapProgram "$out/bin/atlaswm" \
              --prefix LD_LIBRARY_PATH : "${pkgs.lib.makeLibraryPath (with pkgs; [
                libglvnd
                wayland
                libxkbcommon
                libgbm
              ])}"
            # `start-atlaswm`: the session entry point a display manager runs
            # (the .desktop Execs it). It sets the Wayland session identity and
            # execs the lib-wrapped compositor in --session (DRM) mode. Unlike
            # Hyprland's start-hyprland it needs no nixGL — libglvnd (wrapped
            # above) dispatches to the system NVIDIA driver at
            # /run/opengl-driver, the same path the dev-shell hardware test used.
            #
            # The two __*_VENDOR vars pin glvnd to NVIDIA for every client the
            # session spawns (they inherit this env). Without them, glvnd probes
            # Mesa first, fails on this pure-NVIDIA box (`libEGL warning: ... fd
            # -1` / `MESA-LOADER: failed`), then falls back to NVIDIA — ~300 ms
            # of wasted EGL init per GL client (measured: warm kitty 0.6s→0.3s).
            # NVIDIA-only is correct here (no iGPU); it disables any Mesa/llvmpipe
            # EGL fallback, which this box never wants.
            makeWrapper "$out/bin/atlaswm" "$out/bin/start-atlaswm" \
              --add-flags "--session" \
              --set XDG_CURRENT_DESKTOP atlaswm \
              --set XDG_SESSION_TYPE wayland \
              --set XDG_SESSION_DESKTOP atlaswm \
              --set RUST_BACKTRACE 1 \
              --set __EGL_VENDOR_LIBRARY_FILENAMES /run/opengl-driver/share/glvnd/egl_vendor.d/10_nvidia.json \
              --set __GLX_VENDOR_LIBRARY_NAME nvidia
            # Point the session entry at the ABSOLUTE launcher path: greeters
            # run the .desktop Exec without sessionPackages on PATH (Hyprland's
            # entry does the same with start-hyprland).
            substituteInPlace "$out/share/wayland-sessions/atlaswm.desktop" \
              --replace "Exec=start-atlaswm" "Exec=$out/bin/start-atlaswm"
          '';

          # NixOS `services.displayManager.sessionPackages` requires each
          # package to declare its sessions; the name matches the installed
          # share/wayland-sessions/<name>.desktop (atlaswm.desktop).
          passthru.providedSessions = [ "atlaswm" ];

          meta = with pkgs.lib; {
            description = "A Wayland compositor with an infinite 2D plane";
            license = licenses.mit;
            mainProgram = "atlaswm";
            platforms = platforms.linux;
          };
        };
      });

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
