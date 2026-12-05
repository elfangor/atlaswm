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
      #          pick "atlaswm" at the greeter. See https://atlaswm.elfangor.fr/docs/installation/.
      packages = forAllSystems (pkgs: {
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.atlaswm;
        atlaswm = pkgs.rustPlatform.buildRustPackage {
          pname = "atlaswm";
          # One version, in Cargo.toml: a release bumps it there only.
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
          src = ./.;
          # Build identity (TECH-03): logged at startup and returned by
          # `atlasctl query version`, so a session.log ties to a commit.
          ATLASWM_GIT_REV = self.rev or self.dirtyRev or "unknown";
          # Vendor from the committed lockfile — no cargoHash to maintain.
          cargoLock.lockFile = ./Cargo.lock;
          # smithay is pinned to an upstream git commit (see [patch.crates-io]
          # in Cargo.toml); git deps need a pinned hash to vendor.
          cargoLock.outputHashes."smithay-0.7.0" =
            "sha256-LMCH2anMxwVp1QM/nPonIZxfnOWtuI1H5E0QYSYdE6E=";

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
            install -Dm644 ${./systemd/atlaswm-session.target} \
              "$out/share/systemd/user/atlaswm-session.target"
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
            # The DRM backend rasterizes its OWN cursor from an xcursor theme
            # (cursor.rs), unlike winit where the host draws it. With no
            # XCURSOR_THEME set, atlaswm looks for the nonexistent "default"
            # theme and falls back to an ugly synthesized square. Ship a real
            # cursor out-of-the-box by bundling Adwaita's cursors and pointing
            # at them — `--set-default` so a user's own XCURSOR_THEME still
            # wins, `--prefix` so their XCURSOR_PATH (e.g. ~/.icons themes) is
            # preserved and still searched.
            makeWrapper "$out/bin/atlaswm" "$out/bin/start-atlaswm" \
              --add-flags "--session" \
              --set XDG_CURRENT_DESKTOP atlaswm \
              --set XDG_SESSION_TYPE wayland \
              --set XDG_SESSION_DESKTOP atlaswm \
              --set RUST_BACKTRACE 1 \
              --set-default XCURSOR_THEME Adwaita \
              --set-default XCURSOR_SIZE 24 \
              --prefix XCURSOR_PATH : "${pkgs.adwaita-icon-theme}/share/icons"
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

      # `nix flake check` is the single quality gate (TECH-01, PROC-01).
      #  - `package`: the derivation that actually ships. A stale smithay
      #    `outputHashes` or a build-only divergence (see the fortify note in
      #    the dev shell) fails here rather than during nixos-rebuild. Its
      #    checkPhase runs the workspace tests (release profile).
      #  - `lint`: rustfmt + clippy (warnings are errors), reusing the
      #    package's vendored dependencies, so there is no network access and
      #    no extra tooling.
      checks = forAllSystems (pkgs:
        let
          atlaswm = self.packages.${pkgs.stdenv.hostPlatform.system}.atlaswm;
        in
        {
          package = atlaswm;
          lint = atlaswm.overrideAttrs (old: {
            pname = "atlaswm-lint";
            nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy pkgs.rustfmt ];
            # Lint the same cfg the dev shell compiles (see its fortify note).
            hardeningDisable = [ "fortify" ];
            buildPhase = ''
              runHook preBuild
              cargo fmt --all -- --check
              cargo clippy --workspace --all-targets -- -D warnings
              runHook postBuild
            '';
            doCheck = false;
            installPhase = "touch $out";
            dontFixup = true;
          });
        });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            rust-analyzer
            cargo-audit # RUSTSEC advisory scan (run `cargo audit` periodically)
            pkg-config
            jq # scripts/smoke-nested.sh, contrib/session
            (python3.withPackages (ps: [ ps.pywayland ])) # scripts/smoke/window.py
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

          # Nix's fortify hardening adds -D_FORTIFY_SOURCE, which glibc turns
          # into a #warning at -O0; cc-rs build-script probes compile with
          # -O0 -Werror in dev builds, so smithay's gbm feature probes FAILED
          # silently (gbm_bo_create_with_modifiers2 / gbm_bo_get_fd_for_plane
          # compiled out of every debug binary, incl. scripts/test-drm.sh's,
          # while the -O release package had them). Dev builds never ship.
          hardeningDisable = [ "fortify" ];

          # nix develop clobbers SHELL with a readline-less stdenv bash;
          # terminals spawned inside a nested atlaswm inherit it and end up
          # with no line editing (no arrow-key history) and a mangled
          # prompt. Restore the user's login shell.
          #
          # Also turn on the committed pre-push gate for every clone that
          # enters the dev shell. It is idempotent and does nothing outside a
          # git checkout.
          shellHook = ''
            export SHELL="$(getent passwd "$USER" | cut -d: -f7)"
            if command -v git >/dev/null && git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
              git config core.hooksPath .githooks
            fi
          '';
        };
      });
    };
}
