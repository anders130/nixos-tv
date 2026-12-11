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
