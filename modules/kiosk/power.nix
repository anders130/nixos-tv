{
    den.aspects.power.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        inherit (lib) mkOption types;
        cfg = config.tv.power;
        user = config.users.users.tv;
        fifo = "/run/user/${toString user.uid}/tv-power.fifo";
        mode = "tv-standby";
        cpuUnit = "tv-standby-cpu.service";
        service = import ./_service.nix lib;
        tv-power = pkgs.callPackage ../../pkgs/tv-power.nix {
            sway = config.programs.sway.package;
            launcher = config.tv.launcher.package;
            settings = {
                inherit fifo mode;
                cec = if cfg.cec.enable then 1 else 0;
                device = toString cfg.cec.device;
                osdName = config.tv.cec.osdName;
                standbyOnTvOff = if cfg.standbyOnTvOff then 1 else 0;
                wakeOnTvOn = if cfg.wakeOnTvOn then 1 else 0;
                tvOffOnShutdown = if cfg.tvOffOnShutdown then 1 else 0;
                cpuUnit = lib.optionalString (cfg.standbyGovernor != null) cpuUnit;
                suspendAfter = lib.optionalString (cfg.suspendAfter != null) (toString (cfg.suspendAfter * 60));
                retry = 60;
                keys = lib.optionalString remoteKeys "${config.tv.launcher.package}/bin/tv-cec-keys ${remoteId}";
            };
        };
        remoteKeys = cfg.enable && cfg.cec.enable && config.tv.cec.remote.enable;
        # Typed as the USB remote, so keyd's remote mapping applies to them.
        remoteId =
            if config.tv.remote != null
            then config.tv.remote.ids
            else "0000:0000";
        power = lib.getExe tv-power;
        # The remote's keys as sway sees them (keyd and the hwdb remap
        # included): in standby each of them only wakes the box.
        wakeKeys = [
            "Return"
            "KP_Enter"
            "Escape"
            "BackSpace"
            "space"
            "Up"
            "Down"
            "Left"
            "Right"
            "Menu"
            "Multi_key"
            "XF86PowerOff"
            "XF86HomePage"
            "XF86Back"
            "XF86AudioRaiseVolume"
            "XF86AudioLowerVolume"
            "XF86AudioMute"
            "XF86AudioPlay"
            "XF86AudioPause"
            "XF86AudioStop"
            "XF86AudioPrev"
            "XF86AudioNext"
        ];
        # keyd turns a long press of the power key into this one.
        menuKey = "XF86WakeUp";
        bind = key: command: "bindsym --locked --inhibited --no-repeat ${key} exec ${power} ${command}";
        halt = ["reboot" "power-off"] ++ lib.optional (cfg.suspendAfter != null) "suspend";
        loginActions = lib.concatMap (a: ["org.freedesktop.login1.${a}" "org.freedesktop.login1.${a}-multiple-sessions" "org.freedesktop.login1.${a}-ignore-inhibit"]) halt;
        # After a hot-plug (another HDMI input, another TV) an adapter that
        # does not know its physical address (Pulse-Eight) gets it again
        # from the EDID. The compositor reads the new EDID only after the
        # hot-plug event, so this tries for a while; setting the address the
        # adapter already has changes nothing. A screen that is gone leaves
        # the address as it was (a TV that is off may hide its EDID).
        cecAddress = pkgs.writeShellApplication {
            name = "tv-cec-address";
            runtimeInputs = [pkgs.coreutils pkgs.gnugrep pkgs.v4l-utils];
            text =
                builtins.readFile ../../pkgs/tv-cec.sh
                + ''
                    for _ in $(seq 15); do
                        for adapter in /dev/cec[0-9]*; do
                            [[ -e $adapter ]] && cec_address_from_edid "$adapter" || true
                        done
                        sleep 1
                    done
                '';
        };
    in {
        options.tv.cec = {
            osdName = mkOption {
                type = types.strMatching ".{1,14}";
                default = "NixOS TV";
                description = "The name the TV shows for the box (CEC OSD name, at most 14 characters); used when the box claims its logical address.";
            };
            remote.enable = mkOption {
                type = types.bool;
                default = cfg.cec.enable;
                defaultText = lib.literalExpression "config.tv.power.cec.enable";
                description = "Use the TV's own remote over HDMI-CEC: its keys are typed as the USB remote's (needs tv.power.cec.enable).";
            };
        };

        options.tv.power = {
            enable = mkOption {
                type = types.bool;
                default = true;
                description = "Standby, wake, restart and shut down from the remote's power key and the launcher's power menu.";
            };
            cec = {
                enable = mkOption {
                    type = types.bool;
                    default = config.tv.volume.mode == "cec";
                    defaultText = lib.literalExpression ''config.tv.volume.mode == "cec"'';
                    description = "Switch the TV with the box over HDMI-CEC; without it standby only powers the outputs off.";
                };
                device = mkOption {
                    type = types.nullOr types.path;
                    default = config.tv.volume.cec.device;
                    defaultText = lib.literalExpression "config.tv.volume.cec.device";
                    description = "The CEC adapter; null picks the first /dev/cec* with a valid physical address.";
                };
            };
            standbyOnTvOff = mkOption {
                type = types.bool;
                default = true;
                description = "Go to standby when the TV goes to standby (a CEC <Standby>).";
            };
            wakeOnTvOn = mkOption {
                type = types.bool;
                default = true;
                description = "Wake when the TV switches to the box's input (CEC routing to its physical address).";
            };
            tvOffOnShutdown = mkOption {
                type = types.bool;
                default = true;
                description = "Send the TV to standby before Restart and Shut down.";
            };
            idleStandby = mkOption {
                type = types.nullOr types.ints.positive;
                default = null;
                description = "Minutes without input after which the box goes to standby (not while a video plays, which inhibits idle); null: never. The settings page may choose another value at run time (tv.settings).";
            };
            suspendAfter = mkOption {
                type = types.nullOr types.ints.unsigned;
                default = null;
                example = 30;
                description = "Minutes in standby after which the box suspends to RAM (0: right away); a key of the remote wakes it (USB wakeup is enabled for tv.remote), and the TV comes on with it. While suspended the box does not follow the TV over CEC (wakeOnTvOn, power status). null: never suspend; standby only powers the outputs off.";
            };
            standbyGovernor = mkOption {
                type = types.nullOr types.str;
                default = "powersave";
                description = "CPU frequency governor while in standby (the previous one comes back on wake); null leaves it alone.";
            };
            longPress = mkOption {
                type = types.ints.positive;
                default = 800;
                description = "Milliseconds the power key is held to open the power menu instead of toggling standby.";
            };
            package = mkOption {
                type = types.package;
                default = tv-power;
                readOnly = true;
                internal = true;
            };
        };

        config = lib.mkIf cfg.enable {
            assertions = [
                {
                    assertion = config.tv.cec.remote.enable -> cfg.cec.enable;
                    message = "tv.cec.remote.enable needs tv.power.cec.enable (tv-power follows the CEC bus).";
                }
            ];

            # tv-cec-keys types the TV remote's keys on a uinput keyboard.
            hardware.uinput.enable = lib.mkIf remoteKeys true;
            users.users.tv.extraGroups = lib.optional remoteKeys "uinput";

            environment = {
                systemPackages = [tv-power] ++ lib.optional cfg.cec.enable pkgs.v4l-utils;
                etc."tv/sway.conf".text = ''
                    ${bind "XF86PowerOff" "toggle"}
                    ${bind menuKey "menu"}
                    mode "${mode}" {
                    ${lib.concatMapStringsSep "\n" (key: "    ${bind key "wake"}") wakeKeys}
                        ${bind menuKey "menu"}
                    }
                '';
            };

            tv.launcher.json.power.enable = true;

            services = {
                logind.settings.Login = {
                    HandlePowerKey = "ignore";
                    HandlePowerKeyLongPress = "ignore";
                };
                keyd.keyboards.remote.settings.main = lib.mkIf (config.tv.remote != null) {
                    ${config.tv.remote.power} = lib.mkForce "timeout(power, ${toString cfg.longPress}, wakeup)";
                };
                # The kernel's own CEC key device (bus 0x1e) maps OK to
                # KEY_OK, which has no keysym; tv-cec-keys takes over.
                udev.extraRules = lib.mkMerge [
                    (lib.mkIf cfg.cec.enable (''
                        SUBSYSTEM=="cec", KERNEL=="cec[0-9]*", GROUP="video", MODE="0660"
                        # A hot-plug: tv-cec-address (above).
                        SUBSYSTEM=="drm", ACTION=="change", ENV{HOTPLUG}=="1", RUN+="${config.systemd.package}/bin/systemctl --no-block restart tv-cec-address.service"
                    ''
                    + lib.optionalString remoteKeys ''
                        SUBSYSTEM=="input", ATTRS{id/bustype}=="001e", ENV{LIBINPUT_IGNORE_DEVICE}="1"
                    ''))
                    # The remote wakes the box from suspend.
                    (lib.mkIf (cfg.suspendAfter != null && config.tv.remote != null) (let
                        ids = lib.splitString ":" config.tv.remote.ids;
                    in ''
                        ACTION=="add", SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", ATTR{idVendor}=="${lib.elemAt ids 0}", ATTR{idProduct}=="${lib.elemAt ids 1}", TEST=="power/wakeup", ATTR{power/wakeup}="enabled"
                    ''))
                ];
            };

            # Restart, Shut down and Suspend (logind), and the standby governor unit,
            # for the kiosk user only; nothing else.
            security.polkit = {
                enable = true;
                extraConfig = ''
                    polkit.addRule(function (action, subject) {
                        if (subject.user != "${user.name}")
                            return polkit.Result.NOT_HANDLED;
                        if (${builtins.toJSON loginActions}.indexOf(action.id) >= 0)
                            return polkit.Result.YES;
                        if (action.id == "org.freedesktop.systemd1.manage-units"
                            && action.lookup("unit") == "${cpuUnit}"
                            && (action.lookup("verb") == "start" || action.lookup("verb") == "stop"))
                            return polkit.Result.YES;
                        return polkit.Result.NOT_HANDLED;
                    });
                '';
            };

            systemd = {
                # Runs when the system has resumed (ordered after the sleep).
                services.tv-resume = lib.mkIf (cfg.suspendAfter != null) {
                    description = "Wake the TV box after a suspend";
                    wantedBy = ["suspend.target"];
                    after = ["suspend.target"];
                    serviceConfig = {
                        Type = "oneshot";
                        # Also started after a suspend that failed; then the
                        # box stays in standby.
                        ExecCondition = pkgs.writeShellScript "tv-suspended" ''
                            [ "$(${config.systemd.package}/bin/systemctl show -P Result systemd-suspend.service)" = success ]
                        '';
                        ExecStart = "-${power} resumed";
                    };
                };
                services.tv-cec-address = lib.mkIf cfg.cec.enable {
                    description = "CEC physical address from the screen's EDID after a hot-plug";
                    serviceConfig = {
                        Type = "oneshot";
                        ExecStart = lib.getExe cecAddress;
                        # A new hot-plug restarts it.
                        SuccessExitStatus = "SIGTERM";
                    };
                };
                services.tv-standby-cpu = lib.mkIf (cfg.standbyGovernor != null) {
                    description = "CPU governor ${cfg.standbyGovernor} while the TV box is in standby";
                    serviceConfig = {
                        Type = "oneshot";
                        RemainAfterExit = true;
                        RuntimeDirectory = "tv-standby-cpu";
                    };
                    script = ''
                        for policy in /sys/devices/system/cpu/cpufreq/policy*; do
                            [ -w "$policy/scaling_governor" ] || continue
                            cat "$policy/scaling_governor" > "$RUNTIME_DIRECTORY/''${policy##*/}"
                            echo ${cfg.standbyGovernor} > "$policy/scaling_governor" || true
                        done
                    '';
                    preStop = ''
                        for saved in "$RUNTIME_DIRECTORY"/policy*; do
                            [ -e "$saved" ] || continue
                            cat "$saved" > "/sys/devices/system/cpu/cpufreq/''${saved##*/}/scaling_governor" || true
                        done
                    '';
                };
                user.services = {
                    tv-power = service "1s" {
                        description = "Standby, wake, restart and shut down";
                        serviceConfig.ExecStart = "${power} daemon";
                    };
                    tv-launcherd.path = [tv-power];
                };
            };
        };
    };
}
