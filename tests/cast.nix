let
    web = 8000;
in {
    name = "cast";

    enableOCR = true;

    nodes = {
        tv = {
            config,
            aspects,
            ...
        }: {
            imports = with aspects; [kiosk vm-display];
            tv.launcher.apps = ["youtube" "moonfin" "moonlight" "zdf" "phone" "cast"];
            virtualisation = {
                memorySize = 4096;
                cores = 2;
                qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
            };
            environment.sessionVariables.WLR_RENDERER = "pixman";
            tv.cast.interface = "eth1";
            system.stateVersion = "26.11";
        };
        phone = {pkgs, ...}: let
            video = pkgs.runCommand "cast-sample" {nativeBuildInputs = [pkgs.ffmpeg-headless];} ''
                mkdir $out
                ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=25 -t 120 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -movflags +faststart $out/sample.mp4
                ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=25 -t 4 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -movflags +faststart $out/short.mp4
            '';
            control = pkgs.writers.writePython3Bin "cast-control" {
                libraries = [pkgs.python3Packages.async-upnp-client];
                flakeIgnore = ["E501"];
            } (builtins.readFile ./cast-control.py);
        in {
            environment.systemPackages = [control];
            networking.firewall.enable = false;
            systemd.services.media = {
                wantedBy = ["multi-user.target"];
                serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server ${toString web} --directory ${video}";
            };
            system.stateVersion = "26.11";
        };
    };

    testScript = {nodes, ...}: let
        inherit (nodes.tv.nixpkgs) pkgs;
        inherit (import ../modules/apps/cast/_cast.nix) app;
        sock = nodes.tv.environment.sessionVariables.SWAYSOCK;
        runtimeDir = builtins.dirOf sock;
        phone = nodes.phone.networking.primaryIPAddress;
        control = command: "cast-control ${command} ${phone}";
    in ''
        import json
        import re

        def windows(node):
            if node.get("app_id"):
                yield node
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from windows(child)

        def as_tv(cmd):
            return tv.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} WAYLAND_DISPLAY=wayland-1 SWAYSOCK=${sock} {cmd}'")

        def sway(kind):
            return json.loads(as_tv(f"swaymsg -t {kind}"))

        def on_screen(_):
            w = next((w for w in windows(sway("get_tree")) if w["app_id"] == "tv.cast"), None)
            shown = any(ws["name"] == "app-${app}" and ws["visible"] and not ws["output"].startswith("HEADLESS") for ws in sway("get_workspaces"))
            return w is not None and w["focused"] and w["fullscreen_mode"] == 1 and shown

        def at_launcher(_):
            return any(w["app_id"] == "tv.launcher" and w["focused"] for w in windows(sway("get_tree")))

        def tile_stopped(_):
            return tv.execute("systemctl --user --machine=tv@.host is-active tv-app-${app}")[1].strip() != "active"

        def brightness():
            screen = next(o["name"] for o in sway("get_outputs") if not o["name"].startswith("HEADLESS"))
            as_tv(f"${pkgs.grim}/bin/grim -o {screen} /tmp/cast.png")
            return float(tv.succeed("${pkgs.imagemagick}/bin/magick /tmp/cast.png -format '%[fx:mean*255]' info:"))

        def renderer_log():
            return tv.succeed("journalctl _SYSTEMD_USER_UNIT=tv-cast-renderer.service -o cat")

        start_all()
        tv.wait_for_file("${sock}")
        retry(at_launcher, timeout_seconds=60)
        retry(lambda _: "renderer ${nodes.tv.tv.cast.name} at http://${nodes.tv.networking.primaryIPAddress}:" in renderer_log(), timeout_seconds=60)
        phone.wait_for_unit("media.service")
        phone.wait_for_open_port(${toString web})

        with subtest("the phone finds the renderer by its name"):
            assert phone.succeed("${control "name"}").strip() == "${nodes.tv.tv.cast.name}"

        with subtest("the Cast tile says how to cast while nothing plays"):
            as_tv("tv-launch ${app}")
            retry(on_screen, timeout_seconds=60)
            retry(lambda _: re.search(r"Cast to the TV", tv.get_screen_text()), timeout_seconds=60)
            tv.screenshot("cast-waiting")
            tv.send_key("esc")
            retry(at_launcher, timeout_seconds=30)

        with subtest("casting a video brings it on screen"):
            print(phone.succeed("${control "play"} http://${phone}:${toString web}/sample.mp4"))
            retry(on_screen, timeout_seconds=60)
            retry(lambda _: brightness() > 60, timeout_seconds=60)
            tv.screenshot("cast-playing")

        with subtest("pause from the phone"):
            phone.succeed("${control "pause"}")
            tv.screenshot("cast-paused")

        with subtest("Stop, a new URL and Play at once, as apps do to switch videos, keeps playing"):
            phone.succeed("${control "switch"} http://${phone}:${toString web}/sample.mp4?second")
            tv.sleep(5)
            assert on_screen(None)
            assert brightness() > 60
            assert "second" in renderer_log()

        with subtest("stop from the phone returns to the launcher"):
            phone.succeed("${control "stop"}")
            retry(at_launcher, timeout_seconds=30)
            retry(tile_stopped, timeout_seconds=30)

        with subtest("a video that ends by itself returns to the launcher"):
            phone.succeed("${control "play"} http://${phone}:${toString web}/short.mp4")
            retry(at_launcher, timeout_seconds=30)
            retry(tile_stopped, timeout_seconds=30)
            assert phone.succeed("${control "state"}").strip().endswith("STOPPED")

        with subtest("Home during a cast stops it and the phone sees it stopped"):
            phone.succeed("${control "play"} http://${phone}:${toString web}/sample.mp4")
            retry(on_screen, timeout_seconds=60)
            as_tv("tv-home")
            retry(at_launcher, timeout_seconds=30)
            retry(tile_stopped, timeout_seconds=30)
            assert phone.succeed("${control "state"}").strip().endswith("STOPPED")
    '';
}
