let
    port = 8080;
in {
    name = "youtube";

    nodes.machine = {
        config,
        pkgs,
        aspects,
        ...
    }: let
        codecs = {
            vp9 = ''video/webm; codecs="vp9"'';
            vp09 = ''video/mp4; codecs="vp09.00.40.08"'';
            av1 = ''video/mp4; codecs="av01.0.08M.08"'';
            avc = ''video/mp4; codecs="avc1.640028"'';
            aac = ''audio/mp4; codecs="mp4a.40.2"'';
            opus = ''audio/webm; codecs="opus"'';
        };
        site = pkgs.writeTextDir "index.html" ''
            <!doctype html>
            <html><body><script>
            const codecs = ${builtins.toJSON codecs};
            const video = document.createElement("video");
            const report = async () => {
                const page = {};
                for (const [name, type] of Object.entries(codecs)) {
                    const info = await navigator.mediaCapabilities.decodingInfo(
                        name === "aac" || name === "opus"
                            ? {type: "media-source", audio: {contentType: type, channels: "2", bitrate: 128000, samplerate: 48000}}
                            : {type: "media-source", video: {contentType: type, width: 1920, height: 1080, bitrate: 4000000, framerate: 30}});
                    page[name] = [MediaSource.isTypeSupported(type), video.canPlayType(type) !== "", info.supported];
                }
                const worker = new Worker(URL.createObjectURL(new Blob([
                    "postMessage(Object.fromEntries(Object.entries(" + JSON.stringify(codecs) + ").map(([n, t]) => [n, MediaSource.isTypeSupported(t)])))",
                ])));
                worker.onmessage = (event) => {
                    fetch("/report?" + new URLSearchParams({page: JSON.stringify(page), worker: JSON.stringify(event.data)}));
                };
            };
            report();
            </script></body></html>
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
        tv.youtube = {
            url = "http://127.0.0.1:${toString port}/";
            h264Only = true;
        };
        systemd.services.youtube-fixture = {
            wantedBy = ["multi-user.target"];
            serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 -m http.server ${toString port} --bind 127.0.0.1 --directory ${site}";
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        runtimeDir = builtins.dirOf sock;
    in ''
        import json
        import re
        import urllib.parse

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} WAYLAND_DISPLAY=wayland-1 SWAYSOCK=${sock} {cmd}'")

        def report(_):
            found = re.search(r'"GET /report\?(\S+) HTTP', machine.succeed("journalctl -u youtube-fixture -o cat"))
            if not found:
                return None
            return {k: json.loads(v[0]) for k, v in urllib.parse.parse_qs(found.group(1)).items()}

        machine.wait_for_file("${sock}")
        machine.wait_for_unit("youtube-fixture.service")

        with subtest("with tv.youtube.h264Only the page sees no VP8/VP9/AV1, but H.264 and audio"):
            as_tv("tv-launch youtube")
            retry(lambda _: report(None) is not None, timeout_seconds=120)
            seen = report(None)
            print(seen)
            page = seen["page"]
            for name in ("vp9", "vp09", "av1"):
                assert page[name] == [False, False, False], f"{name} still offered: {page[name]}"
            assert page["avc"] == [True, True, True], f"H.264 refused: {page['avc']}"
            assert page["aac"][0] and page["opus"][0], f"audio refused: {page}"

        with subtest("control: Chromium itself plays VP9 (seen from a worker, where the extension does not reach)"):
            assert seen["worker"]["vp9"] and seen["worker"]["avc"], seen["worker"]
    '';
}
