let
    tv = extra: {
        config,
        lib,
        pkgs,
        aspects,
        ...
    }: let
        qt = pkgs.writeTextDir "kb-qt/shell.qml" (builtins.readFile ./keyboard-qt.qml);
        page = pkgs.writeText "keyboard-page.html" (builtins.readFile ./keyboard-page.html);
    in {
        imports = with aspects; [kiosk vm-display extra];
        virtualisation = {
            memorySize = 3072;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        tv.launcher.apps = lib.attrNames config.tv.apps;
        tv.apps = lib.mkForce {
            qt = {
                name = "Qt field";
                command = "QT_LOGGING_RULES=qt.qpa.wayland.textinput=true QT_QUICK_BACKEND=software exec ${pkgs.quickshell}/bin/qs --path ${qt}/kb-qt";
            };
            field = {
                name = "Qt focused field";
                command = "KB_START=field QT_QUICK_BACKEND=software exec ${pkgs.quickshell}/bin/qs --path ${qt}/kb-qt";
            };
            web = {
                name = "Web field";
                command = lib.concatStringsSep " " ([
                        "exec env DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null ${pkgs.chromium}/bin/chromium --ozone-platform=wayland --password-store=basic"
                    ]
                    ++ config.tv.keyboard.chromiumFlags
                    ++ [
                        "--kiosk --no-first-run --disable-gpu --user-data-dir=$HOME/.local/share/tv/kb-web file://${page}"
                    ]);
            };
        };
        systemd.user.services = lib.genAttrs ["tv-launcher" "tv-keyboard"] (_: {
            environment.QT_QUICK_BACKEND = "software";
        });
        environment.etc.kb-events.source = pkgs.writeShellScript "kb-events" ''
            log="$XDG_RUNTIME_DIR/kb-events.log"
            : > "$log"
            ${config.programs.sway.package}/bin/swaymsg -s ${config.environment.sessionVariables.SWAYSOCK} -t subscribe -m '["window"]' | {
                echo ready > "$XDG_RUNTIME_DIR/kb-events.ready"
                while read -r line; do
                    printf '%s %s\n' "$(${pkgs.coreutils}/bin/date +%s.%N)" "$line" >> "$log"
                done
            }
        '';
        system.stateVersion = "26.11";
    };
in {
    name = "keyboard";

    enableOCR = true;

    nodes = {
        machine = tv {};
        hd = tv {
            tv.keyboard.layout = "de";
            tv.display = {
                width = 1920;
                height = 1080;
                scale = 1.0;
            };
        };
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
    in ''
        import json

        TV_RUNTIME = "${builtins.dirOf sock}"

        ${builtins.readFile ./keyboard.py}

        def focused(node):
            if node.get("focused"):
                return node
            for child in node["nodes"] + node.get("floating_nodes", []):
                found = focused(child)
                if found:
                    return found
            return None

        def window(vm):
            node = focused(json.loads(tv(vm, "swaymsg -s ${sock} -t get_tree")))
            return (node or {}).get("app_id"), (node or {}).get("name") or ""

        def title(vm):
            return window(vm)[1]

        def wait_title(vm, wanted, timeout=60):
            retry(lambda _: title(vm) == wanted, timeout_seconds=timeout)

        def boot(vm):
            vm.wait_for_file("${sock}")
            # The session target starts the units a moment after sway is up.
            vm.wait_until_succeeds("systemctl --user --machine=tv@.host is-active tv-keyboardd.service tv-keyboard.service", timeout=60)
            retry(lambda _: window(vm)[0] == "tv.launcher", timeout_seconds=60)
            assert kb(vm)["mode"] == "off"

        def open_qt(vm):
            tv(vm, "tv-launch qt")
            wait_title(vm, "away:")
            vm.send_key("right")
            wait_title(vm, "away:R")
            assert kb(vm)["mode"] == "off", "no field: the keyboard stays away"
            vm.send_key("down")
            wait_kb(vm, lambda s: s["visible"])
            wait_title(vm, "field:")

        start_all()

        with subtest("Qt field at 1440p: show, type, dismiss, reopen, leave, Done"):
            boot(machine)
            open_qt(machine)
            machine.wait_for_text("English")
            machine.sleep(1)
            machine.screenshot("kb-1440p-open")
            type_text(machine, "hellp\bo")
            wait_title(machine, "field:hello")
            state = kb(machine)
            assert state["preview"]["before"] == "hello", state["preview"]
            machine.sleep(1)
            machine.screenshot("kb-1440p-typed")
            type_text(machine, " 42")
            wait_title(machine, "field:hello 42")
            assert kb(machine)["layer"] == "symbols"
            machine.sleep(1)
            machine.screenshot("kb-1440p-symbols")

            machine.send_key("esc")
            wait_kb(machine, lambda s: s["mode"] == "dismissed" and not s["visible"])
            assert title(machine) == "field:hello 42", "Back only closed the keyboard"
            machine.sleep(1)
            machine.screenshot("kb-1440p-dismissed")
            machine.send_key("ret")
            wait_kb(machine, lambda s: s["visible"])
            assert title(machine) == "field:hello 42", "OK reopened without typing"
            machine.send_key("esc")
            wait_kb(machine, lambda s: s["mode"] == "dismissed")
            machine.send_key("esc")
            wait_title(machine, "away:R")
            wait_kb(machine, lambda s: s["mode"] == "off")
            machine.send_key("right")
            wait_title(machine, "away:RR")

            machine.send_key("down")
            wait_kb(machine, lambda s: s["visible"])
            assert kb(machine)["layer"] == "letters", "a new field starts on letters"
            press(machine, "enter")
            wait_title(machine, "field:hello 42:accepted")
            wait_kb(machine, lambda s: s["mode"] == "dismissed")

        with subtest("password field in the same window: masked; after Down a tap on OK goes to the app, holding OK opens"):
            # Qt re-enabled text input without a content type when the text
            # field came back, so sway relays no field change here: the
            # keyboard cannot tell the password field from a button.
            machine.send_key("down")
            wait_title(machine, "pass:0")
            masked = lambda s: s["preview"]["secret"] and set(s["preview"]["before"] + s["preview"]["after"]) <= {"•"}
            wait_kb(machine, masked)
            machine.send_key("ret")
            machine.sleep(2)
            assert kb(machine)["mode"] == "dismissed", "a tap went to the app"
            machine.send_monitor_command("sendkey ret 1500")
            wait_kb(machine, lambda s: s["visible"])
            assert title(machine) == "pass:0", "holding OK typed nothing"
            type_text(machine, "ab")
            wait_title(machine, "pass:2")
            assert masked(kb(machine)), kb(machine)["preview"]
            machine.sleep(1)
            machine.screenshot("kb-1440p-password")

        with subtest("Home while shown: the keyboard lets go"):
            tv(machine, "tv-home")
            wait_kb(machine, lambda s: s["mode"] == "off")
            retry(lambda _: window(machine)[0] == "tv.launcher", timeout_seconds=30)

        def unit_pid(vm, unit):
            return tv(vm, f"systemctl --user show -p MainPID --value {unit}").strip()

        def wait_title_prefix(vm, prefix, timeout=60):
            retry(lambda _: title(vm).startswith(prefix), timeout_seconds=timeout)

        with subtest("back from the background with its password field focused, the keyboard shows again"):
            # Home froze the app in the background; it keeps its state.
            tv(machine, "tv-launch qt")
            wait_title(machine, "pass:2")
            wait_kb(machine, lambda s: s["visible"])

        with subtest("no shell, no grab; a killed daemon lets go and comes back"):
            tv(machine, "systemctl --user stop tv-keyboard.service")
            wait_kb(machine, lambda s: s["mode"] == "off")
            machine.send_key("esc")
            wait_title(machine, "away:RR")
            machine.send_key("down")
            wait_title_prefix(machine, "field:")
            machine.sleep(2)
            assert kb(machine)["mode"] == "off", "no panel: the D-pad stays with the app"
            tv(machine, "systemctl --user start tv-keyboard.service")
            wait_kb(machine, lambda s: s["visible"])
            pid = unit_pid(machine, "tv-keyboardd")
            tv(machine, "systemctl --user kill -s KILL tv-keyboardd.service")
            machine.send_key("esc")
            wait_title(machine, "away:RR")
            retry(lambda _: unit_pid(machine, "tv-keyboardd") not in ("0", pid), timeout_seconds=30)
            machine.wait_for_unit("tv-keyboardd.service", "tv")
            wait_kb(machine, lambda s: s["mode"] == "off")
            machine.send_key("right")
            wait_title(machine, "away:RRR")

        with subtest("an app starting backstage with its field focused takes no keys until it is on screen"):
            tv(machine, "tv-home")
            retry(lambda _: window(machine)[0] == "tv.launcher", timeout_seconds=30)
            wait_kb(machine, lambda s: s["mode"] == "off")
            tv(machine, "systemd-run --user --unit=kb-events /etc/kb-events")
            machine.wait_until_succeeds("test -s ${builtins.dirOf sock}/kb-events.ready", timeout=30)
            machine.sleep(1)
            since = machine.succeed("date +%s.%N").strip()
            tv(machine, "tv-launch field")
            wait_title(machine, "field:")
            wait_kb(machine, lambda s: s["visible"])
            tv(machine, "systemctl --user stop kb-events.service")
            events = []
            for line in machine.succeed("cat ${builtins.dirOf sock}/kb-events.log").splitlines():
                stamp, _, raw = line.partition(" ")
                event = json.loads(raw)
                if event.get("container", {}).get("app_id") == "kb.qt" and float(stamp) > float(since):
                    events.append((float(stamp), event["change"]))
            mapped = min(t for t, change in events if change == "new")
            focused_at = min(t for t, change in events if change == "focus")
            activated = [
                float(line.split()[0])
                for line in machine.succeed(f"journalctl _SYSTEMD_USER_UNIT=tv-keyboardd.service -o short-unix --since @{since.split('.')[0]}").splitlines()
                if "text field focused" in line
            ]
            activated = min(t for t in activated if t > float(since))
            machine.log(f"backstage: mapped {mapped:.3f}, on screen and focused {focused_at:.3f}, keyboard {activated:.3f}")
            # The clocks are read in different processes (the event pipe
            # stamps a line when it reads it), so allow 0.2 s of skew; the
            # app is backstage for at least 0.3 s.
            assert focused_at - mapped >= 0.3, "the app went straight on screen"
            assert activated >= focused_at - 0.2, "the field took the keyboard while the app was backstage"
            machine.wait_for_text("English")
            machine.screenshot("kb-1440p-after-backstage")
            tv(machine, "tv-home")
            wait_kb(machine, lambda s: s["mode"] == "off")

        with subtest("Chromium page with --enable-wayland-ime"):
            tv(machine, "tv-launch web")
            retry(lambda _: title(machine).startswith("web:"), timeout_seconds=120)
            wait_kb(machine, lambda s: s["visible"], timeout=60)
            type_text(machine, "hi")
            retry(lambda _: title(machine).startswith("web:hi"), timeout_seconds=30)
            machine.sleep(1)
            machine.screenshot("kb-1440p-chromium")
            machine.send_key("esc")
            wait_kb(machine, lambda s: not s["visible"])

        with subtest("Qt field at 1080p, de layout, shift and symbols"):
            boot(hd)
            open_qt(hd)
            press(hd, "shift")
            wait_kb(hd, lambda s: s["shift"] == "once")
            hd.send_key("right")
            wait_kb(hd, lambda s: s["focus"] == [2, 1])
            hd.sleep(1)
            hd.screenshot("kb-1080p-shift")
            type_text(hd, "Tvü")
            wait_title(hd, "field:Tvü")
            state = kb(hd)
            assert state["shift"] == "off"
            assert state["layout"] == "de"
            assert find(state, "space", "Deutsch") is not None
            hd.sleep(1)
            hd.screenshot("kb-1080p-letters")
            press(hd, "switch")
            wait_kb(hd, lambda s: s["layer"] == "symbols")
            hd.sleep(1)
            hd.screenshot("kb-1080p-symbols")
    '';
}
