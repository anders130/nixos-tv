{
    den.aspects.vm-display.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (config.tv) display;
    in {
        options.tv.display = {
            width = lib.mkOption {
                type = lib.types.int;
                default = 2560;
            };
            height = lib.mkOption {
                type = lib.types.int;
                default = 1440;
            };
            scale = lib.mkOption {
                type = lib.types.float;
                default = 4.0 / 3.0;
            };
        };

        config.tv.ui.renderLoop = "basic";

        config.environment.etc."tv/sway.conf".text = lib.mkAfter ''
            output * mode --custom ${toString display.width}x${toString display.height}
            output * scale ${toString display.scale}
        '';
    };
}
