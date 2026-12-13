{
    den.aspects.launcher.settings.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        inherit (lib) mkOption types;
        inherit (import ./_types.nix lib) toSeconds;
        cfg = config.tv.settings;
        launcher = config.tv.launcher.package;
        nm = config.networking.networkmanager;
        power = config.tv.power.enable or false;
        shows = section: cfg.enable && lib.elem section cfg.sections;
        all = ["wifi" "audio" "display" "standby" "screensaver" "about"];
        service = import ../_service.nix lib;
        # What NetworkManager lets the user tv do for the Wi-Fi section:
        # scan, connect and disconnect, add and remove system connections.
        nmActions = map (a: "org.freedesktop.NetworkManager.${a}") ["network-control" "wifi.scan" "settings.modify.system" "settings.modify.own"];
    in {
        options.tv.settings = {
            enable = mkOption {
                type = types.bool;
                default = true;
                description = "The launcher's settings page (the gear next to the clock).";
            };
            sections = mkOption {
                type = types.listOf (types.enum all);
                default = lib.optional nm.enable "wifi" ++ ["audio" "display"] ++ lib.optional power "standby" ++ ["screensaver" "about"];
                defaultText = lib.literalExpression ''lib.optional config.networking.networkmanager.enable "wifi" ++ [ "audio" "display" ] ++ lib.optional config.tv.power.enable "standby" ++ [ "screensaver" "about" ]'';
                description = ''
                    The sections of the settings page, in this order. A runtime choice (standby, screensaver, resolution) counts only while its section is listed; without it the NixOS option alone decides.
                '';
            };
        };

        config = {
            assertions = [
                {
                    assertion = shows "wifi" -> nm.enable;
                    message = "tv.settings.sections has \"wifi\", which needs NetworkManager (networking.networkmanager.enable).";
                }
            ];

            tv.launcher.json.settings = {
                inherit (cfg) enable sections;
                inherit power;
                idleStandby =
                    if power && config.tv.power.idleStandby != null
                    then config.tv.power.idleStandby
                    else 0;
                screensaver = {
                    inherit (config.tv.screensaver) enable;
                    delay = toSeconds config.tv.screensaver.delay;
                };
                display = {
                    inherit (config.tv.display) mode;
                    output = lib.toList (lib.defaultTo [] config.tv.display.output);
                };
                wifi.profiles = lib.mapAttrsToList (name: profile: profile.connection.id or name) nm.ensureProfiles.profiles;
                volume = config.tv.volume.mode;
            };

            # The screen (tv.display.output), and the saved choices of the
            # Display section, at sway's start and after every reload (which
            # brings back the configured mode first).
            environment.etc."tv/sway.conf".text = lib.mkAfter ''
                exec_always ${launcher}/bin/tv-settings display
            '';

            security.polkit = lib.mkIf (shows "wifi") {
                enable = true;
                extraConfig = ''
                    polkit.addRule(function (action, subject) {
                        if (subject.user == "${config.users.users.tv.name}"
                            && ${builtins.toJSON nmActions}.indexOf(action.id) >= 0)
                            return polkit.Result.YES;
                        return polkit.Result.NOT_HANDLED;
                    });
                '';
            };

            systemd.user.services = {
                tv-launcherd.path =
                    [pkgs.iproute2]
                    ++ lib.optional (shows "wifi") nm.package
                    ++ lib.optionals (shows "audio") [config.services.pipewire.package config.services.pipewire.wireplumber.package];
                # swayidle with the screensaver and standby timeouts of the
                # moment (tv-settings idle reads the runtime choices over the
                # NixOS options); restarted by tv-launcherd when they change.
                tv-idle = service "5s" {
                    description = "Screensaver and standby when idle";
                    environment = {
                        TV_SWAYIDLE = lib.getExe pkgs.swayidle;
                        TV_POWER = lib.optionalString power (lib.getExe config.tv.power.package);
                    };
                    serviceConfig.ExecStart = "${launcher}/bin/tv-settings idle";
                };
            };
        };
    };
}
