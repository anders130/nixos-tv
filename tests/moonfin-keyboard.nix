{
    name = "moonfin-keyboard";

    enableOCR = true;

    nodes.machine = {
        aspects,
        lib,
        ...
    }: {
        imports = with aspects; [kiosk vm-display];
        tv.launcher.apps = ["youtube" "moonfin" "moonlight" "zdf" "phone" "cast"];
        virtualisation = {
            memorySize = 6144;
            diskSize = 4096;
            cores = 4;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=2560,yres=1440"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        services.jellyfin.enable = true;
        systemd.user.services.tv-keyboard.environment.QT_QUICK_BACKEND = "software";
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
    in ''
        import json

        TV_RUNTIME = "${builtins.dirOf sock}"

        ${builtins.readFile ./keyboard.py}

        def shot(name):
            machine.sleep(2)
            machine.screenshot(name)

        def screen():
            return machine.get_screen_text()

        def hidden_preview(state):
            return state["preview"]["hidden"] and state["preview"]["before"] == "" and state["preview"]["after"] == ""

        with subtest("Jellyfin with a user tv/pw"):
            machine.wait_for_unit("jellyfin.service")
            machine.wait_for_open_port(8096)
            api = "curl -sf -H 'Content-Type: application/json' http://localhost:8096"
            machine.wait_until_succeeds(f"{api}/Startup/Configuration", timeout=120)
            machine.succeed(f"{api}/Startup/Configuration -d '{{\"UICulture\":\"en-US\",\"MetadataCountryCode\":\"US\",\"PreferredMetadataLanguage\":\"en\"}}'")
            machine.succeed(f"{api}/Startup/User")
            machine.succeed(f"{api}/Startup/User -d '{{\"Name\":\"tv\",\"Password\":\"pw\"}}'")
            machine.succeed(f"{api}/Startup/Complete -X POST")

        with subtest("server address with the system keyboard"):
            machine.wait_for_file("${sock}")
            machine.wait_until_succeeds("systemctl --user --machine=tv@.host is-active tv-keyboardd.service tv-keyboard.service", timeout=60)
            # An existing profile that still has Moonfin's own keyboard.
            prefs = "/home/tv/.local/share/org.moonfin.linux/shared_preferences.json"
            machine.succeed(f"mkdir -p $(dirname {prefs}) && echo '{{\"flutter.pref_keyboard_style\":\"docked\"}}' > {prefs} && chown -R tv /home/tv/.local")
            tv(machine, "tv-launch moonfin")
            machine.wait_for_text("Add Server", timeout=180)
            machine.sleep(5)
            machine.send_key("ret")
            machine.sleep(5)
            machine.send_key("ret")
            machine.wait_for_text("Connect to Server", timeout=120)
            machine.sleep(2)
            assert kb(machine)["mode"] == "off", "no field focused yet"
            machine.send_key("ret")
            wait_kb(machine, lambda s: s["visible"])
            assert hidden_preview(kb(machine)), kb(machine)["preview"]
            type_text(machine, "http")
            machine.send_chars("://localhost:80966")
            machine.wait_for_text("localhost:80966")
            # Moonfin takes a Backspace key as Back (it closed the keyboard):
            # the keyboard deletes through the input method instead, for its
            # own ⌫ and a real keyboard's Backspace alike.
            press(machine, "backspace")
            machine.sleep(2)
            assert kb(machine)["visible"], "⌫ keeps the keyboard open"
            machine.send_key("backspace")
            machine.sleep(2)
            assert kb(machine)["visible"], "Backspace keeps the keyboard open"
            machine.send_chars("6")
            machine.wait_for_text("localhost:8096")
            assert "80966" not in screen(), "both deleted a character"
            shot("moonfin-native-address")
            press(machine, "enter")
            wait_kb(machine, lambda s: s["mode"] == "dismissed")
            machine.send_key("down")
            wait_kb(machine, lambda s: s["mode"] == "off")
            machine.send_key("ret")
            machine.wait_for_text("Continue", timeout=60)

        with subtest("username and password with the system keyboard, then signed in"):
            machine.sleep(2)
            machine.send_key("ret")
            machine.wait_for_text("Quick Connect", timeout=60)
            machine.sleep(5)
            machine.send_key("right")
            machine.sleep(1)
            machine.send_key("ret")
            shot("moonfin-native-password-tab")
            machine.send_key("down")
            shot("moonfin-native-down")
            machine.send_key("up")
            shot("moonfin-native-up")
            machine.send_key("ret")
            wait_kb(machine, lambda s: s["visible"])
            type_text(machine, "tv")
            shot("moonfin-native-username")
            press(machine, "enter")
            wait_kb(machine, lambda s: not s["visible"])
            machine.sleep(2)
            if kb(machine)["mode"] != "shown":
                if kb(machine)["mode"] == "off":
                    machine.send_key("ret")
                else:
                    machine.send_key("down")
                    machine.sleep(1)
                    machine.send_key("ret")
            wait_kb(machine, lambda s: s["visible"])
            assert hidden_preview(kb(machine)), "no password in the preview"
            type_text(machine, "pw")
            shot("moonfin-native-password")
            press(machine, "enter")
            machine.sleep(2)
            if kb(machine)["mode"] != "off":
                machine.send_key("down")
                machine.sleep(1)
            machine.send_key("ret")
            machine.wait_until_succeeds("journalctl -u jellyfin | grep -q 'Authentication request for tv has succeeded'", timeout=60)
            machine.sleep(5)
            shot("moonfin-native-signed-in")
            assert json.loads(machine.succeed(f"cat {prefs}"))["flutter.pref_keyboard_style"] == "native"
    '';
}
