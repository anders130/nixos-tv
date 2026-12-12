# Typing from a phone: a second machine reads the page address from the
# keyboard's state (as the QR code on the panel carries it), sends text and
# checks it lands in the focused field, in Qt and in Chromium.
let
    # Never in the store of the TV: the phone node sends them at run time.
    secret = "Tr0ub4dor&3 correct-horse_battery#staple";
    second = "zw31Xq9!long?pass";
in {
    name = "keyboard-phone";

    enableOCR = true;

    nodes = {
        machine = {
            config,
            lib,
            pkgs,
            aspects,
            ...
        }: let
            qt = pkgs.writeTextDir "kb-qt/shell.qml" (builtins.readFile ./keyboard-qt.qml);
            page = pkgs.writeText "keyboard-page.html" (builtins.readFile ./keyboard-page.html);
        in {
            imports = with aspects; [kiosk vm-display];
            virtualisation = {
                memorySize = 3072;
                qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
            };
            environment.sessionVariables.WLR_RENDERER = "pixman";
            tv.keyboard.phone.linger = 10;
            tv.launcher.apps = lib.attrNames config.tv.apps;
            tv.apps = lib.mkForce {
                qt = {
                    name = "Qt field";
                    command = "QT_QUICK_BACKEND=software exec ${pkgs.quickshell}/bin/qs --path ${qt}/kb-qt";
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
            system.stateVersion = "26.11";
        };
        phone = {pkgs, ...}: {
            environment.systemPackages = [pkgs.curl];
            system.stateVersion = "26.11";
        };
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        inherit (nodes.machine.tv.keyboard.phone) port;
        inherit (nodes.machine.nixpkgs) pkgs;
    in ''
        import json
        import shlex

        TV_RUNTIME = "${builtins.dirOf sock}"
        SECRET = ${builtins.toJSON secret}
        SECOND = ${builtins.toJSON second}

        ${builtins.readFile ./keyboard.py}

        def focused(node):
            if node.get("focused"):
                return node
            for child in node["nodes"] + node.get("floating_nodes", []):
                found = focused(child)
                if found:
                    return found
            return None

        def title(vm):
            node = focused(json.loads(tv(vm, "swaymsg -s ${sock} -t get_tree")))
            return (node or {}).get("name") or ""

        def wait_title(vm, wanted, timeout=60):
            retry(lambda _: title(vm) == wanted, timeout_seconds=timeout)

        def url():
            return wait_phone()["url"]

        def wait_phone():
            wait_kb(machine, lambda s: s.get("phone") is not None)
            return kb(machine)["phone"]

        def send(address, text, enter=False):
            """POSTs from the phone; returns (status, reply)."""
            target = address + ("?enter=1" if enter else "")
            out = phone.succeed(
                "curl -s -o /tmp/reply -w '%{http_code}' -H 'Content-Type: text/plain;charset=utf-8' "
                f"--data-binary {shlex.quote(text)} {shlex.quote(target)}; echo; cat /tmp/reply"
            )
            status, _, body = out.partition("\n")
            return int(status), (json.loads(body) if body.strip() else {})

        def follow(address, reply):
            return address.rsplit("/", 1)[0] + "/" + reply["next"]


        start_all()
        machine.wait_for_file("${sock}")
        machine.wait_until_succeeds("systemctl --user --machine=tv@.host is-active tv-keyboardd.service tv-keyboard.service", timeout=60)
        phone.wait_for_unit("multi-user.target")
        assert kb(machine).get("phone") is None, "no keyboard, no server"
        phone.fail("curl -s --max-time 5 http://${nodes.machine.networking.primaryIPAddress}:${toString port}/")

        with subtest("the panel shows the address while the keyboard is open"):
            tv(machine, "tv-launch qt")
            wait_title(machine, "away:")
            machine.send_key("down")
            wait_kb(machine, lambda s: s["visible"])
            wait_title(machine, "field:")
            address = url()
            assert address.startswith("http://${nodes.machine.networking.primaryIPAddress}:${toString port}/"), address
            qr = kb(machine)["phone"]["qr"]
            assert len(qr) >= 21 and all(len(r) == len(qr) for r in qr), qr
            machine.wait_for_text("English")
            machine.sleep(1)
            machine.screenshot("kb-phone-panel")
            tv(machine, "${pkgs.grim}/bin/grim /tmp/kb-phone.png")
            scanned = machine.succeed("${pkgs.zbar}/bin/zbarimg -q --raw /tmp/kb-phone.png").strip()
            assert scanned == address, (scanned, address)

        with subtest("the phone gets the page with the code, nothing without it"):
            page = phone.succeed(f"curl -sf {address}")
            assert "Send + Enter" in page
            phone.fail(f"curl -sf {address.rsplit('/', 1)[0]}/")
            phone.fail(f"curl -sf {address.rsplit('/', 1)[0]}/notthecode")

        with subtest("sent text lands in the focused Qt field"):
            status, reply = send(address.rsplit("/", 1)[0] + "/wrongcod", "nope")
            assert status == 404, (status, reply)
            status, reply = send(address, SECRET)
            assert status == 200, (status, reply)
            wait_title(machine, "field:" + SECRET)
            used = address
            address = follow(address, reply)
            assert address != used
            status, _ = send(used, "again")
            assert status == 404, "a code types once"
            assert kb(machine)["phone"]["url"] == address, "the panel shows the next code"
            status, reply = send(address, "!", enter=True)
            assert status == 200, (status, reply)
            address = follow(address, reply)
            wait_title(machine, "field:" + SECRET + "!:accepted")

        with subtest("a password field"):
            machine.send_key("down")
            wait_title(machine, "pass:0")
            status, reply = send(address, SECOND)
            assert status == 200, (status, reply)
            address = follow(address, reply)
            wait_title(machine, f"pass:{len(SECOND)}")

        with subtest("Chromium"):
            tv(machine, "tv-launch web")
            retry(lambda _: title(machine).startswith("web:"), timeout_seconds=120)
            wait_kb(machine, lambda s: s["visible"], timeout=60)
            # Chromium may take longer to start than the linger time: scan again.
            address = url()
            status, reply = send(address, SECOND)
            assert status == 200, (status, reply)
            address = follow(address, reply)
            # The window title is the page's plus " - Chromium".
            retry(lambda _: title(machine).startswith("web:" + SECOND + " - "), timeout_seconds=30)
            machine.sleep(1)
            machine.screenshot("kb-phone-chromium")

        with subtest("no field: refused, the code stays"):
            machine.send_key("esc")
            tv(machine, "tv-home")
            wait_kb(machine, lambda s: s["mode"] == "off")
            status, reply = send(address, "x")
            assert status == 409, (status, reply)
            assert follow(address, reply) == address

        with subtest("the server closes once the keyboard was hidden for the linger time"):
            retry(lambda _: kb(machine).get("phone") is None, timeout_seconds=30)
            phone.fail(f"curl -s --max-time 5 {address}")
            machine.succeed("! ss -Htln 'sport = :${toString port}' | grep -q .")

        with subtest("the sent text is in no log"):
            logs = machine.succeed("journalctl --no-pager -o cat")
            assert "text from" in logs, "the daemon logs that a text came"
            for text in (SECRET, SECOND, "Tr0ub4dor"):
                assert text not in logs, f"{text!r} in the journal"
    '';
}
