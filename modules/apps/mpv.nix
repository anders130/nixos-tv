{
    den.aspects.mpv.nixos = {lib, ...}: {
        options.tv.mpv = {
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
