{
    den.aspects.moonlight.settings.nixos = {
        config,
        lib,
        ...
    }: let
        codecs = {
            auto = 0;
            h264 = 1;
            hevc = 2;
        };
        auto = 0;
        maximized = 1;
        off = 0;
    in {
        options.tv.moonlight.codec = lib.mkOption {
            type = lib.types.enum (lib.attrNames codecs);
            default = "hevc";
        };

        config.environment.etc."tv/moonlight.conf".text = lib.generators.toINI {} {
            General = {
                width = 1920;
                height = 1080;
                fps = 60;
                videocfg = codecs.${config.tv.moonlight.codec};
                videodec = auto;
                uidisplaymode = maximized;
                capturesyskeys = off;
                quitAppAfter = false;
            };
        };
    };
}
