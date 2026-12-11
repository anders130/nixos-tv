{
    den.aspects.launcher.rendering.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (import ./_types.nix lib) option;
    in {
        options.tv.launcher.softwareRendering = option lib.types.bool false;

        config.systemd.user.extraConfig = lib.mkIf config.tv.launcher.softwareRendering ''
            DefaultEnvironment=QT_QUICK_BACKEND=software
        '';
    };
}
