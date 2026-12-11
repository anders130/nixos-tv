{
    den.aspects.launcher.tiles.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (lib) mkOption types;
        inherit (import ./_types.nix lib) option color;
        app = {
            options = {
                name = mkOption {type = types.str;};
                command = mkOption {type = types.str;};
                description = option types.str "";
                color = option (types.nullOr color) null;
                icon = option (types.nullOr types.path) null;
                order = option types.int 100;
                background = option types.bool true;
            };
        };
        apps = types.attrsOf (types.submodule app);
        migrate = _: throw "tv.apps is an attribute set since launcher v2: write tv.apps.<id> = { name = ...; command = ...; order = ...; } instead of a list of { id = ...; ... }";
        before = a: b:
            if a.order == b.order
            then a.id < b.id
            else a.order < b.order;
    in {
        options.tv = {
            apps = option (types.coercedTo (types.listOf types.anything) migrate apps) {};
            launcher = {
                hide = option (types.listOf types.str) [];
                apps = mkOption {
                    type = types.listOf types.attrs;
                    readOnly = true;
                    internal = true;
                    default = lib.sort before (lib.mapAttrsToList (id: app: {inherit id;} // app) (removeAttrs config.tv.apps config.tv.launcher.hide));
                };
            };
        };
    };
}
