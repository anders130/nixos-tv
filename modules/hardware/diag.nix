{den, ...}: {
    den.aspects = {
        raspberry.includes = [den.aspects.diag];
        diag.nixos = {
            config,
            pkgs,
            ...
        }: {
            environment.systemPackages = [
                (pkgs.callPackage ../../pkgs/tv-diag.nix {
                    sway = config.programs.sway.package;
                    swaySock = config.environment.sessionVariables.SWAYSOCK;
                })
            ];
            systemd.user.services.tv-launcher.environment.QSG_INFO = "1";
        };
    };
}
