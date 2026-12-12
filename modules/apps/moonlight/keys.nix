{
    den.aspects.moonlight.keys.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        inherit (pkgs.callPackage ../../../pkgs/moonlight.nix {}) appId;
        keyd = config.services.keyd.package;
        window = lib.toLower (builtins.replaceStrings ["." "_"] ["-" "-"] appId);
        apps = pkgs.writeText "app.conf" (lib.generators.toINI {} {
            ${window} = {
                previoussong = "S-tab";
                nextsong = "tab";
            };
        });
    in
        lib.mkIf (config.services.keyd.enable && lib.any (app: app.id == "moonlight") config.tv.launcher.apps) {
            users = {
                groups.keyd = {};
                users.tv.extraGroups = ["keyd"];
            };
            systemd = {
                services.keyd.serviceConfig.CapabilityBoundingSet = ["CAP_SETGID"];
                user = {
                    tmpfiles.rules = ["L+ %h/.config/keyd/app.conf - - - - ${apps}"];
                    services.tv-keyd-apps = {
                        description = "Per-app remote keys";
                        wantedBy = ["tv-session.target"];
                        partOf = ["tv-session.target"];
                        after = ["tv-session.target"];
                        environment.KEYD_BIN = lib.getExe' keyd "keyd";
                        serviceConfig = {
                            ExecStart = lib.getExe' keyd "keyd-application-mapper";
                            Restart = "on-failure";
                        };
                    };
                };
            };
        };
}
