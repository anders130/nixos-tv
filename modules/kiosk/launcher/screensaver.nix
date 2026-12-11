{
    den.aspects.launcher.screensaver.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (lib) mkOption types;
        inherit (import ./_types.nix lib) interval toSeconds;
        cfg = config.tv.screensaver;
        standby = config.tv.power.idleStandby or null;
    in {
        options.tv.screensaver = {
            enable = mkOption {
                type = types.bool;
                default = true;
                description = "A slideshow of the launcher's wallpapers with a large clock after `delay` without input (not while a video plays); any key ends it without doing anything else.";
            };
            delay = mkOption {
                type = interval;
                default = "10min";
                description = "Time without input until the screensaver; shorter than tv.power.idleStandby.";
            };
            interval = mkOption {
                type = interval;
                default = "30s";
                description = "How long each picture stays.";
            };
            pan = mkOption {
                type = types.bool;
                default = true;
                description = "Slowly zoom and pan each picture (Ken Burns); off with tv.launcher.lite.";
            };
        };

        config = {
            assertions = [
                {
                    assertion = cfg.enable && standby != null -> toSeconds cfg.delay < standby * 60;
                    message = "tv.screensaver.delay (${cfg.delay}) must be shorter than tv.power.idleStandby (${toString standby} min): the screensaver comes before standby.";
                }
            ];

            tv.launcher.json.screensaver = {
                interval = toSeconds cfg.interval;
                inherit (cfg) pan;
            };
        };
    };
}
