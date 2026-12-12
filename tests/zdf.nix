let
    port = 8080;
in {
    name = "zdf";

    enableOCR = true;

    nodes.machine = {
        config,
        pkgs,
        aspects,
        ...
    }: let
        site = pkgs.runCommand "hbbtv-fixture" {nativeBuildInputs = [pkgs.ffmpeg-headless];} ''
            mkdir $out
            cp -r ${./fixtures/zdf}/. $out/
            ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=25 -f lavfi -i sine=frequency=440 -t 60 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac -movflags +faststart $out/video.mp4
        '';
    in {
        imports = with aspects; [kiosk vm-display];
        tv.launcher.apps = ["youtube" "moonfin" "moonlight" "zdf" "phone" "cast"];
        virtualisation = {
            memorySize = 4096;
            cores = 2;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        tv.zdf.url = "http://127.0.0.1:${toString port}/";
        systemd.services.hbbtv-fixture = {
            wantedBy = ["multi-user.target"];
            serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server ${toString port} --bind 127.0.0.1 --directory ${site}";
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        inherit (nodes.machine.nixpkgs) pkgs;
        inherit (nodes.machine.tv) display;
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        runtimeDir = builtins.dirOf sock;
        corner = "${toString (display.width - 20)},${toString (display.height - 20)}";
        middle = "${toString (display.width / 2)},${toString (display.height / 8)}";
    in ''
        import json
        import re

        def windows(node):
            if node.get("app_id"):
                yield node
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from windows(child)

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} WAYLAND_DISPLAY=wayland-1 SWAYSOCK=${sock} {cmd}'")

        def sway(kind):
            return json.loads(as_tv(f"swaymsg -t {kind}"))

        def chromium():
            return next((w for w in windows(sway("get_tree")) if w["app_id"] not in ("tv.launcher", "tv.keyboard")), None)

        def on_screen(_):
            w = chromium()
            shown = any(ws["name"] == "app-zdf" and ws["visible"] and not ws["output"].startswith("HEADLESS") for ws in sway("get_workspaces"))
            return w is not None and w["focused"] and w["fullscreen_mode"] == 1 and shown

        def at_launcher(_):
            return any(w["app_id"] == "tv.launcher" and w["focused"] for w in windows(sway("get_tree")))

        def pixels(*points):
            screen = next(o["name"] for o in sway("get_outputs") if not o["name"].startswith("HEADLESS"))
            as_tv(f"${pkgs.grim}/bin/grim -o {screen} /tmp/zdf.png")
            probe = " ".join(f"%[hex:u.p{{{at}}}]" for at in points)
            return machine.succeed(f"${pkgs.imagemagick}/bin/magick /tmp/zdf.png -format '{probe}' info:").split()

        def says(pattern):
            seen = []
            def check(_):
                seen.append(machine.get_screen_text())
                return re.search(pattern, seen[-1])
            try:
                retry(check, timeout_seconds=60)
            except Exception:
                print("screen text:", seen[-1:])
                print(machine.execute("journalctl _SYSTEMD_USER_UNIT=tv-app-zdf.service -o cat | tail -40")[1])
                raise

        machine.wait_for_file("${sock}")
        machine.wait_for_unit("hbbtv-fixture.service")
        retry(at_launcher, timeout_seconds=60)

        with subtest("the tile opens the HbbTV app fullscreen in Chromium, in its own unit"):
            as_tv("tv-launch zdf")
            retry(on_screen, timeout_seconds=120)
            says(r"CHARLIE")
            says(r"READY DASH fixture")
            machine.screenshot("zdf-home")
            assert not machine.succeed("systemctl --user --machine=tv@.host list-units --all --plain --no-legend 'app-org.chromium*'").strip(), "chromium left its unit"

        with subtest("the 1280x720 app is zoomed to fill the screen"):
            assert pixels("${corner}", "${middle}") == ["FFFFFF", "102040"], "the app does not fill the screen"

        with subtest("arrows move the focus and OK opens"):
            machine.send_key("right")
            says(r"FOCUS BRAVO KEY 39")
            machine.send_key("ret")
            says(r"DETAIL BRAVO")
            machine.screenshot("zdf-detail")

        with subtest("OK starts an H.264/AAC <video> and it plays"):
            says(r"PLAYING ([3-9]|\d\d)")
            machine.screenshot("zdf-video")

        with subtest("Back (Escape) reaches the app as the HbbTV back key and goes back inside the app"):
            machine.send_key("esc")
            says(r"KEY 8")
            text = machine.get_screen_text()
            assert "DETAIL" not in text and "KEY 27" not in text, text
            assert on_screen(None)
            machine.screenshot("zdf-back")

        with subtest("Home returns to the launcher"):
            as_tv("tv-home")
            retry(at_launcher, timeout_seconds=30)
            machine.screenshot("zdf-launcher")
    '';
}
