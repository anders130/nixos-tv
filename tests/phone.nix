let
    password = "sesame";
in {
    name = "phone";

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
            tv.phone.password = password;
            system.stateVersion = "26.11";
        };
        phone = {pkgs, ...}: let
            # One stream per orientation: H.264 baseline (a phone's
            # MediaCodec), a key frame every second, no B-frames, AUDs to
            # split it into frames. 10 frames a second: the TV VM draws
            # in software and falls behind 25.
            screens = pkgs.runCommand "phone-screens" {nativeBuildInputs = [pkgs.ffmpeg-headless];} ''
                mkdir $out
                for screen in portrait:720x1280 landscape:1280x720; do
                    ffmpeg -nostdin -f lavfi -i testsrc2=size=''${screen#*:}:rate=10 -t 4 -c:v libx264 -preset ultrafast -profile:v baseline -pix_fmt yuv420p -b:v 2M -maxrate 2M -bufsize 1M -g 10 -bf 0 -bsf:v h264_metadata=aud=insert -f h264 $out/''${screen%%:*}.h264
                done
            '';
            rotate = pkgs.writers.writePython3Bin "phone-rotate" {flakeIgnore = ["E501"];} (builtins.readFile ./phone-rotate.py);
        in {
            environment.systemPackages = [pkgs.ffmpeg-headless rotate];
            environment.etc."phone-screens".source = screens;
            system.stateVersion = "26.11";
        };
    };

    testScript = {nodes, ...}: let
        inherit (nodes.tv.nixpkgs) pkgs;
        stream = import ../modules/apps/phone/_stream.nix;
        sock = nodes.tv.environment.sessionVariables.SWAYSOCK;
        runtimeDir = builtins.dirOf sock;
        target = credentials: "rtsp://${credentials}${nodes.tv.networking.primaryIPAddress}:${toString stream.port}/${stream.path}";
        publish = extra: credentials: "ffmpeg -nostdin -re -f lavfi -i testsrc2=size=1280x720:rate=25 -c:v libx264 -preset ultrafast -tune zerolatency -g 25 ${extra} -f rtsp -rtsp_transport tcp ${target credentials}";
    in ''
        import json
        import re
        import time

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
            w = next((w for w in windows(sway("get_tree")) if w["app_id"] == "tv.phone"), None)
            shown = any(ws["name"] == "app-${stream.app}" and ws["visible"] and not ws["output"].startswith("HEADLESS") for ws in sway("get_workspaces"))
            return w is not None and w["focused"] and w["fullscreen_mode"] == 1 and shown

        def at_launcher(_):
            return any(w["app_id"] == "tv.launcher" and w["focused"] for w in windows(sway("get_tree")))

        def brightness(crop=""):
            screen = next(o["name"] for o in sway("get_outputs") if not o["name"].startswith("HEADLESS"))
            as_tv(f"${pkgs.grim}/bin/grim -o {screen} /tmp/phone.png")
            return float(tv.succeed(f"${pkgs.imagemagick}/bin/magick /tmp/phone.png {crop} -format '%[fx:mean*255]' info:"))

        def says(pattern):
            retry(lambda _: re.search(pattern, tv.get_screen_text()), timeout_seconds=60)

        def receiver_log():
            return tv.succeed("journalctl _SYSTEMD_USER_UNIT=tv-phone-receiver.service -o cat")

        def phone_log():
            return tv.succeed("journalctl _SYSTEMD_USER_UNIT=tv-app-${stream.app}.service -o cat")

        def mpv_get(name):
            # The Phone tile's mpv, over its IPC socket (root may connect).
            request = json.dumps({"command": ["get_property", name]})
            status, out = tv.execute(f"echo '{request}' | ${pkgs.socat}/bin/socat -t 0.5 - ${runtimeDir}/tv-phone-mpv.sock")
            for line in out.splitlines():
                try:
                    reply = json.loads(line)
                except ValueError:
                    continue
                if "error" in reply:
                    return reply.get("data")
            return None

        def plays(_):
            first = mpv_get("time-pos")
            time.sleep(0.6)
            second = mpv_get("time-pos")
            return first is not None and second is not None and second != first

        def showing(w, h):
            # The picture at this size: portrait centred between black bars,
            # landscape across the whole screen.
            def check(_):
                params = mpv_get("video-params") or {}
                if (params.get("w"), params.get("h")) != (w, h):
                    return False
                left = brightness("-crop ${toString (nodes.tv.tv.display.width / 5)}x${toString nodes.tv.tv.display.height}+0+0")
                middle = brightness("-crop ${toString (nodes.tv.tv.display.width / 5)}x${toString nodes.tv.tv.display.height}+${toString (nodes.tv.tv.display.width * 2 / 5)}+0")
                print(f"video {w}x{h}: left {left:.0f}, middle {middle:.0f}")
                return middle > 40 and (left < 5 if h > w else left > 20)
            return check

        start_all()
        tv.wait_for_file("${sock}")
        retry(at_launcher, timeout_seconds=60)
        retry(lambda _: "listeners on :${toString stream.port}" in receiver_log(), timeout_seconds=60)

        with subtest("the tile shows how to connect while no phone streams"):
            as_tv("tv-launch ${stream.app}")
            retry(on_screen, timeout_seconds=60)
            says(r"ScreenStream")
            says(r"${toString stream.port}/${stream.path}")
            assert brightness() < 40
            tv.screenshot("phone-instructions")
            tv.send_key("esc")
            retry(at_launcher, timeout_seconds=30)

        with subtest("a phone without the password may not publish"):
            phone.wait_for_unit("multi-user.target")
            phone.fail("timeout 30 ${publish "-t 3" ""}")
            assert at_launcher(None)

        with subtest("a stream from the phone opens the tile by itself and plays"):
            phone.succeed("systemd-run --unit=publish ${publish "" "${stream.user}:${password}@"}")
            retry(on_screen, timeout_seconds=60)
            retry(lambda _: brightness() > 60, timeout_seconds=60)
            tv.screenshot("phone-mirror")

        with subtest("when the phone stops, the instructions come back"):
            phone.succeed("systemctl stop publish")
            says(r"ScreenStream")
            assert on_screen(None)
            tv.screenshot("phone-stopped")

        with subtest("the phone is turned while it streams, and the picture follows"):
            # ScreenStream keeps its RTSP session and restarts the encoder:
            # new size, SPS/PPS in band, a new RTP sequence and SSRC.
            phone.succeed("mkdir -p /tmp/phone && echo portrait > /tmp/phone/orientation")
            phone.succeed("systemd-run --unit=rotate phone-rotate ${target "${stream.user}:${password}@"} /etc/phone-screens/portrait.h264 /etc/phone-screens/landscape.h264 /tmp/phone 10")
            retry(on_screen, timeout_seconds=60)
            retry(showing(720, 1280), timeout_seconds=60)
            retry(plays, timeout_seconds=30)
            tv.screenshot("phone-portrait")
            before = phone_log()
            for turn, size in [("landscape", (1280, 720)), ("portrait", (720, 1280))]:
                phone.succeed(f"echo {turn} > /tmp/phone/orientation")
                turned = time.monotonic()
                retry(showing(*size), timeout_seconds=20)
                retry(plays, timeout_seconds=15)
                print(f"{turn} on screen and moving {time.monotonic() - turned:.1f} s after the turn")
                tv.screenshot(f"phone-{turn}")
            after = phone_log()[len(before):]
            print(after)
            # The sequence jump reached mpv, as in the journal from the Pi.
            assert "bad cseq" in after, after
            # The stream never went away, nothing had to be reloaded.
            assert "stream gone" not in after and "reloading" not in after and "restarting" not in after, after

        with subtest("a stream that stops moving is loaded again"):
            phone.succeed("touch /tmp/phone/freeze")
            retry(lambda _: "no new frames" in phone_log(), timeout_seconds=30)
            phone.succeed("rm /tmp/phone/freeze")
            retry(showing(720, 1280), timeout_seconds=30)
            retry(plays, timeout_seconds=30)

        with subtest("an mpv that stops answering is killed and started again"):
            # A hardware decoder stuck in a resolution change blocks mpv's
            # playloop like this; tv[.]phone keeps pkill off its own shell.
            tv.succeed("pkill -STOP -f -- '--wayland-app-id=tv[.]phone'")
            retry(lambda _: "has not answered" in phone_log(), timeout_seconds=30)
            retry(on_screen, timeout_seconds=60)
            retry(showing(720, 1280), timeout_seconds=60)
            retry(plays, timeout_seconds=30)
            tv.screenshot("phone-restarted")

        with subtest("Home returns to the launcher and stops the tile, mpv included, without SIGKILL"):
            pressed = time.monotonic()
            as_tv("tv-home")
            retry(at_launcher, timeout_seconds=30)
            retry(lambda _: tv.execute("systemctl --user --machine=tv@.host is-active tv-app-${stream.app}")[1].strip() != "active", timeout_seconds=30)
            stopped = time.monotonic() - pressed
            print(f"tile stopped {stopped:.1f} s after Home")
            assert stopped < 10, stopped
            tv.fail("pgrep -f -- '--wayland-app-id=tv[.]phone'")
            tv.fail("journalctl -o cat | grep -E 'tv-app-${stream.app}[.]service: Killing process .* SIGKILL'")
            phone.succeed("systemctl stop rotate")
    '';
}
