{
    den.aspects.cursor.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.cursor;
        # Only the one theme: the full Bibata package is ~320 MiB unpacked.
        theme = pkgs.runCommand "tv-cursor-${cfg.theme}" {} ''
            mkdir -p $out/share/icons
            cp -r ${cfg.package}/share/icons/${cfg.theme} $out/share/icons/
        '';
    in {
        options.tv.cursor = {
            package = lib.mkOption {
                type = lib.types.package;
                default = pkgs.bibata-cursors;
                defaultText = lib.literalExpression "pkgs.bibata-cursors";
                description = "Package providing the cursor theme under `share/icons/<theme>`.";
            };
            theme = lib.mkOption {
                type = lib.types.str;
                default = "Bibata-Modern-Ice";
                description = "Cursor theme for sway and every app (shown only while the remote is in mouse mode).";
            };
            size = lib.mkOption {
                type = lib.types.ints.positive;
                default = 48;
                description = "Cursor size in logical pixels; large enough to find from the couch.";
            };
        };

        config = {
            environment = {
                systemPackages = [theme];
                sessionVariables = {
                    XCURSOR_THEME = cfg.theme;
                    XCURSOR_SIZE = toString cfg.size;
                };
                etc."tv/sway.conf".text = lib.mkAfter ''
                    seat * xcursor_theme ${cfg.theme} ${toString cfg.size}
                    seat * hide_cursor when-typing enable
                '';
            };
        };
    };
}
