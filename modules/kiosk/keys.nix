{
    den.aspects.keys.nixos = {
        config,
        lib,
        ...
    }: let
        remote = config.tv.remote;
        key = _: lib.mkOption {type = lib.types.str;};
        vendorProduct = lib.splitString ":" remote.ids;
        hwdbMatch = "evdev:input:b0003v${lib.toUpper (builtins.elemAt vendorProduct 0)}p${lib.toUpper (builtins.elemAt vendorProduct 1)}*";
    in {
        options.tv.remote = lib.mkOption {
            type = lib.types.nullOr (lib.types.submodule {
                options =
                    lib.genAttrs ["ids" "home" "back" "ok" "power" "volumeUp" "volumeDown"] key
                    // {
                        mute = lib.mkOption {
                            type = lib.types.nullOr lib.types.str;
                            default = null;
                        };
                    };
            });
            default = null;
        };

        config = lib.mkIf (remote != null) {
            services = {
                keyd = {
                    enable = true;
                    keyboards.remote = {
                        ids = [remote.ids];
                        settings.main =
                            {
                                ${remote.back} = "timeout(esc, 800, ${remote.home})";
                                ${remote.power} = "noop";
                                ${remote.volumeUp} = "volumeup";
                                ${remote.volumeDown} = "volumedown";
                            }
                            // lib.optionalAttrs (remote.mute != null) {${remote.mute} = "mute";};
                    };
                };
                udev.extraHwdb = ''
                    ${hwdbMatch}
                     KEYBOARD_KEY_${remote.ok}=enter
                '';
                logind.settings.Login.HandlePowerKey = "ignore";
            };
        };
    };
}
