{
    den.aspects.display.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (lib) mkOption types;
        cfg = config.tv;
        loops = {
            basic = {
                QSG_RENDER_LOOP = "basic";
                QSG_USE_SIMPLE_ANIMATION_DRIVER = "1";
            };
            threaded = {
                QSG_RENDER_LOOP = "threaded";
                QSG_USE_SIMPLE_ANIMATION_DRIVER = "1";
            };
        };
    in {
        options.tv = {
            display.mode = mkOption {
                type = types.nullOr (types.strMatching "[0-9]+x[0-9]+(@[0-9.]+Hz)?");
                default = null;
                example = "1920x1080@60Hz";
                description = ''
                    The video mode of the screen (sway `output * mode`); `null` keeps the screen's preferred mode.
                    On a 4K TV, `"1920x1080@60Hz"` has the launcher, the browser and the players draw a quarter of the pixels and lets the TV upscale; a mode the screen does not offer falls back to its preferred one.
                    Give the refresh rate: without it sway takes the highest one the screen offers at that size (often 120 Hz).
                '';
            };
            display.output = mkOption {
                type = types.nullOr (types.either types.str (types.listOf types.str));
                default = null;
                example = ["HDMI-A-1" "DP-1"];
                description = ''
                    The screen to show the picture on (a sway output name, `swaymsg -t get_outputs`), or a list of them: the first one connected wins, the others are turned off.
                    `null`: an external screen (HDMI, DisplayPort) before a laptop's own panel (eDP, LVDS, DSI).
                    A screen plugged in or out picks again; the settings page (Display) can choose another one.
                '';
            };
            ui = {
                renderLoop = mkOption {
                    type = types.enum (lib.attrNames loops);
                    default = "threaded";
                    description = ''
                        Qt Quick's render loop for the launcher, the on-screen keyboard and Qt apps that take `tv.ui.environment`.
                        `threaded` renders (and draws an app's embedded video) on its own thread, so work in the UI thread does not cost frames; `basic` renders on the UI thread, for virtual GPUs that do not throttle to the display (virtio-gl).
                        Either way animations follow the clock (the simple animation driver), so a dropped frame skips ahead instead of slowing the animation down.
                    '';
                };
                environment = mkOption {
                    type = types.attrsOf types.str;
                    readOnly = true;
                    default = loops.${cfg.ui.renderLoop};
                    defaultText = lib.literalExpression "Qt Quick variables for config.tv.ui.renderLoop";
                    description = "The environment for the Qt Quick apps.";
                };
            };
        };

        config.environment.etc."tv/sway.conf".text = lib.mkIf (cfg.display.mode != null) (lib.mkAfter ''
            output * mode ${cfg.display.mode}
        '');
    };
}
