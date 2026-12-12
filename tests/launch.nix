{
    name = "launch";

    nodes.machine = {
        config,
        lib,
        pkgs,
        aspects,
        self,
        ...
    }: let
        sock = config.environment.sessionVariables.SWAYSOCK;
        events = pkgs.writeShellScript "record-events" ''
            ${config.programs.sway.package}/bin/swaymsg -s ${sock} -t subscribe -m '["window","workspace"]' \
                | ${pkgs.jq}/bin/jq --unbuffered -c '{t: (now * 1000 | floor), change, app: .container.app_id, ws: .current.name, fs: .container.fullscreen_mode, rect: .container.rect, geometry: .container.geometry, visible: .container.visible}' > "$1/events.jsonl"
        '';
        frames = pkgs.writeShellScript "record-frames" ''
            screen=$(${config.programs.sway.package}/bin/swaymsg -s ${sock} -t get_outputs | ${pkgs.jq}/bin/jq -r 'map(select(.name | startswith("HEADLESS-") | not)) | first | .name')
            end=$(($(date +%s) + $2))
            i=0
            while [ "$(date +%s)" -lt "$end" ]; do
                ${pkgs.grim}/bin/grim -o "$screen" -t jpeg -q 80 "$1/$(printf %05d "$i")-$(date +%s%3N).jpg"
                i=$((i + 1))
            done
            for frame in "$1"/*.jpg; do
                ${pkgs.imagemagick}/bin/magick -define jpeg:size=240x135 "$frame" -format '%f %[fx:mean*255]\n' info:
            done > "$1/brightness.part"
            mv "$1/brightness.part" "$1/brightness.txt"
        '';
        spinner = pkgs.writeShellScript "record-spinner" ''
            for i in $(seq -w 1 "$3"); do
                ${pkgs.grim}/bin/grim -g "$2" -t png -l 0 "$1/$(date +%s%3N).png"
            done
            for frame in "$1"/*.png; do
                ${pkgs.imagemagick}/bin/magick "$frame" -colorspace gray -threshold 85% txt:- \
                    | ${pkgs.gawk}/bin/awk -v t="$(basename "$frame" .png)" -F'[,: ]+' '/#FFFFFF|gray\(255\)|white/ {x += $1; y += $2; n++} END {print t, x / n, y / n, n}'
            done > "$1/spinner.part"
            mv "$1/spinner.part" "$1/spinner.txt"
        '';
        beside = pkgs.writeShellScript "record-home" ''
            while true; do
                ${config.programs.sway.package}/bin/swaymsg -s ${sock} -t subscribe -m '["window"]' | while read -r _; do
                    ${config.programs.sway.package}/bin/swaymsg -s ${sock} -t get_tree \
                        | ${pkgs.jq}/bin/jq -c '[.. | objects | select(.type? == "workspace") | select(any(.. | objects; .app_id? == "tv.launcher")) | [.. | objects | select(.pid? != null) | (.app_id // "none")]] | add'
                done
                sleep 0.2
            done >> "$1"
        '';
    in {
        imports = with aspects; [kiosk vm-display];
        virtualisation = {
            memorySize = 4096;
            cores = 2;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
        };
        tv.display = {
            width = 1920;
            height = 1080;
            scale = 1.0;
        };
        environment = {
            sessionVariables.WLR_RENDERER = "pixman";
            etc = {
                "record-events".source = events;
                "record-frames".source = frames;
                "record-spinner".source = spinner;
                "record-home".source = beside;
            };
        };
        systemd.user.services.tv-launcher.environment.QSG_INFO = "1";
        tv = {
            apps = let
                dummy = id: "${pkgs.foot}/bin/foot --app-id=dummy-${id}";
                extra = id: {
                    name = "Dummy ${lib.toUpper id}";
                    command = dummy id;
                };
            in
                lib.mkForce (lib.mapAttrs (id: app:
                    if id == "moonfin" || id == "youtube"
                    then app
                    else app // {command = dummy id;})
                self.nixosConfigurations.tv-vm.config.tv.apps
                // {
                    d = extra "d";
                    e = extra "e";
                    s = extra "s";
                    # starts slowly (the spinner check opens it, third tile)
                    slow = extra "slow" // {command = "${pkgs.coreutils}/bin/sleep 60; exec ${dummy "slow"}";};
                });
            launcher.apps = ["youtube" "moonfin" "slow" "d" "moonlight" "s" "e" "zdf" "phone" "cast"];
            launcher.wallpaper.sources = lib.mkForce [
                {
                    type = "local";
                    path = ./fixtures/wallpaper;
                }
            ];
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        inherit (nodes.machine.nixpkgs) pkgs;
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        runtime = builtins.dirOf sock;
        inherit (nodes.machine.tv.launcher) layout theme;
        inherit (layout.card) width height spacing spinnerMargin;
        zoom = theme.focus.scale;
        third = layout.inset + 2 * (width + spacing);
        top = 1080 - layout.bottom - height;
        scaled = origin: extent: offset: builtins.floor (origin + extent / 2.0 + (offset - extent / 2.0) * zoom);
        spinnerSize = builtins.floor (theme.size.spinner * zoom);
        spinnerBox = "\\\"${toString (scaled third width (width - spinnerMargin - theme.size.spinner))},${toString (scaled top height (height - spinnerMargin - theme.size.spinner))} ${toString spinnerSize}x${toString spinnerSize}\\\"";
        spinnerTurn = theme.motion.spinner;
        index = id: pkgs.lib.lists.findFirstIndex (app: app.id == id) null nodes.machine.tv.launcher.apps;
        holdFor = theme.motion.longPress * 2;
        dotSize = 2 * theme.size.marker;
        dotBox = "\"${toString dotSize}x${toString dotSize}+${toString (layout.inset + index "d" * (width + spacing) + width / 2 - dotSize / 2)}+${toString (top + height + layout.card.marker + theme.size.marker / 2 - dotSize / 2)}\"";
    in ''
        import json
        import math
        import subprocess

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtime} WAYLAND_DISPLAY=wayland-1 {cmd}'")

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def focused_app():
            return list(focused(json.loads(as_tv("swaymsg -s ${sock} -t get_tree"))))

        def showing(app):
            workspaces = json.loads(as_tv("swaymsg -s ${sock} -t get_workspaces"))
            return any(w["focused"] and w["name"] == f"app-{app}" for w in workspaces)

        def unit(app, prop):
            return machine.execute(f"systemctl --user --machine=tv@.host show -p {prop} --value tv-app-{app}")[1].strip()

        def frozen(app):
            return "frozen 1" in machine.succeed(f"cat /sys/fs/cgroup{unit(app, 'ControlGroup')}/app/cgroup.events")

        def journal():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat")

        def home():
            as_tv("tv-home")
            retry(lambda _: "tv.launcher" in focused_app(), timeout_seconds=30)
            machine.sleep(2)
            shown = [w["name"] for w in json.loads(as_tv("swaymsg -s ${sock} -t get_workspaces")) if w["focused"]]
            assert shown == ["home"], f"Home left {shown} on screen, focused {focused_app()}"
            launcher_alone()

        def beside_launcher():
            return [json.loads(line) for line in machine.succeed("cat /tmp/home.jsonl").splitlines() if line.strip()]

        def launcher_alone():
            stray = [views for views in beside_launcher() if views not in (None, ["tv.launcher"])]
            assert not stray, f"a window shared the launcher's workspace: {stray}"

        def record(name, keys, seconds):
            directory = f"/tmp/{name}"
            machine.succeed(f"rm -rf {directory} && mkdir -p {directory} && chown tv {directory}")
            as_tv(f"/etc/record-events {directory} > /dev/null 2>&1 &")
            as_tv(f"/etc/record-frames {directory} {seconds} > /dev/null 2>&1 &")
            machine.sleep(1)
            for key in keys[:-1]:
                machine.send_key(key)
            machine.sleep(1)
            pressed = int(machine.succeed("date +%s%3N"))
            machine.send_key(keys[-1])
            machine.sleep(seconds)
            retry(lambda _: machine.succeed(f"test -s {directory}/brightness.txt || echo no") == "", timeout_seconds=300)
            machine.succeed("pkill -x swaymsg || true")
            machine.succeed(f"tar -C /tmp -cf {directory}.tar {name}")
            machine.copy_from_machine(f"{directory}.tar")
            events = [json.loads(line) for line in machine.succeed(f"cat {directory}/events.jsonl").splitlines()]
            frames = sorted((int(f.split("-")[1].split(".")[0]), float(b)) for f, b in (line.split() for line in machine.succeed(f"cat {directory}/brightness.txt").splitlines()))
            launcher = frames[0][1]
            visible = next((t for t, b in frames if abs(b - launcher) > 20), None)
            assert visible is not None, f"{name} never showed"
            print(f"{name}: OK to app on screen in {visible - pressed} ms")
            return events, [b for _, b in frames], visible - pressed

        def clean(name, events, brightness, took):
            for event in events:
                print(name, event)
            runs = []
            for value in brightness:
                if runs and abs(runs[-1][0] - value) < 2:
                    runs[-1][1] += 1
                else:
                    runs.append([value, 1])
            print(name, "frames (mean brightness x count):", [(round(v), n) for v, n in runs])
            assert not [e for e in events if e["app"] == "tv.launcher" and e["change"] == "fullscreen_mode"], "the launcher left fullscreen"
            shown = next(i for i, e in enumerate(events) if e["change"] == "focus" and e["app"] not in (None, "tv.launcher"))
            assert events[shown]["fs"] == 1, f"{name} was shown without fullscreen"
            assert not [e for e in events[shown:] if e["change"] == "fullscreen_mode"], f"{name} changed fullscreen on screen"
            assert min(brightness) > 15, f"{name}: a black frame on screen"

        machine.wait_for_file("${sock}")
        retry(lambda _: "tv.launcher" in focused_app(), timeout_seconds=60)
        machine.succeed("touch /tmp/home.jsonl && chown tv /tmp/home.jsonl")
        as_tv("/etc/record-home /tmp/home.jsonl > /dev/null 2>&1 &")
        retry(lambda _: "wallpaper: showing" in machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat"), timeout_seconds=60)
        machine.sleep(3)

        clean("moonfin", *record("moonfin", ["right", "ret"], 20))
        assert "tv.launcher" not in focused_app()
        pid = unit("moonfin", "MainPID")

        home()
        assert frozen("moonfin")
        machine.screenshot("background-dot")
        events, brightness, took = record("moonfin-again", ["right", "ret"], 6)
        clean("moonfin-again", events, brightness, took)
        assert took < 300, f"moonfin came back from the background in {took} ms"
        assert unit("moonfin", "MainPID") == pid, "moonfin restarted"
        assert not frozen("moonfin")
        assert "launch moonfin: Resumed" in journal()

        home()
        clean("youtube", *record("youtube", ["ret"], 20))
        assert not machine.succeed("systemctl --user --machine=tv@.host list-units --all --plain --no-legend 'app-org.chromium*'").strip(), "chromium left its unit"
        chromium = machine.succeed(f"cat /sys/fs/cgroup{unit('youtube', 'ControlGroup')}/app/cgroup.procs").split()
        assert len(chromium) >= 3, chromium
        home()
        assert frozen("youtube")
        machine.send_key("ret")
        retry(lambda _: showing("youtube"), timeout_seconds=30)
        retry(lambda _: "launch youtube: Resumed" in journal(), timeout_seconds=10)
        assert not frozen("youtube")
        machine.succeed("systemctl --user --machine=tv@.host kill -s KILL tv-app-youtube")
        retry(lambda _: "gone: youtube" in journal(), timeout_seconds=30)
        retry(lambda _: "tv.launcher" in focused_app(), timeout_seconds=30)
        starts = journal().count("launch youtube: Started")
        machine.sleep(2)
        machine.send_key("ret")
        retry(lambda _: showing("youtube"), timeout_seconds=30)
        assert journal().count("launch youtube: Started") == starts + 1, "the crashed app was not started afresh"
        assert "gone: youtube" in journal()

        home()
        as_tv("tv-launch d")
        retry(lambda _: "dummy-d" in focused_app(), timeout_seconds=30)
        home()
        assert unit("moonfin", "ActiveState") == "active"
        as_tv("tv-launch e")
        retry(lambda _: "dummy-e" in focused_app(), timeout_seconds=30)
        retry(lambda _: unit("moonfin", "ActiveState") in ("inactive", ""), timeout_seconds=30)
        for app in ["youtube", "d", "e"]:
            assert unit(app, "ActiveState") == "active", app
        assert "moonfin makes room for e" in journal()

        home()
        assert frozen("e")
        starts = journal().count("launch e: Started")
        machine.succeed("systemctl --user --machine=tv@.host kill -s KILL tv-app-e")
        retry(lambda _: "gone: e" in journal(), timeout_seconds=30)
        assert unit("e", "ActiveState") in ("inactive", "")
        as_tv("tv-launch d")
        retry(lambda _: "dummy-d" in focused_app(), timeout_seconds=30)
        home()
        as_tv("tv-launch e")
        retry(lambda _: "dummy-e" in focused_app(), timeout_seconds=30)
        assert journal().count("launch e: Started") == starts + 1, "the killed frozen app was not started afresh"

        def to_tile(index):
            for _ in range(${toString (builtins.length nodes.machine.tv.launcher.apps)}):
                machine.send_key("left")
            for _ in range(index):
                machine.send_key("right")
            machine.sleep(1)

        def hold_ok():
            machine.send_monitor_command("sendkey ret ${toString holdFor}")
            machine.sleep(1)

        def dot(name):
            machine.screenshot(name)
            return float(subprocess.run(
                ["${pkgs.imagemagick}/bin/magick", str(machine.out_dir / f"{name}.png"), "-crop", ${dotBox}, "-colorspace", "Gray", "-format", "%[fx:maxima*255]", "info:"],
                check=True, capture_output=True, text=True,
            ).stdout)

        home()
        to_tile(${toString (index "d")})
        hold_ok()
        machine.screenshot("menu")
        machine.send_key("esc")
        machine.sleep(1)
        resumed = journal().count("launch d: Resumed")
        machine.send_key("down")
        machine.send_key("ret")
        retry(lambda _: "dummy-d" in focused_app(), timeout_seconds=30)
        retry(lambda _: journal().count("launch d: Resumed") == resumed + 1, timeout_seconds=10)
        assert unit("d", "ActiveState") == "active"

        home()
        to_tile(${toString (index "d" - 1)})
        lit = dot("dot-before-close")
        machine.send_key("right")
        hold_ok()
        machine.send_key("down")
        machine.screenshot("menu-close")
        machine.send_key("ret")
        retry(lambda _: unit("d", "ActiveState") in ("inactive", ""), timeout_seconds=30)
        retry(lambda _: "close d" in journal(), timeout_seconds=10)
        assert "tv.launcher" in focused_app()
        machine.send_key("left")
        machine.sleep(2)
        unlit = dot("dot-after-close")
        print(f"running dot of d: {lit:.0f} before the close, {unlit:.0f} after")
        assert lit > 150 and unlit < lit - 80, f"the running dot did not go: {lit} -> {unlit}"

        home()
        pid = unit("e", "MainPID")
        to_tile(${toString (index "e")})
        hold_ok()
        machine.send_key("down")
        machine.send_key("down")
        machine.send_key("ret")
        retry(lambda _: "dummy-e" in focused_app(), timeout_seconds=30)
        assert unit("e", "MainPID") not in ("0", pid), "restart kept the old process"
        assert "close e" in journal()

        def shows_of_s():
            return journal().count("starting: showing s\n")

        home()
        shows = shows_of_s()
        to_tile(${toString (index "s")})
        machine.send_key("ret")
        retry(lambda _: shows_of_s() == shows + 1 and showing("s"), timeout_seconds=90)
        pid = unit("s", "MainPID")
        home()
        to_tile(${toString (index "s")})
        hold_ok()
        machine.send_key("down")
        machine.send_key("down")
        machine.send_key("ret")
        retry(lambda _: shows_of_s() == shows + 2 and showing("s"), timeout_seconds=90)
        assert unit("s", "MainPID") not in ("0", pid), "Restart kept the old process of s"
        launcher_alone()

        home()
        to_tile(${toString (index "s")})
        hold_ok()
        machine.send_key("down")
        machine.send_key("ret")
        machine.send_key("ret")
        retry(lambda _: "close s\n" in journal(), timeout_seconds=30)
        retry(lambda _: shows_of_s() == shows + 3 and showing("s"), timeout_seconds=90)
        assert journal().count("launch s: Started") == 3, "Close then OK did not start s afresh"
        launcher_alone()

        home()
        machine.screenshot("back-home")
        machine.send_key("right")
        machine.send_key("right")
        machine.sleep(1)
        machine.send_key("ret")
        machine.sleep(3)
        machine.screenshot("spinner")
        machine.succeed("rm -rf /tmp/spinner && mkdir /tmp/spinner && chown tv /tmp/spinner")
        as_tv("/etc/record-spinner /tmp/spinner ${spinnerBox} 40")
        samples = [line.split() for line in machine.succeed("cat /tmp/spinner/spinner.txt").splitlines()]
        size = ${toString spinnerSize}
        angles = []
        for t, x, y, n in samples:
            angles.append((int(t), math.degrees(math.atan2(float(y) - size / 2, float(x) - size / 2))))
        turned, rates = 0.0, []
        for (t0, a0), (t1, a1) in zip(angles, angles[1:]):
            step = (a1 - a0 + 180) % 360 - 180
            turned += step
            rates.append(step / (t1 - t0))
        seconds = (angles[-1][0] - angles[0][0]) / 1000
        turn = 360 * seconds / turned if turned else float("inf")
        print("spinner samples:", angles)
        print(f"spinner: {turned:.0f} degrees in {seconds:.2f} s, one turn in {turn * 1000:.0f} ms (configured ${toString spinnerTurn} ms)")
        assert abs(turn * 1000 - ${toString spinnerTurn}) <= 0.3 * ${toString spinnerTurn}, f"spinner turns once in {turn * 1000:.0f} ms"
        assert all(r >= 0 for r in rates), f"spinner jumps backwards: {rates}"
        assert len(beside_launcher()) > 20, "the launcher's workspace was hardly watched"
        launcher_alone()
    '';
}
