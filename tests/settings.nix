let
    password = "tvwifiok";
in {
    name = "settings";

    enableOCR = true;

    nodes.machine = {
        lib,
        pkgs,
        aspects,
        ...
    }: let
        # The fixture photo plus two generated ones, for the slideshow.
        pictures = pkgs.runCommand "screensaver-pictures" {nativeBuildInputs = [pkgs.imagemagick];} ''
            mkdir $out
            cp ${./fixtures/wallpaper}/* $out/
            magick -size 1920x1080 gradient:'#2d6a4f-#081c15' $out/2-forest.jpg
            magick -size 1920x1080 gradient:'#48cae4-#023e8a' $out/3-lake.jpg
        '';
        hostapd = pkgs.writeText "hostapd.conf" ''
            interface=wlan0
            driver=nl80211
            ssid=TestNet
            hw_mode=g
            channel=1
            wpa=2
            wpa_key_mgmt=WPA-PSK
            rsn_pairwise=CCMP
            wpa_passphrase=${password}
        '';
        sink = name: description: {
            factory = "adapter";
            args = {
                "factory.name" = "support.null-audio-sink";
                "node.name" = name;
                "node.description" = description;
                "media.class" = "Audio/Sink";
                "audio.position" = "FL,FR";
            };
        };
    in {
        imports = with aspects; [kiosk];
        tv = {
            apps = lib.mkForce {
                a = {
                    name = "App A";
                    command = "${pkgs.foot}/bin/foot --app-id=dummy-a";
                    order = 1;
                };
                video = {
                    name = "Video";
                    command = "${pkgs.mpv}/bin/mpv --vo=wlshm --hwdec=no --ao=null --loop=inf --wayland-app-id=test-video av://lavfi:testsrc2=size=640x360:rate=10";
                    order = 2;
                };
            };
            launcher.wallpaper.sources = lib.mkForce [
                {
                    type = "local";
                    path = pictures;
                }
            ];
            screensaver = {
                delay = "20s";
                interval = "6s";
            };
        };
        virtualisation = {
            memorySize = 3072;
            qemu.options = ["-vga none -device virtio-gpu-pci"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        systemd.user.services = lib.genAttrs ["tv-launcher" "tv-keyboard"] (_: {
            environment.QT_QUICK_BACKEND = "software";
        });

        # Two simulated radios: wlan0 is the access point, wlan1 the TV's.
        boot.kernelModules = ["mac80211_hwsim"];
        boot.extraModprobeConfig = "options mac80211_hwsim radios=2";
        systemd.services.test-ap = {
            wantedBy = ["multi-user.target"];
            path = [pkgs.iproute2 pkgs.hostapd pkgs.dnsmasq pkgs.gnugrep];
            # The access point, with an address and DHCP like a home router.
            script = ''
                until ip link show wlan0; do sleep 0.2; done
                hostapd ${hostapd} &
                until ip link show wlan0 | grep -q ',UP'; do sleep 0.2; done
                ip addr add 192.168.77.1/24 dev wlan0
                exec dnsmasq --no-daemon --port=0 --interface=wlan0 --bind-interfaces --dhcp-range=192.168.77.10,192.168.77.50
            '';
        };
        networking.firewall.interfaces.wlan0.allowedUDPPorts = [67];
        # qemu-vm.nix turns wpa_supplicant off (mkVMOverride); NetworkManager
        # needs it for the simulated radio.
        networking.wireless.enable = lib.mkOverride 9 true;
        networking.networkmanager = {
            enable = true;
            unmanaged = ["wlan0"];
            # A profile from the configuration: shown, never forgotten.
            ensureProfiles.profiles.home = {
                connection = {
                    id = "home";
                    type = "wifi";
                    autoconnect = false;
                };
                wifi = {
                    mode = "infrastructure";
                    ssid = "Elsewhere";
                };
                wifi-security = {
                    key-mgmt = "wpa-psk";
                    psk = "elsewhere-only";
                };
            };
        };

        services.pipewire.extraConfig.pipewire."90-test-sinks"."context.objects" = [
            (sink "test_hdmi_tv" "TV speakers")
            (sink "test_analog_jack" "Headphone jack")
        ];

        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        runtimeDir = builtins.dirOf sock;
    in ''
        import json
        import re
        import time

        TV_RUNTIME = "${runtimeDir}"

        ${builtins.readFile ./keyboard.py}

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR={TV_RUNTIME} SWAYSOCK=${sock} {cmd}'")

        def swaymsg(args):
            return json.loads(as_tv(f"swaymsg {args}"))

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def focused_app():
            return list(focused(swaymsg("-t get_tree")))

        def wait_focused(app_id):
            retry(lambda _: app_id in focused_app(), timeout_seconds=60)

        def daemon_log():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat")

        def count(text):
            return daemon_log().count(text)

        def wait_count(text, n, timeout=60):
            retry(lambda _: count(text) >= n, timeout_seconds=timeout)

        def key(name, pause=0.6):
            machine.send_key(name)
            time.sleep(pause)

        def keys(*names):
            for name in names:
                key(name)

        def state():
            status, text = machine.execute("cat /home/tv/.local/state/tv/settings.json")
            return json.loads(text) if status == 0 else {}

        def swayidle():
            return machine.succeed("ps -eo args | grep '[s]wayidle' || true")

        def mode():
            output = [o for o in swaymsg("-t get_outputs") if not o["name"].startswith("HEADLESS-")][0]
            m = output["current_mode"]
            return (m["width"], m["height"], m["refresh"])

        def default_sink():
            found = re.search(r'node.name = "([^"]+)"', as_tv("wpctl inspect @DEFAULT_AUDIO_SINK@"))
            return found.group(1) if found else ""

        def nm(args):
            return machine.succeed(f"nmcli {args}")

        # What sway shows, through grim: QEMU's screendump stays black once
        # the mode changed at run time (sway itself draws fine).
        def grab(name):
            screen = [o["name"] for o in swaymsg("-t get_outputs") if not o["name"].startswith("HEADLESS-")][0]
            as_tv(f"WAYLAND_DISPLAY=wayland-1 ${nodes.machine.nixpkgs.pkgs.grim}/bin/grim -o {screen} /tmp/{name}.png")
            machine.copy_from_machine(f"/tmp/{name}.png", "")

        def ready():
            machine.wait_for_file("${sock}")
            wait_focused("tv.launcher")
            retry(lambda _: "wallpaper: showing" in daemon_log(), timeout_seconds=60)

        start_all()
        ready()

        with subtest("the screensaver comes after the delay; a key ends it and does nothing else"):
            wait_count("screensaver on", 1, timeout=60)
            machine.sleep(3)
            machine.screenshot("screensaver")
            machine.sleep(7)
            machine.screenshot("screensaver-next")
            launches = count("launch ")
            key("ret")
            wait_count("screensaver off", 1, timeout=10)
            machine.sleep(2)
            assert count("launch ") == launches, "the key that ended the screensaver launched an app"
            assert "tv.launcher" in focused_app()

        with subtest("a playing video keeps the screensaver away"):
            shown = count("screensaver on")
            as_tv("tv-launch video")
            wait_focused("test-video")
            machine.sleep(45)
            machine.screenshot("video-no-screensaver")
            assert count("screensaver on") == shown, "the screensaver came over a playing video"
            as_tv("tv-home")
            wait_focused("tv.launcher")

        with subtest("over an app without video it comes too"):
            as_tv("tv-launch a")
            wait_focused("dummy-a")
            wait_count("screensaver on", shown + 1, timeout=60)
            machine.sleep(2)
            machine.screenshot("screensaver-over-app")
            key("esc")
            wait_count("screensaver off", 2, timeout=10)
            assert "dummy-a" in focused_app()
            as_tv("tv-home")
            wait_focused("tv.launcher")

        # The tiles (3 by 2): wifi audio display / standby screensaver about.
        with subtest("Up and Left reach the gear, OK opens the settings on its tiles"):
            keys("up", "left")
            machine.screenshot("gear-focused")
            key("ret", 2)
            machine.wait_for_text("Settings")
            machine.sleep(2)
            machine.screenshot("b-home")

        # Before the resolution changes (QEMU's screendump stays black after).
        with subtest("every section, and Back from a section returns to its tile"):
            key("ret", 2)
            retry(lambda _: "settings: wifi scan" in daemon_log(), timeout_seconds=15)
            retry(lambda _: "TestNet" in nm("-t -f SSID device wifi list --rescan no"), timeout_seconds=15)
            machine.sleep(6)
            machine.screenshot("b-wifi")
            key("up")
            key("esc")
            key("right")
            key("ret", 3)
            machine.screenshot("b-sound")
            key("esc")
            key("right")
            key("ret", 3)
            machine.screenshot("b-display")
            key("esc")
            key("down")
            key("ret", 3)
            machine.sleep(1)
            machine.screenshot("b-about")
            key("ret", 1)
            machine.screenshot("b-about-restart")
            key("esc")
            key("esc")
            key("left")
            key("ret", 3)
            machine.screenshot("b-screensaver")
            key("esc")
            key("left")
            key("ret", 3)
            machine.screenshot("b-standby")
            key("esc", 1)
            machine.screenshot("b-home-standby")

        with subtest("screensaver section: switched off, saved, swayidle without it"):
            keys("right", "ret", "ret")
            retry(lambda _: state().get("screensaver") is False, timeout_seconds=15)
            retry(lambda _: "--screensaver on" not in swayidle(), timeout_seconds=15)
            machine.sleep(1)
            machine.screenshot("b-screensaver-off")
            key("esc")

        with subtest("standby section: Right steps to 15 minutes, saved, swayidle restarted with it"):
            keys("left", "ret", "right")
            machine.screenshot("b-standby-stepped")
            retry(lambda _: state().get("idleStandby") == 15, timeout_seconds=15)
            retry(lambda _: "timeout 900" in swayidle(), timeout_seconds=15)
            key("esc")

        with subtest("audio section: the default sink follows OK"):
            keys("up", "right", "ret", "up", "up", "up", "ret")
            retry(lambda _: default_sink().startswith("test_"), timeout_seconds=15)
            first = default_sink()
            keys("down", "ret")
            retry(lambda _: default_sink() != first, timeout_seconds=15)
            assert default_sink().startswith("test_")
            machine.sleep(2)
            machine.screenshot("b-sound-switched")
            key("esc")

        with subtest("Wi-Fi: connect with the system keyboard, the password only in NetworkManager"):
            key("left", 2)
            key("ret", 2)
            retry(lambda _: count("settings: wifi scan") >= 2, timeout_seconds=15)
            machine.wait_for_text("TestNet", timeout=60)
            key("ret", 2)
            wait_kb(machine, lambda s: s["visible"])
            type_text(machine, "${password}")
            grab("b-wifi-password")
            press(machine, "enter")
            retry(lambda _: "TestNet:activated" in nm("-t -f NAME,STATE connection show --active"), timeout_seconds=90)
            retry(lambda _: "settings: wifi: connected to a new network" in daemon_log(), timeout_seconds=60)
            assert nm("-s -g 802-11-wireless-security.psk connection show TestNet").strip() == "${password}"
            machine.sleep(6)
            machine.screenshot("b-wifi-connected")
            machine.fail("journalctl -o cat | grep -F '${password}'")
            leaks = machine.succeed("grep -rlF -D skip '${password}' /run/user/1000 /home/tv 2>/dev/null || true").strip()
            assert leaks == "", f"the password is in {leaks}"

        with subtest("Wi-Fi: forget asks first; the NixOS profile stays"):
            key("ret", 1)
            machine.screenshot("b-wifi-forget")
            assert "TestNet" in nm("-t -f NAME connection show"), "forget needs a second OK"
            key("ret")
            retry(lambda _: "TestNet" not in nm("-t -f NAME connection show"), timeout_seconds=30)
            machine.sleep(6)
            keys("down", "ret")
            machine.screenshot("b-wifi-nixos-profile")
            assert "home" in nm("-t -f NAME connection show")
            key("esc")

        with subtest("About: Restart asks first, Cancel keeps the TV on"):
            keys("right", "right", "down", "ret")
            machine.wait_for_text("Memory")
            keys("ret", "right", "ret")
            machine.sleep(2)
            assert "power restart" not in daemon_log(), "Cancel restarted"
            key("esc")

        with subtest("display section: a smaller mode on trial, kept"):
            before = mode()
            keys("up", "ret", "down", "ret")
            retry(lambda _: mode() != before, timeout_seconds=15)
            machine.sleep(1)
            grab("settings-display-keep")
            chosen = mode()
            key("ret", 2)
            retry(lambda _: "displayMode" in state(), timeout_seconds=15)
            saved = state()["displayMode"]
            assert saved.startswith(f"{chosen[0]}x{chosen[1]}@"), saved
            machine.sleep(17)
            assert mode() == chosen, "a kept mode is not reverted"
            grab("settings-display-kept")

        with subtest("Back twice closes the page"):
            keys("esc", "esc")
            machine.sleep(1)
            grab("settings-closed")
            assert "tv.launcher" in focused_app()

        with subtest("after a restart: the saved standby, screensaver and resolution apply"):
            machine.shutdown()
            machine.start()
            ready()
            retry(lambda _: "timeout 900" in swayidle(), timeout_seconds=60)
            assert "--screensaver on" not in swayidle()
            retry(lambda _: mode() == chosen, timeout_seconds=30)
            machine.sleep(5)
            machine.screenshot("after-restart")
    '';
}
