{den, ...}: {
    den.aspects.volume = {
        includes = [den.aspects.volume._];
        nixos = {
            config,
            lib,
            ...
        }: let
            inherit (lib) mkOption types;
            cfg = config.tv.volume;
        in {
            options.tv.volume = {
                mode = mkOption {
                    type = types.enum ["local" "cec"];
                    default = "local";
                };
                cec = {
                    target = mkOption {
                        type = types.enum ["auto" "audio" "tv"];
                        default = "auto";
                    };
                    fallback = mkOption {
                        type = types.bool;
                        default = true;
                    };
                    device = mkOption {
                        type = types.nullOr types.path;
                        default = null;
                    };
                };
                keys = mkOption {
                    type = types.attrsOf (types.attrsOf types.str);
                    internal = true;
                    readOnly = true;
                    default = {
                        up = {
                            sym = "XF86AudioRaiseVolume";
                            cec = "volume-up";
                            wpctl = "set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+";
                        };
                        down = {
                            sym = "XF86AudioLowerVolume";
                            cec = "volume-down";
                            wpctl = "set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%-";
                        };
                        mute = {
                            sym = "XF86AudioMute";
                            cec = "mute";
                            wpctl = "set-mute @DEFAULT_AUDIO_SINK@ toggle";
                        };
                    };
                };
            };

            config.environment.etc."tv/sway.conf".text = lib.mkIf (cfg.mode == "local") (lib.concatMapAttrsStringSep "\n" (_: key: "bindsym --locked ${key.sym} exec wpctl ${key.wpctl}") cfg.keys);
        };
    };
}
