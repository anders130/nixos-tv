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
                # nixosModules.default in a plain nixosSystem (no den), as a
                # flake that imports this one uses it: it evaluates, the
                # launcher shows the listed apps in list order, and an app
                # that is not listed has no service.
                nixos-module = let
                    system = inputs.nixpkgs.lib.nixosSystem {
                        modules = [
                            self.nixosModules.default
                            {
                                nixpkgs.hostPlatform = pkgs.stdenv.hostPlatform.system;
                                boot.loader.grub.device = "nodev";
                                fileSystems."/" = {
                                    device = "/dev/vda";
                                    fsType = "ext4";
                                };
                                system.stateVersion = "26.11";
                                tv.launcher.apps = ["moonlight" "youtube"];
                            }
                        ];
                    };
                    inherit (system) config;
                    ids = map (app: app.id) config.tv.launcher.apps;
                    services = config.systemd.user.services;
                    expect = name: ok: lib.throwIfNot ok "nixos-module: ${name}" null;
                in
                    builtins.deepSeq [
                        (expect "the listed apps in list order" (ids == ["moonlight" "youtube"]))
                        (expect "no cast or phone service" (!(services ? tv-cast-renderer || services ? tv-phone-receiver)))
                        (expect "no time zone of our own" (config.time.timeZone == null))
                    ]
                    (pkgs.runCommand "nixos-module" {toplevel = builtins.unsafeDiscardStringContext config.system.build.toplevel.drvPath;} "echo $toplevel > $out");
                # The template's hosts (templates/default, module lists as in
                # its flake.nix) evaluate against this flake, the PC with its
                # disk image.
                template = let
                    template = ../../../templates/default;
                    common = [self.nixosModules.default self.nixosModules.remote (template + "/common.nix")];
                    pc = inputs.nixpkgs.lib.nixosSystem {
                        modules =
                            common
                            ++ [
                                self.nixosModules.pc
                                self.nixosModules.pc-image
                                (template + "/pc.nix")
                            ];
                    };
                    living-room = inputs.nixos-raspberrypi.lib.nixosSystem {
                        specialArgs = {inherit (inputs) nixos-raspberrypi;};
                        modules =
                            common
                            ++ [
                                self.nixosModules.raspberry
                                inputs.nixos-raspberrypi.nixosModules.raspberry-pi-5.base
                                inputs.nixos-raspberrypi.nixosModules.raspberry-pi-5.display-vc4
                                (template + "/living-room.nix")
                            ];
                    };
                    drv = system: builtins.unsafeDiscardStringContext system.config.system.build.toplevel.drvPath;
                in
                    pkgs.runCommand "template" {
                        pc = drv pc;
                        pcImage = builtins.unsafeDiscardStringContext pc.config.system.build.image.drvPath;
                        livingRoom = drv living-room;
                        # Hardware HEVC: mpv against the Pi's FFmpeg.
                        livingRoomHevc = drv (living-room.extendModules {modules = [{tv.raspberry.hevc.enable = true;}];});
                    } "echo $pc $pcImage $livingRoom $livingRoomHevc > $out";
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
            // lib.genAttrs ["vm-logs-dir" "launcher-settings" "pc-image"] (name: import (tests + "/${name}.nix") {inherit pkgs self;})
            // lib.genAttrs ["cast" "cec-pulse8" "display-output" "idle" "keyboard" "keyboard-phone" "kiosk" "launch" "launcher-look" "moonfin" "moonfin-keyboard" "moonlight" "phone" "power" "settings" "suspend" "volume" "wallpaper" "youtube" "zdf"] (name:
                pkgs.testers.runNixOSTest {
                    imports = [(tests + "/${name}.nix")];
                    node.specialArgs = {
                        inherit self;
                        aspects = lib.mapAttrs (_: den.lib.aspects.resolve "nixos") den.aspects;
                    };
                });
    };
}
