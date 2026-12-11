{
    den.aspects.launcher.lite.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (import ./_types.nix lib) option;
        instant = 0;
    in {
        options.tv.launcher.lite = option lib.types.bool false;

        # The screensaver: no pan (a full-screen transform every frame), and
        # a new picture less often.
        config.tv.screensaver = lib.mkIf config.tv.launcher.lite (lib.mkDefault {
            pan = false;
            interval = "2min";
        });

        config.tv.launcher = lib.mkIf config.tv.launcher.lite (lib.mkDefault {
            theme = {
                effects = {
                    glow = false;
                    shadows = false;
                    smoothShapes = false;
                };
                motion = {
                    focus = instant;
                    fade = instant;
                    backdrop = instant;
                    wallpaper = instant;
                };
            };
            wallpaper.interval = "1h";
        });
    };
}
