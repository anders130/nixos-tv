{den, ...}: {
    den.aspects.moonlight = {
        includes = [den.aspects.moonlight._];
        nixos = {
            config,
            lib,
            pkgs,
            ...
        }: let
            moonlight = pkgs.callPackage ../../../pkgs/moonlight.nix {};
            ui = {
                QT_SCALE_FACTOR = "1.5";
                QT_QUICK_CONTROLS_MATERIAL_VARIANT = "Normal";
            };
            launch = pkgs.writeShellApplication {
                name = "moonlight-tv";
                runtimeInputs = [pkgs.coreutils];
                text = ''
                    conf="''${XDG_CONFIG_HOME:-$HOME/.config}/Moonlight Game Streaming Project/Moonlight.conf"
                    [ -e "$conf" ] || install -D -m 644 ${config.environment.etc."tv/moonlight.conf".source} "$conf"
                    exec env ${lib.escapeShellArgs (lib.mapAttrsToList (name: value: "${name}=${value}") ui)} ${lib.getExe moonlight}
                '';
            };
        in {
            tv.apps.moonlight = {
                order = 40;
                name = "Moonlight";
                command = lib.getExe launch;
                description = "Stream games from your PC with Sunshine";
                background = false;
                inherit (moonlight) color icon;
            };
        };
    };
}
