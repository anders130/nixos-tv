{den, ...}: {
    den.aspects = {
        raspberry.includes = [den.aspects.diag];
        pc.includes = [den.aspects.diag];
        diag.nixos = {
            config,
            lib,
            pkgs,
            ...
        }: {
            environment.systemPackages = [
                (pkgs.callPackage ../../pkgs/tv-diag.nix {
                    sway = config.programs.sway.package;
                    settings = {
                        user = config.users.users.tv.name;
                        swaySock = config.environment.sessionVariables.SWAYSOCK;
                        cec = if config.tv.power.cec.enable then 1 else 0;
                        remote = lib.optionalString (config.tv.remote != null) config.tv.remote.ids;
                    };
                })
            ];
            systemd.user.services.tv-launcher.environment.QSG_INFO = "1";
        };
    };
}
