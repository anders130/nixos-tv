{
    den.aspects.launcher.tiles.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (lib) mkOption types;
        inherit (import ./_types.nix lib) option color;
        app = {name, ...}: {
            options = {
                id = mkOption {
                    type = types.str;
                    default = name;
                    internal = true;
                };
                name = mkOption {type = types.str;};
                command = mkOption {type = types.str;};
                description = option types.str "";
                color = option (types.nullOr color) null;
                icon = option (types.nullOr types.path) null;
                background = option types.bool true;
            };
        };
        apps = types.attrsOf (types.submodule app);
        migrate = _: throw "tv.apps is an attribute set since launcher v2: write tv.apps.<id> = { name = ...; command = ...; } instead of a list of { id = ...; ... }, and list the apps in tv.launcher.apps";
        # An entry of tv.apps, or its id.
        entry = types.coercedTo types.str (id: config.tv.apps.${id} or (throw "tv.launcher.apps: no app \"${id}\" in tv.apps")) (types.addCheck types.attrs (app: app ? id && config.tv.apps ? ${app.id}))
            // {description = "an entry of tv.apps or its id";};
        ids = map (app: app.id) config.tv.launcher.apps;
    in {
        imports = [
            (lib.mkRemovedOptionModule ["tv" "launcher" "hide"] "List the apps to show in tv.launcher.apps instead.")
        ];

        options.tv = {
            apps = mkOption {
                type = types.coercedTo (types.listOf types.anything) migrate apps;
                default = {};
                description = ''
                    The apps that can be put on the launcher, by id. nixos-tv defines its built-in apps here
                    (youtube, moonfin, moonlight, zdf, phone, cast); an out-of-tree app adds its own entry.
                    Only the apps listed in `tv.launcher.apps` are installed.
                '';
            };
            launcher.apps = mkOption {
                type = types.listOf entry;
                default = [];
                example = lib.literalExpression "with config.tv.apps; [youtube moonfin moonlight phone cast]";
                description = ''
                    The apps on the launcher, in tile order (like `environment.systemPackages`: lists from several modules are concatenated).
                    A built-in app's background services and firewall ports exist only while it is listed.
                '';
            };
        };

        config.assertions = [
            {
                assertion = lib.allUnique ids;
                message = "tv.launcher.apps lists an app twice: ${toString ids}";
            }
        ];
    };
}
