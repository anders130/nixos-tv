{
    den.aspects.keyboard.services.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.keyboard;
        inherit (config.users.users.tv) uid;
        etc = name: "/etc/${config.environment.etc.${name}.target}";
        qml = etc "tv/keyboard-shell";
        service = import ../_service.nix lib;
        socket.TV_KEYBOARD_SOCKET = "%t/tv-keyboard.sock";
        units = ["tv-keyboardd.service" "tv-keyboard.service"];
    in {
        config = lib.mkIf cfg.enable {
            systemd.user.services = {
                tv-keyboardd = service "1s" {
                    environment = socket;
                    serviceConfig = {
                        Type = "notify";
                        NotifyAccess = "main";
                        WatchdogSec = "10s";
                        ExecStart = lib.getExe cfg.package;
                    };
                };
                tv-keyboard = service "200ms" {
                    wants = ["tv-keyboardd.service"];
                    after = ["tv-keyboardd.service"];
                    environment =
                        socket
                        // config.tv.ui.environment
                        // {
                            QT_QPA_PLATFORM = "wayland";
                            QT_IM_MODULE = "compose";
                        };
                    serviceConfig.ExecStart = "${pkgs.quickshell}/bin/qs --path ${qml}";
                    # /etc/tv/keyboard-shell keeps its path across switches, so tie the unit to the QML in the store.
                    restartTriggers = [config.environment.etc."tv/keyboard-shell".source];
                };
            };

            system.activationScripts.tv-keyboard-restart = {
                deps = ["etc"];
                text = ''
                    seen=/run/tv-keyboard.generation
                    now="$(readlink -f ${etc "tv/keyboard.json"}) $(readlink -f ${qml})"
                    if [ "$(cat $seen 2>/dev/null)" != "$now" ]; then
                        if [ -e $seen ] && [ -S /run/user/${toString uid}/bus ]; then
                            ${pkgs.coreutils}/bin/timeout 10 ${config.systemd.package}/bin/systemctl --machine=tv@.host --user try-restart ${lib.concatStringsSep " " units} || echo "tv: keyboard restart failed" >&2
                        fi
                        echo "$now" > $seen
                    fi
                '';
            };
        };
    };
}
