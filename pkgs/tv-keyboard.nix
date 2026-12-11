{
    lib,
    rustPlatform,
    clippy,
    rustfmt,
    libxkbcommon,
    xkeyboard_config,
    runCommand,
}: let
    root = ../tv-keyboard;
    source = base: files:
        lib.fileset.toSource {
            root = base;
            fileset = lib.fileset.unions files;
        };
    manifest = (lib.importTOML (root + "/Cargo.toml")).package;
    xkbRoot = "${xkeyboard_config}/share/X11/xkb";
    package = rustPlatform.buildRustPackage {
        pname = manifest.name;
        inherit (manifest) version;
        src = source root [(root + "/Cargo.toml") (root + "/Cargo.lock") (root + "/src")];
        cargoLock.lockFile = root + "/Cargo.lock";
        passthru = {
            shell = source (root + "/qml") [(root + "/qml")];
            # `tv-keyboard-layout`: the keyboard grid of an XKB layout.
            layoutTool = package.overrideAttrs (old: {
                pname = "${manifest.name}-layout";
                buildInputs = (old.buildInputs or []) ++ [libxkbcommon];
                cargoBuildFlags = ["--features" "xkbcommon" "--bin" "tv-keyboard-layout"];
                cargoTestFlags = ["--features" "xkbcommon"];
                XKB_CONFIG_ROOT = xkbRoot;
                meta = old.meta // {mainProgram = "tv-keyboard-layout";};
            });
            # The grid for `layout` (and `variant`), as JSON; an unknown
            # layout or variant fails the build.
            layoutFor = layout: variant:
                runCommand "tv-keyboard-layout-${layout}${lib.optionalString (variant != "") "-${variant}"}.json" {
                    nativeBuildInputs = [package.layoutTool];
                    XKB_CONFIG_ROOT = xkbRoot;
                } ''
                    tv-keyboard-layout ${lib.escapeShellArgs ([layout] ++ lib.optional (variant != "") variant)} > $out
                '';
            lint = package.overrideAttrs (old: {
                pname = "${manifest.name}-lint";
                nativeBuildInputs = old.nativeBuildInputs ++ [clippy rustfmt];
                buildInputs = (old.buildInputs or []) ++ [libxkbcommon];
                buildPhase = ''
                    cargo fmt --check
                    cargo clippy --offline --all-targets --all-features -- -D warnings
                '';
                doCheck = false;
                installPhase = "touch $out";
                dontFixup = true;
            });
        };
        meta = {
            inherit (manifest) description;
            mainProgram = "tv-keyboardd";
        };
    };
in
    package
