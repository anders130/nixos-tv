{
    name = "moonlight";

    enableOCR = true;

    nodes.machine = {
        lib,
        pkgs,
        aspects,
        ...
    }: let
        python = name: file: lib.getExe (pkgs.writers.writePython3Bin name {
            libraries = [pkgs.python3Packages.evdev];
            flakeIgnore = ["E501"];
        } (builtins.readFile file));
    in {
        imports = with aspects; [kiosk remote vm-display];
        tv.launcher.apps = ["youtube" "moonfin" "moonlight" "zdf" "phone" "cast"];
        virtualisation = {
            memorySize = 4096;
            cores = 2;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=2560,yres=1440"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        boot.kernelModules = ["uinput"];
        systemd.services = {
            remote-device.serviceConfig.ExecStart = "${python "remote-device" ./remote-device.py} /tmp/remote.fifo";
            fake-sunshine = {
                wantedBy = ["multi-user.target"];
                serviceConfig.ExecStart = "${python "fake-sunshine" ./fake-sunshine.py} gaming-pc 6a1e4c1e-0b6c-4c39-9d3c-5e1f0c0ffee0";
            };
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        inherit (nodes.machine.nixpkgs) pkgs;
        inherit (pkgs) lib;
        inherit (pkgs.callPackage ../pkgs/moonlight.nix {}) appId;
        inherit (nodes.machine.tv) remote;
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        home = nodes.machine.users.users.tv.home;
        runtimeDir = builtins.dirOf sock;
        key = name: "KEY_" + lib.toUpper name;
        conf = "${home}/.config/Moonlight Game Streaming Project/Moonlight.conf";
        hosts = pkgs.writeText "hosts.ini" ''

            [hosts]
            1\hostname=gaming-pc
            1\uuid=6a1e4c1e-0b6c-4c39-9d3c-5e1f0c0ffee0
            1\manualaddress=127.0.0.1
            1\manualport=47989
            size=1
        '';
    in ''
        import json
        import re

        def windows(node):
            if node.get("app_id"):
                yield node
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from windows(child)

        def sway(kind):
            return json.loads(machine.succeed(f"su tv -c 'swaymsg -s ${sock} -t {kind}'"))

        def app_windows():
            return {w["app_id"]: w for w in windows(sway("get_tree"))}

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} DBUS_SESSION_BUS_ADDRESS=unix:path=${runtimeDir}/bus {cmd}'")

        def press(name, seconds=0.1):
            machine.succeed(f"echo {name} {seconds} > /tmp/remote.fifo")

        def on_screen(_):
            w = app_windows().get("${appId}")
            shown = any(ws["name"] == "app-moonlight" and ws["visible"] and not ws["output"].startswith("HEADLESS") for ws in sway("get_workspaces"))
            return w is not None and w["focused"] and w["fullscreen_mode"] == 1 and shown

        def at_launcher(_):
            ws = app_windows()
            return ws.get("tv.launcher", {}).get("focused", False) and "${appId}" not in ws

        def tile_running():
            state = machine.execute("systemctl --user --machine=tv@.host is-active tv-app-moonlight")[1].strip()
            return state in ("active", "activating", "deactivating", "reloading")

        def stopped():
            retry(at_launcher, timeout_seconds=30)
            retry(lambda _: not tile_running(), timeout_seconds=30)

        def launch():
            as_tv("tv-launch moonlight")
            retry(on_screen, timeout_seconds=120)

        machine.wait_for_file("${sock}")
        machine.succeed("mkfifo /tmp/remote.fifo")
        machine.systemctl("start remote-device")
        machine.wait_until_succeeds("journalctl -u keyd | grep -q \"DEVICE: match.*1915:1001\"")
        machine.wait_for_unit("fake-sunshine.service")
        retry(at_launcher, timeout_seconds=60)

        with subtest("the tile starts Moonlight fullscreen on the screen with the TV defaults"):
            launch()
            seeded = machine.succeed("cat '${conf}'")
            assert "videocfg=2" in seeded and "uidisplaymode=1" in seeded and "videodec=0" in seeded, seeded
            machine.wait_for_text(r"hardware accelerated video decoder")
            machine.send_key("ret", delay=1)
            machine.wait_for_text(r"Searching for compatible hosts")
            machine.screenshot("moonlight-computers")

        with subtest("Back asks to quit, OK quits to the launcher"):
            press("${key remote.back}")
            machine.wait_for_text(r"sure you want to quit")
            machine.screenshot("moonlight-quit")
            machine.send_key("ret", delay=1)
            stopped()

        with subtest("the seeded file belongs to the user: changes and known hosts stay"):
            machine.succeed("sed -i s/^videodec=0/videodec=2/ '${conf}'")
            machine.succeed("cat ${hosts} >> '${conf}'")
            launch()
            machine.wait_for_text(r"gaming-pc")
            conf = machine.succeed("cat '${conf}'")
            assert "videodec=2" in conf and "gaming-pc" in conf, conf

        with subtest("the arrows and OK pick the host and show the pairing PIN"):
            for k in ["right", "left", "ret"]:
                machine.send_key(k, delay=1)
            retry(lambda _: re.search(r"Please enter \d{4} on your host PC", machine.get_screen_text()), timeout_seconds=30)
            machine.screenshot("moonlight-pin")
            machine.succeed("journalctl -u fake-sunshine | grep -q 'request /pair'")

        with subtest("Back cancels the pairing and stays in Moonlight"):
            press("${key remote.back}")
            machine.sleep(2)
            assert "Please enter" not in machine.get_screen_text()
            assert on_screen(None) and tile_running()

        def screen_says(pattern):
            retry(lambda _: re.search(pattern, machine.get_screen_text()), timeout_seconds=30)

        with subtest("the remote Next key works as Tab in Moonlight: Settings and Add PC"):
            for _ in range(3):
                press("KEY_NEXTSONG")
                machine.sleep(1)
            machine.send_key("ret", delay=1)
            screen_says(r"Basic Settings|Resolution")
            machine.screenshot("moonlight-settings")
            press("${key remote.back}")
            screen_says(r"gaming-pc")
            press("KEY_NEXTSONG")
            machine.sleep(1)
            machine.send_key("ret", delay=1)
            screen_says(r"IP address of your host PC")
            machine.screenshot("moonlight-add-pc")
            press("${key remote.back}")
            machine.sleep(1)

        with subtest("Home returns to the launcher and stops Moonlight"):
            press("${key remote.home}")
            stopped()

        with subtest("holding Back returns to the launcher too"):
            launch()
            press("${key remote.back}", 1.2)
            stopped()
            machine.screenshot("launcher-after-back")
    '';
}
