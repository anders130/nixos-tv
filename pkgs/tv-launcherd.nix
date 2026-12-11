{
    lib,
    rustPlatform,
    clippy,
    rustfmt,
}: let
    root = ../tv-shell;
    source = base: files:
        lib.fileset.toSource {
            root = base;
            fileset = lib.fileset.unions files;
        };
    manifest = (lib.importTOML (root + "/Cargo.toml")).package;
    package = rustPlatform.buildRustPackage {
        pname = manifest.name;
        inherit (manifest) version;
        src = source root [(root + "/Cargo.toml") (root + "/Cargo.lock") (root + "/src") (root + "/tests")];
        cargoLock.lockFile = root + "/Cargo.lock";
        passthru = {
            shell = source (root + "/qml") [(root + "/qml")];
            lint = package.overrideAttrs (old: {
                pname = "${manifest.name}-lint";
                nativeBuildInputs = old.nativeBuildInputs ++ [clippy rustfmt];
                buildPhase = ''
                    cargo fmt --check
                    cargo clippy --offline --all-targets -- -D warnings
                '';
                doCheck = false;
                installPhase = "touch $out";
                dontFixup = true;
            });
        };
        meta = {
            inherit (manifest) description;
            mainProgram = "tv-launcherd";
        };
    };
in
    package
