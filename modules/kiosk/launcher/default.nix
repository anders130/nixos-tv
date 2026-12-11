{den, ...}: {
    den.aspects.launcher = {
        includes = [den.aspects.launcher._];
        nixos = {
            config,
            lib,
            pkgs,
            ...
        }: let
            cfg = config.tv.launcher;
        in {
            options.tv.launcher = {
                package = lib.mkOption {
                    type = lib.types.package;
                    default = pkgs.callPackage ../../../pkgs/tv-launcherd.nix {};
                    defaultText = lib.literalExpression "pkgs.callPackage ./pkgs/tv-launcherd.nix { }";
                };
                shell = lib.mkOption {
                    type = lib.types.path;
                    default = cfg.package.shell;
                    defaultText = lib.literalExpression "config.tv.launcher.package.shell";
                };
                json = lib.mkOption {
                    type = lib.types.attrsOf lib.types.anything;
                    internal = true;
                };
            };

            config = {
                tv.launcher.json = {
                    version = 1;
                    inherit (cfg) apps background clock theme layout;
                };
                fonts.packages = [pkgs.inter];
                environment = {
                    systemPackages = [cfg.package];
                    etc = {
                        "tv/launcher.json".text = builtins.toJSON cfg.json;
                        "tv/launcher-shell".source = cfg.shell;
                    };
                };
            };
        };
    };
}
