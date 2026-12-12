{
    name = "moonfin";

    enableOCR = true;

    nodes.machine = {aspects, ...}: {
        imports = with aspects; [kiosk vm-display];
        tv.launcher.apps = ["youtube" "moonfin" "moonlight" "zdf" "phone" "cast"];
        virtualisation = {
            memorySize = 4096;
            cores = 2;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=2560,yres=1080"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        inherit (nodes.machine.nixpkgs) pkgs;
        inherit (pkgs.callPackage ../pkgs/moonfin.nix {}) appId;
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        home = nodes.machine.users.users.tv.home;
        runtimeDir = builtins.dirOf sock;
        prefsFile = "${home}/.local/share/${appId}/shared_preferences.json";
        secretTool = "timeout 20 ${pkgs.libsecret}/bin/secret-tool";
    in ''
        import json

        def windows(node):
            if node.get("app_id"):
                yield node
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from windows(child)

        def window(app_id):
            tree = json.loads(machine.succeed("su tv -c 'swaymsg -s ${sock} -t get_tree'"))
            return next((w for w in windows(tree) if w["app_id"] == app_id), None)

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} DBUS_SESSION_BUS_ADDRESS=unix:path=${runtimeDir}/bus {cmd}'")

        def wait_session():
            machine.wait_for_file("${sock}")
            retry(lambda _: window("tv.launcher") is not None, timeout_seconds=60)

        wait_session()
        as_tv("echo -n kept | ${secretTool} store --label=tv-test tv-test token")
        machine.shutdown()
        machine.start()
        wait_session()
        assert as_tv("${secretTool} lookup tv-test token") == "kept"

        as_tv("mkdir -p $(dirname ${prefsFile})")
        def forced(_):
            try:
                prefs = json.loads(machine.succeed("cat ${prefsFile}"))
            except ValueError:
                return False
            return prefs.get("flutter.pref_interface_layout") == "tv"

        for corrupt in [": >", "echo garbage >"]:
            # Apps stay alive in the background: stop it so the launch runs
            # the wrapper (and its prefs repair) again.
            as_tv("systemctl --user stop tv-app-moonfin.service || true")
            as_tv(f"{corrupt} ${prefsFile}")
            as_tv("tv-launch moonfin")
            retry(forced, timeout_seconds=30)
        retry(lambda _: window("${appId}") is not None, timeout_seconds=120)
        machine.sleep(30)
        machine.succeed("systemctl --user --machine=tv@.host is-active tv-app-moonfin")
        moonfin = window("${appId}")
        assert moonfin["focused"], moonfin
        assert moonfin["fullscreen_mode"] == 1, moonfin
        machine.screenshot("moonfin")
        machine.send_key("ret")
        machine.sleep(5)
        machine.screenshot("moonfin-add-server")
        outputs = json.loads(machine.succeed("su tv -c 'swaymsg -s ${sock} -t get_outputs'"))
        assert [(o["current_mode"]["width"], o["current_mode"]["height"]) for o in outputs if not o["name"].startswith("HEADLESS-")] == [(${toString nodes.machine.tv.display.width}, ${toString nodes.machine.tv.display.height})], outputs
        machine.send_key("ret")
        machine.wait_for_text("Connect to Server")
        machine.send_key("ret")
        machine.wait_until_succeeds("su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} tv-keyboardd state' | grep -q '\"visible\":true'", timeout=30)
        machine.send_chars("http://jf.example:8096")
        machine.wait_for_text("jf.example:8096")
        machine.screenshot("moonfin-keyboard")
        for key in ["esc", "down", "ret"]:
            machine.send_key(key)
            machine.sleep(1)
        machine.wait_for_text("Unable to connect")
        machine.screenshot("moonfin-connect")
    '';
}
