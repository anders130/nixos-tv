{
    den.aspects.moonfin.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        moonfin = pkgs.callPackage ../../pkgs/moonfin.nix {};
        prefs = {
            "flutter.pref_interface_layout" = "tv";
            "flutter.window_fullscreen" = true;
            "flutter.pref_keyboard_style" = "native";
        };
        exports = lib.concatStrings (lib.mapAttrsToList (name: value: "export ${name}=${lib.escapeShellArg value}\n") config.tv.moonfin.environment);
        launch = pkgs.writeShellApplication {
            name = "moonfin-tv";
            runtimeInputs = [pkgs.jq];
            text = ''
                prefs="''${XDG_DATA_HOME:-$HOME/.local/share}/${moonfin.appId}/shared_preferences.json"
                forced=${lib.escapeShellArg (builtins.toJSON prefs)}
                mkdir -p "$(dirname "$prefs")"
                jq -e --argjson tv "$forced" '. + $tv' "$prefs" > "$prefs.tmp" 2>/dev/null || echo "$forced" > "$prefs.tmp"
                mv "$prefs.tmp" "$prefs"
                ${exports}exec ${lib.getExe moonfin}
            '';
        };
    in {
        options.tv.moonfin.environment = lib.mkOption {
            type = lib.types.attrsOf lib.types.str;
            default = {};
        };

        config.tv = {
            apps.moonfin = {
                name = "Moonfin";
                command = lib.getExe launch;
                description = "Jellyfin, Emby and Plex in one TV client";
                color = "#2E2A78";
                icon = "${moonfin}/share/pixmaps/${moonfin.appId}.png";
            };
            keyboard = {
                hidePreview = [moonfin.appId];
                # Its TV dialogs take Backspace as Back, even in a field.
                backspaceIsBack = [moonfin.appId];
            };
        };
    };
}
