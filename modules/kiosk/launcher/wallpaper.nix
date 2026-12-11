{
    den.aspects.launcher.wallpaper.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (lib) mkOption types;
        inherit (import ./_types.nix lib) option interval;
        prefix = ["tv" "launcher" "wallpaper"];
        nature = import ./_nature.nix;
        kind = name: options:
            types.submodule {
                options =
                    options
                    // {
                        type = mkOption {type = types.enum [name];};
                    };
            };
        kinds = {
            wikimedia = kind "wikimedia" {
                kind = option (types.enum ["category" "potd"]) "category";
                categories = option (types.listOf types.str) (map (topic: "Featured pictures of ${topic}") nature.topics);
                days = option (types.ints.between 1 50) 30;
                limit = option types.ints.positive 50;
                minWidth = option types.ints.unsigned 1920;
                minAspect = option types.numbers.nonnegative 1.45;
                exclude = option (types.listOf types.str) nature.exclude;
            };
            local = kind "local" {
                path = mkOption {type = types.path;};
            };
        };
        names = lib.concatMapStringsSep " or " (name: ''"${name}"'') (lib.attrNames kinds);
        source = lib.mkOptionType {
            name = "wallpaperSource";
            description = "wallpaper source: an attribute set with type = ${names}";
            check = value: lib.isAttrs value && kinds ? ${value.type or ""};
            merge = loc: defs: kinds.${(lib.head defs).value.type}.merge loc defs;
            getSubOptions = prefix: lib.mapAttrs' (name: kind: lib.nameValuePair "<${name}>" (kind.getSubOptions (prefix ++ ["<${name}>"]))) kinds;
        };
        removed = [["source"] ["wikimedia"] ["local"] ["cacheSize"]];
        moved ="tv.launcher.wallpaper.sources replaces the single source: write sources = [ { type = \"wikimedia\"; kind = \"potd\"; days = 30; } { type = \"local\"; path = ./pictures; } ]; the cache size is tv.launcher.wallpaper.cache.size";
    in {
        imports = map (path: lib.mkRemovedOptionModule (prefix ++ path) moved) removed;

        config.tv.launcher.json.wallpaper = removeAttrs config.tv.launcher.wallpaper (map lib.head removed);

        options.tv.launcher.wallpaper = {
            enable = option types.bool true;
            sources = option (types.listOf source) [{type = "wikimedia";}];
            mode = option (types.enum ["random" "sequential" "daily"]) "random";
            interval = option interval "10min";
            attribution = option types.bool true;
            cache.size = option types.ints.positive 200;
            userAgent = mkOption {
                type = types.strMatching "[^\r\n]*" // {description = "single-line string";};
                default = "nixos-tv-launcher/${config.tv.launcher.package.version} (personal TV launcher)";
                defaultText = lib.literalExpression ''"nixos-tv-launcher/''${config.tv.launcher.package.version} (personal TV launcher)"'';
            };
        };
    };
}
