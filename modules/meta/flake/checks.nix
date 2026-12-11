{
    den,
    inputs,
    lib,
    ...
}: let
    inherit (inputs) self;
    tests = ../../../tests;
in {
    perSystem = {pkgs, ...}: let
        launcherd = pkgs.callPackage ../../../pkgs/tv-launcherd.nix {};
        keyboard = pkgs.callPackage ../../../pkgs/tv-keyboard.nix {};
    in {
        checks =
            {
                tv-launcherd = launcherd;
                tv-launcherd-lint = launcherd.lint;
                tv-keyboard = keyboard;
                tv-keyboard-lint = keyboard.lint;
                # Grids generated from xkeyboard-config: the generator still
                # works, de matches the old hand-written grid, cz and fr get a
                # row of their own for the letters of the digit row.
                tv-keyboard-layouts = let
                    grid = keyboard.layoutFor;
                in
                    pkgs.runCommand "tv-keyboard-layouts" {nativeBuildInputs = [pkgs.jq];} ''
                        for f in ${grid "us" ""} ${grid "de" "nodeadkeys"} ${grid "gb" ""} ${grid "ru" ""} ${grid "us" "dvorak"}; do
                            jq -e '.letters | length == 3' "$f" > /dev/null
                        done
                        for f in ${grid "cz" ""} ${grid "fr" ""}; do
                            jq -e '.letters | length == 4' "$f" > /dev/null
                        done
                        jq -e '.letters == ["qwertzuiopü", "asdfghjklöä", "yxcvbnmß"]' ${grid "de" ""} > /dev/null
                        touch $out
                    '';
            }
            // lib.genAttrs ["vm-logs-dir" "launcher-settings"] (name: import (tests + "/${name}.nix") {inherit pkgs self;})
            // lib.genAttrs ["cast" "idle" "keyboard" "keyboard-phone" "kiosk" "launch" "launcher-look" "moonfin" "moonfin-keyboard" "moonlight" "phone" "power" "settings" "volume" "wallpaper" "youtube" "zdf"] (name:
                pkgs.testers.runNixOSTest {
                    imports = [(tests + "/${name}.nix")];
                    node.specialArgs = {
                        inherit self;
                        aspects = lib.mapAttrs (_: den.lib.aspects.resolve "nixos") den.aspects;
                    };
                });
    };
}
