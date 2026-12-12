{
    name = "kiosk";

    enableOCR = true;

    nodes.machine = {
        config,
        lib,
        pkgs,
        aspects,
        ...
    }: let
        apps = rename:
            lib.mapAttrs (id: delay: {
                name = rename id "App ${lib.toUpper id}";
                description = "Window after ${toString delay} seconds";
                command = "${pkgs.coreutils}/bin/sleep ${toString delay}; exec ${pkgs.foot}/bin/foot --app-id=dummy-${id}";
            }) {
                a = 0;
                b = 0;
                c = 10;
            };
        remoteDevice = pkgs.writers.writePython3Bin "remote-device" {
            libraries = [pkgs.python3Packages.evdev];
            flakeIgnore = ["E501"];
        } (builtins.readFile ./remote-device.py);
    in {
        imports = with aspects; [kiosk remote vm-logs];
        tv.vmLogs.hostDir = "$TMPDIR/vm-logs";
        virtualisation.qemu.options = ["-vga none -device virtio-gpu-pci"];
        environment.sessionVariables.WLR_RENDERER = "pixman";
        tv.apps = lib.mkForce (apps (_: name: name));
        tv.launcher.apps = lib.attrNames config.tv.apps;
        specialisation = {
            reloaded.configuration = {
                tv = {
                    apps = lib.mkOverride 40 (apps (id: name:
                        if id == "a"
                        then "Renamed A"
                        else name));
                    launcher = {
                        clock.dateFormat = "Week %V";
                        shell = pkgs.runCommand "launcher-shell-marked" {} ''
                            cp -r ${config.tv.launcher.package.shell} $out
                            chmod -R u+w $out
                            substituteInPlace $out/launcher/Clock.qml --replace-fail 'text: Daemon.clock?.date ?? ""' 'text: "Reloaded " + (Daemon.clock?.date ?? "")'
                        '';
                    };
                };
                environment.etc."tv/sway.conf".text = lib.mkAfter "seat * hide_cursor 7000";
            };
            broken.configuration.tv.launcher.shell = pkgs.runCommand "launcher-shell-broken" {} ''
                cp -r ${config.tv.launcher.package.shell} $out
                chmod -R u+w $out
                echo "this is not QML {" >> $out/shell.qml
            '';
        };
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        boot.kernelModules = ["uinput"];
        environment.systemPackages = [remoteDevice];
        services.pipewire.extraConfig.pipewire."10-null-sink"."context.objects" = [
            {
                factory = "adapter";
                args = {
                    "factory.name" = "support.null-audio-sink";
                    "node.name" = "null-sink";
                    "media.class" = "Audio/Sink";
                    "audio.position" = ["FL" "FR"];
                };
            }
        ];
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        inherit (nodes.machine.nixpkgs.pkgs) lib;
        env = nodes.machine.environment;
        sock = env.sessionVariables.SWAYSOCK;
        swayConf = env.etc."tv/sway.conf".source;
        key = name: "KEY_" + lib.toUpper name;
        runtimeDir = "/run/user/${toString nodes.machine.users.users.tv.uid}";
    in ''
        import json
        import pathlib

        def swaymsg(*args):
            return machine.succeed("su tv -c 'swaymsg -s ${sock} " + " ".join(args) + "'")

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def app_ids(node):
            if node.get("app_id"):
                yield node["app_id"]
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from app_ids(child)

        def wait_focused(app_id, seconds=10):
            def check(_):
                return app_id in focused_ids()
            retry(check, timeout_seconds=seconds)

        def tv_run(cmd):
            return f"su tv -c 'XDG_RUNTIME_DIR=${builtins.dirOf sock} WAYLAND_DISPLAY=wayland-1 {cmd}'"

        def wpctl(*args):
            return machine.succeed("su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} wpctl " + " ".join(args) + "'").strip()

        def volume():
            return wpctl("get-volume @DEFAULT_AUDIO_SINK@")

        def tv_launch(app_id):
            machine.succeed(tv_run(f"tv-launch {app_id}"))

        def press(key, seconds=0.1):
            machine.succeed(f"echo {key} {seconds} > /tmp/remote.fifo")

        def press_home():
            press("${key nodes.machine.tv.remote.home}")

        def focused_ids():
            return list(focused(json.loads(swaymsg("-t get_tree"))))

        def count_windows(prefix):
            return sum(a.startswith(prefix) for a in app_ids(json.loads(swaymsg("-t get_tree"))))

        machine.succeed("logger vm-logs-system-marker")
        machine.succeed("echo vm-logs-user-marker | su tv -c systemd-cat")
        def exported(_):
            log = pathlib.Path(machine.state_dir, "vm-logs", "journal.log").read_text()
            return "vm-logs-system-marker" in log and "vm-logs-user-marker" in log
        retry(exported, timeout_seconds=30)

        machine.wait_for_file("${sock}")
        bars = json.loads(swaymsg("-t get_bar_config"))
        assert bars == [], f"no bar expected, got {bars}"
        machine.fail("pgrep -u tv swaybar")
        cfg = machine.succeed("cat ${swayConf}")
        assert "hide_cursor 3000" in cfg
        assert "default_border none" in cfg
        assert "xcursor_theme Bibata-Modern-Ice 48" in cfg
        user_env = machine.succeed("systemctl --user --machine=tv@.host show-environment")
        assert "XCURSOR_THEME=Bibata-Modern-Ice" in user_env, user_env
        assert "XCURSOR_SIZE=48" in user_env, user_env
        machine.succeed("test -f /run/current-system/sw/share/icons/Bibata-Modern-Ice/cursors/left_ptr")

        def unit_pid(unit):
            return machine.succeed(f"systemctl --user --machine=tv@.host show -p MainPID --value {unit}").strip()

        def launcher_pid():
            return unit_pid("tv-launcher")

        def restarts(unit):
            old_pid = unit_pid(unit)
            machine.succeed(f"systemctl --user --machine=tv@.host kill -s KILL {unit}")
            retry(lambda _: unit_pid(unit) not in ("0", old_pid), timeout_seconds=10)

        wait_focused("tv.launcher")
        machine.wait_for_text("App A")
        machine.screenshot("launcher")
        restarts("tv-launcher")
        wait_focused("tv.launcher")
        restarts("tv-launcherd")
        wait_focused("tv.launcher")

        keyd = machine.succeed("cat /etc/keyd/remote.conf")
        assert "1915:1001" in keyd
        for line in ["back=timeout(esc, 800, homepage)", "power=timeout(power, 800, wakeup)", "volumeup=volumeup", "volumedown=volumedown"]:
            assert line in keyd, line
        assert "mute" not in keyd
        assert "HandlePowerKey=ignore" in machine.succeed("cat /etc/systemd/logind.conf")
        assert "KEYBOARD_KEY_c0041=enter" in machine.succeed("systemd-hwdb query evdev:input:b0003v1915p1001")

        machine.succeed("mkfifo /tmp/remote.fifo")
        machine.succeed("systemd-run --unit=remote-device remote-device /tmp/remote.fifo")
        machine.wait_until_succeeds("journalctl -u keyd | grep -q \"DEVICE: match.*1915:1001\"")

        machine.wait_until_succeeds("su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} wpctl inspect @DEFAULT_AUDIO_SINK@' | grep -q null-sink", timeout=30)
        before = volume()
        press("KEY_VOLUMEDOWN")
        retry(lambda _: volume() != before, timeout_seconds=10)
        press("KEY_VOLUMEUP")
        retry(lambda _: volume() == before, timeout_seconds=10)
        press("KEY_MUTE")
        retry(lambda _: "MUTED" in volume(), timeout_seconds=10)
        press("KEY_MUTE")

        tv_launch("a")
        wait_focused("dummy-a")
        press_home()
        wait_focused("tv.launcher")
        tv_launch("a")
        wait_focused("dummy-a")
        press("${key nodes.machine.tv.remote.back}", 1.2)
        wait_focused("tv.launcher")
        tv_launch("a")
        wait_focused("dummy-a")
        press("${key nodes.machine.tv.remote.back}", 0.1)
        machine.sleep(2)
        assert "dummy-a" in focused_ids()
        press_home()
        wait_focused("tv.launcher")

        machine.send_key("ret")
        wait_focused("dummy-a")
        press_home()
        wait_focused("tv.launcher")
        press_home()
        wait_focused("tv.launcher")
        machine.send_key("right")
        machine.send_key("ret")
        machine.send_key("ret")
        wait_focused("dummy-b")
        assert count_windows("dummy-b") == 1
        machine.succeed("systemctl --user --machine=tv@.host kill -s KILL tv-app-b")
        wait_focused("tv.launcher")
        tv_launch("a")
        wait_focused("dummy-a")
        machine.fail(tv_run("tv-launch nope"))
        assert "dummy-a" in focused_ids()

        def frozen(app):
            return "frozen 1" in machine.succeed(f"cat /sys/fs/cgroup$(systemctl --user --machine=tv@.host show -p ControlGroup --value tv-app-{app})/app/cgroup.events")

        def tv_app(prop, app="a"):
            return machine.succeed(f"systemctl --user --machine=tv@.host show -p {prop} --value tv-app-{app}").strip()

        invocation = tv_app("InvocationID")
        tv_launch("a")
        assert tv_app("InvocationID") == invocation
        assert "dummy-a" in focused_ids()
        press_home()
        wait_focused("tv.launcher")

        def journal_since(cursor):
            return machine.succeed(f"journalctl --since @{cursor} -o cat")

        def starting_shown(_):
            return "Starting" in machine.get_screen_text()

        def at_card_c():
            for key in ["left", "left", "right", "right"]:
                machine.send_key(key)
            machine.sleep(1)

        machine.sleep(1)

        since = machine.succeed("date +%s").strip()
        machine.sleep(1)
        at_card_c()
        machine.send_key("ret")
        machine.send_key("ret")
        machine.send_key("ret")
        retry(starting_shown, timeout_seconds=5)
        machine.screenshot("starting-c")
        assert "tv.launcher" in focused_ids()
        wait_focused("dummy-c", 15)
        log = journal_since(since)
        assert log.count("Started tv-app:") == 1, log
        for failure in ["already loaded", "Failed to start transient"]:
            assert failure not in log, log
        assert count_windows("dummy-c") == 1

        press_home()
        wait_focused("tv.launcher")
        assert frozen("c")
        at_card_c()
        machine.send_key("ret")
        wait_focused("dummy-c", 3)
        assert not starting_shown(None)
        press_home()
        wait_focused("tv.launcher")
        machine.succeed("systemctl --user --machine=tv@.host thaw tv-app-c; systemctl --user --machine=tv@.host stop tv-app-c")
        at_card_c()
        machine.send_key("ret")
        retry(starting_shown, timeout_seconds=5)
        press_home()
        retry(lambda _: not starting_shown(None), timeout_seconds=10)
        machine.screenshot("starting-cleared")

        at_card_c()
        machine.send_key("ret")
        retry(starting_shown, timeout_seconds=5)
        machine.send_key("left")
        machine.send_key("ret")
        wait_focused("dummy-b")
        machine.sleep(11)
        assert "dummy-b" in focused_ids()
        assert count_windows("dummy-c") == 0
        assert tv_app("ActiveState", "b") == "active"
        assert "already loaded" not in journal_since(since)

        machine.succeed(tv_run("flock ${runtimeDir}/tv-launch.lock sleep 45") + " >/dev/null 2>&1 &")
        machine.sleep(2)
        status, out = machine.execute(tv_run("tv-launch a") + " 2>&1")
        assert status != 0 and "giving up on a" in out, (status, out)
        assert tv_app("ActiveState", "b") == "active"

        press_home()
        wait_focused("tv.launcher")
        pids = (unit_pid("tv-launcher"), unit_pid("tv-launcherd"))
        assert "hide_cursor 7000" not in swaymsg("-t get_config")
        machine.succeed("/run/current-system/specialisation/reloaded/bin/switch-to-configuration test")
        machine.wait_for_text("Renamed")
        machine.wait_for_text("Week")
        machine.wait_for_text("Reloaded")
        assert "seat * hide_cursor 7000" in json.loads(swaymsg("-t get_config"))["config"]
        machine.screenshot("reloaded")
        assert (unit_pid("tv-launcher"), unit_pid("tv-launcherd")) == pids, "reloading restarted the launcher"
        tv_launch("a")
        wait_focused("dummy-a")

        reloads = machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat").count("QML changed")
        machine.succeed("${nodes.machine.system.build.toplevel}/bin/switch-to-configuration test")
        retry(lambda _: machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat").count("QML changed") > reloads, timeout_seconds=15)
        machine.sleep(3)
        assert "dummy-a" in focused_ids(), focused_ids()
        assert tv_app("ActiveState") == "active" and not frozen("a")
        assert (unit_pid("tv-launcher"), unit_pid("tv-launcherd")) == pids, "reloading QML restarted the launcher"
        def shell_reloads():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcher.service -o cat").count("Reloading configuration")
        waiting = shell_reloads()
        press_home()
        wait_focused("tv.launcher")
        retry(lambda _: shell_reloads() > waiting, timeout_seconds=15)
        wait_focused("tv.launcher")
        assert (unit_pid("tv-launcher"), unit_pid("tv-launcherd")) == pids

        def shell_loads():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcher.service -o cat").count("Configuration Loaded")
        attempts, loads = shell_reloads(), shell_loads()
        machine.succeed("/run/current-system/specialisation/broken/bin/switch-to-configuration test")
        retry(lambda _: shell_reloads() > attempts, timeout_seconds=15)
        machine.sleep(2)
        assert shell_loads() == loads, "broken QML was loaded"
        wait_focused("tv.launcher")
        machine.succeed("${nodes.machine.system.build.toplevel}/bin/switch-to-configuration test")
        retry(lambda _: shell_loads() > loads, timeout_seconds=15)
        wait_focused("tv.launcher")
        machine.wait_for_text("App A")
        assert (unit_pid("tv-launcher"), unit_pid("tv-launcherd")) == pids
    '';
}
