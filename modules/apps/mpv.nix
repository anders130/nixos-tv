{
    den.aspects.mpv.nixos = {
        lib,
        pkgs,
        ...
    }: {
        options.tv.mpv = {
            # The mpv the tiles start (Phone, Cast).
            package = lib.mkOption {
                type = lib.types.package;
                default = pkgs.mpv;
                defaultText = lib.literalExpression "pkgs.mpv";
            };
            # Every mpv the tiles start (Phone, Cast).
            flags = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [];
            };
            # Buffering for players of files and network videos (Cast), as
            # mpv options without the dashes. Not for the Phone tile: a live
            # mirror plays what arrives, with no cache or readahead.
            cache = lib.mkOption {
                type = lib.types.attrsOf lib.types.str;
                default = {};
            };
        };
    };
}
