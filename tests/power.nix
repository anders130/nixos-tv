{
    name = "power";

    nodes.machine = {
        config,
        lib,
        pkgs,
        aspects,
        ...
    }: let
        remoteDevice = pkgs.writers.writePython3Bin "remote-device" {
            libraries = [pkgs.python3Packages.evdev];
            flakeIgnore = ["E501"];
        } (builtins.readFile ./remote-device.py);
        app = id: {
            name = "App ${lib.toUpper id}";
            command = "${pkgs.foot}/bin/foot --app-id=dummy-${id}";
        };
    in {
        imports = with aspects; [kiosk remote];
        tv = {
            volume.mode = "cec";
            launcher.apps = ["a" "b"];
            apps = lib.mkForce {
                a = app "a";
                b = app "b";
            };
            launcher.wallpaper.enable = false;
        };
        virtualisation = {
            memorySize = 3072;
            qemu.options = ["-vga none -device virtio-gpu-pci"];
        };
        environment = {
            sessionVariables.WLR_RENDERER = "pixman";
            systemPackages = [remoteDevice];
        };
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        boot = {
            kernelModules = ["uinput" "vivid"];
            extraModulePackages = [(config.boot.kernelPackages.callPackage ../pkgs/vivid.nix {})];
            extraModprobeConfig = "options vivid n_devs=1 num_inputs=1 input_types=0x03 num_outputs=1 output_types=0x01";
        };
        # The emulated TV (vivid's HDMI input) and a log of what it receives,
        # kept on disk across the restart.
        systemd.services = {
            hdmi-sink = {
                description = "Emulated TV on vivid's HDMI input";
                wantedBy = ["multi-user.target"];
                before = ["greetd.service"];
                path = [pkgs.v4l-utils];
                serviceConfig = {
                    Type = "oneshot";
                    RemainAfterExit = true;
                };
                script = ''
                    until [ -e /dev/video0 ] && [ -e /dev/cec1 ]; do sleep 0.1; done
                    v4l2-ctl -d /dev/video0 -c hdmi_000_0_is_connected_to=2
                    cec-ctl -s -a vivid-000-vid-cap0 --tv --cec-version-1.4 -o Sink
                '';
            };
            sink-monitor = {
                wantedBy = ["multi-user.target"];
                after = ["hdmi-sink.service"];
                before = ["greetd.service"];
                path = [pkgs.v4l-utils pkgs.coreutils];
                script = "exec stdbuf -oL cec-ctl -s -a vivid-000-vid-cap0 -m >> /var/lib/cec.log";
            };
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
    in ''
        import datetime
        import json
        import re
        import time

        sink = "-a vivid-000-vid-cap0"

        def swaymsg(*args):
            return machine.succeed("su tv -c 'swaymsg -s ${sock} " + " ".join(args) + "'")

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def focused_app():
            return list(focused(json.loads(swaymsg("-t get_tree"))))

        def wait_focused(app_id):
            retry(lambda _: app_id in focused_app(), timeout_seconds=30)

        def powered():
            outputs = json.loads(swaymsg("-t get_outputs"))
            return [o["power"] for o in outputs if not o["name"].startswith("HEADLESS-")][0]

        def mode():
            return json.loads(swaymsg("-t get_binding_state"))["name"]

        def press(key, seconds=0.1):
            machine.succeed(f"echo {key} {seconds} > /tmp/remote.fifo")
            time.sleep(0.5)

        def tv_says(*args):
            machine.execute(f"cec-ctl -s {sink} " + " ".join(args))

        def log_mark():
            return len(machine.succeed("cat /var/lib/cec.log"))

        def received(since, opcode, sender="4"):
            log = machine.succeed("cat /var/lib/cec.log")[since:]
            return re.findall(rf"Received from .*? \({sender} to \d+\): {opcode} ", log)

        def power_log():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-power.service -o cat")

        def launches():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat").count("launch ")

        def unit(app, prop):
            return machine.execute(f"systemctl --user --machine=tv@.host show -p {prop} --value tv-app-{app}")[1].strip()

        def frozen(app):
            return "frozen 1" in machine.succeed(f"cat /sys/fs/cgroup{unit(app, 'ControlGroup')}/app/cgroup.events")

        def tv_launch(app):
            machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${builtins.dirOf sock} tv-launch {app}'")

        def ready():
            machine.wait_for_unit("hdmi-sink.service")
            machine.wait_for_file("${sock}")
            wait_focused("tv.launcher")
            retry(lambda _: "CEC power control on /dev/cec1" in power_log(), timeout_seconds=60)
            machine.succeed("rm -f /tmp/remote.fifo; mkfifo /tmp/remote.fifo")
            machine.succeed("systemd-run --unit=remote-device remote-device /tmp/remote.fifo")
            machine.wait_until_succeeds("journalctl -u keyd | grep -q \"DEVICE: match.*1915:1001\"")
            machine.sleep(3)

        ready()
        box = machine.succeed("cec-ctl -s -d /dev/cec1 -x").strip()
        assert re.fullmatch(r"[0-9a-f]\.[0-9a-f]\.[0-9a-f]\.[0-9a-f]", box), box
        assert received(0, "ACTIVE_SOURCE"), "the box claims the input at start"
        status = machine.succeed(f"cec-ctl -s {sink} -t 4 --give-device-power-status")
        assert "pwr-state: on" in status, status

        with subtest("the power key: standby turns the TV and the screen off and freezes the app"):
            tv_launch("a")
            wait_focused("dummy-a")
            mark = log_mark()
            press("KEY_POWER")
            retry(lambda _: not powered(), timeout_seconds=15)
            wait_focused("tv.launcher")
            retry(lambda _: frozen("a"), timeout_seconds=15)
            retry(lambda _: received(mark, "STANDBY"), timeout_seconds=10)
            assert mode() == "tv-standby"
            status = machine.succeed(f"cec-ctl -s {sink} -t 4 --give-device-power-status")
            assert "pwr-state: standby" in status, status

        with subtest("OK wakes, and only wakes"):
            mark = log_mark()
            before = launches()
            press("KEY_ENTER")
            try:
                retry(lambda _: powered(), timeout_seconds=15)
            except Exception:
                print(machine.execute("journalctl _SYSTEMD_USER_UNIT=tv-power.service -o cat; ps -ef --forest | grep -A3 tv-power; systemctl status tv-standby-cpu || true; journalctl -u polkit -o cat | tail; su tv -c 'swaymsg -s ${sock} -t get_outputs'")[1])
                raise
            retry(lambda _: received(mark, "ACTIVE_SOURCE"), timeout_seconds=10)
            assert received(mark, "IMAGE_VIEW_ON")
            assert mode() == "default"
            machine.sleep(2)
            assert launches() == before, "the waking OK reached the launcher"
            assert "tv.launcher" in focused_app()
            assert frozen("a")

        with subtest("the TV going to standby takes the box along, routing to it wakes it"):
            mark = log_mark()
            tv_says("-t 15 --standby")
            retry(lambda _: not powered(), timeout_seconds=15)
            assert "the TV went to standby" in power_log()
            assert not received(mark, "STANDBY"), "no standby back to a TV that is off"
            tv_says(f"-t 15 --set-stream-path phys-addr={box}")
            retry(lambda _: powered(), timeout_seconds=15)
            retry(lambda _: received(mark, "ACTIVE_SOURCE"), timeout_seconds=10)
            assert not received(mark, "IMAGE_VIEW_ON"), "the TV is on already"

        with subtest("the TV asks for the menu and the active source"):
            mark = log_mark()
            tv_says("-t 4 --menu-request menu-req=query")
            retry(lambda _: received(mark, "MENU_STATUS"), timeout_seconds=10)
            assert "menu-state: activated" in machine.succeed("cat /var/lib/cec.log")[mark:]
            tv_says("-t 15 --request-active-source")
            retry(lambda _: received(mark, "ACTIVE_SOURCE"), timeout_seconds=10)

        with subtest("the TV's remote: Right and Select open the second app, holding Back goes home"):
            before = launches()
            tv_says("-t 4 --user-control-pressed ui-cmd=right")
            tv_says("-t 4 --user-control-released")
            machine.sleep(1)
            tv_says("-t 4 --user-control-pressed ui-cmd=select")
            tv_says("-t 4 --user-control-released")
            wait_focused("dummy-b")
            assert launches() == before + 1
            for _ in range(5):
                tv_says("-t 4 --user-control-pressed ui-cmd=back")
                time.sleep(0.3)
            tv_says("-t 4 --user-control-released")
            wait_focused("tv.launcher")

        with subtest("holding the power key opens the power menu; Standby from it"):
            press("KEY_POWER", 1.2)
            machine.sleep(1)
            assert powered()
            press("KEY_ENTER")
            retry(lambda _: not powered(), timeout_seconds=15)
            assert "standby: requested" in power_log()
            press("KEY_UP")
            retry(lambda _: powered(), timeout_seconds=15)

        with subtest("Restart from the launcher's power menu, confirmed"):
            mark = log_mark()
            machine.sleep(1)
            press("KEY_UP")
            press("KEY_ENTER")
            press("KEY_DOWN")
            press("KEY_ENTER")
            machine.sleep(1)
            assert "restart" not in power_log(), "Restart needs a second OK"
            press("KEY_ENTER")
            machine.wait_for_shutdown(timeout=datetime.timedelta(seconds=120))
            machine.start()
            ready()
            journal = machine.succeed("journalctl -b -1 -o cat")
            assert "System is rebooting" in journal, "not a reboot"
            assert received(mark, "STANDBY"), "the TV goes to standby first"

        with subtest("Shut down from the launcher's power menu"):
            press("KEY_UP")
            press("KEY_ENTER")
            press("KEY_DOWN")
            press("KEY_DOWN")
            press("KEY_ENTER")
            press("KEY_ENTER")
            machine.wait_for_shutdown(timeout=datetime.timedelta(seconds=120))
            machine.start()
            machine.wait_for_unit("multi-user.target")
            assert "System is powering down" in machine.succeed("journalctl -b -1 -o cat")
    '';
}
