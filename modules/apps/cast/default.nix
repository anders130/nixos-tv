{den, ...}: {
    den.aspects.cast = {
        includes = [den.aspects.cast._];
        nixos = {
            config,
            lib,
            pkgs,
            ...
        }: let
            inherit (lib) mkOption types;
            cast = import ./_cast.nix;
            icons = pkgs.callPackage ../../../pkgs/simple-icons.nix {};
            mpv = import ../_mpv.nix {inherit config lib pkgs;};
            player =
                mpv "tv.cast"
                ++ [
                    "--idle=yes"
                    "--image-display-duration=inf"
                    "--keep-open=no"
                ]
                ++ lib.mapAttrsToList (name: value: "--${name}=${value}") config.tv.mpv.cache;
        in {
            options.tv.cast = {
                name = mkOption {
                    type = types.str;
                    default = "TV";
                };
                port = mkOption {
                    type = types.port;
                    default = 49494;
                };
                interface = mkOption {
                    type = types.nullOr types.str;
                    default = null;
                };
            };

            config.tv.apps.${cast.app} = {
                order = 70;
                name = "Cast";
                command = "exec ${lib.escapeShellArgs player} --input-ipc-server=$XDG_RUNTIME_DIR/${cast.socket}";
                description = "Videos and pictures sent from a phone app over DLNA";
                color = "#48A842";
                icon = icons.dlna "#FFFFFF";
                background = false;
            };
        };
    };
}
