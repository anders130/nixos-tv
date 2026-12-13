# Two screens (two virtio GPUs: Virtual-1 and Virtual-2; a second output
# of one virtio GPU stays disconnected without a display window):
# tv.display.output picks one and turns the other off; the settings page
# (through tv-launcherd's socket, as the shell sends it) puts the other one
# on trial, which goes back without an answer, and keeps it when asked,
# over a sway reload; Back to the default returns to the configured one.
{
    name = "display-output";

    nodes.machine = {
        pkgs,
        aspects,
        ...
    }: {
        imports = with aspects; [kiosk vm-display];
        virtualisation = {
            memorySize = 2048;
            qemu.options = ["-vga none -device virtio-gpu-pci -device virtio-gpu-pci"];
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        tv = {
            display.output = "Virtual-2";
            launcher.wallpaper.enable = false;
        };
        environment.systemPackages = [pkgs.socat];
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        runtimeDir = builtins.dirOf sock;
        grim = "${nodes.machine.nixpkgs.pkgs.grim}/bin/grim";
    in ''
        import json

        def as_tv(cmd):
            return machine.succeed(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} SWAYSOCK=${sock} {cmd}'")

        def screens():
            found = json.loads(as_tv("swaymsg -t get_outputs"))
            return {o["name"]: o["active"] for o in found if not o["name"].startswith("HEADLESS-")}

        # The launcher's workspace, shown on that screen with the launcher on it.
        def home_on(name):
            for out in json.loads(as_tv("swaymsg -t get_tree"))["nodes"]:
                for ws in out.get("nodes", []):
                    if ws.get("name") == "home":
                        apps = [n.get("app_id") for n in ws.get("nodes", [])]
                        return out["name"] == name and "tv.launcher" in apps
            return False

        def showing(name):
            now = screens()
            return now.get(name) is True and sum(now.values()) == 1 and home_on(name)

        def socket(request):
            # Open for 3 s: the daemon drops a client whose input ended, and
            # the page comes from another thread.
            machine.succeed(f"echo {json.dumps(json.dumps(request))} > /tmp/request")
            return as_tv("tail -f /tmp/request | timeout 3 socat - ${runtimeDir}/tv-launcherd.sock || true")

        def setting(action, value=None):
            socket({"type": "setting", "section": "display", "action": action, "value": value})

        def display_rows():
            for line in socket({"type": "settings", "section": "display"}).splitlines():
                event = json.loads(line)
                if event.get("type") == "settings" and event.get("section") == "display":
                    return [(r["id"], r.get("current", False)) for r in event["rows"]]
            return []

        def state():
            status, text = machine.execute("cat /home/tv/.local/state/tv/settings.json")
            return json.loads(text) if status == 0 else {}

        # grim reaches the first GPU's output only; a picture, not a check.
        def grab(name):
            machine.execute(f"su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} WAYLAND_DISPLAY=wayland-1 ${grim} -o Virtual-1 /tmp/{name}.png'")
            if machine.execute(f"test -s /tmp/{name}.png")[0] == 0:
                machine.copy_from_machine(f"/tmp/{name}.png", "")

        start_all()
        machine.wait_for_file("${sock}")
        machine.wait_for_file("${runtimeDir}/tv-launcherd.sock")

        with subtest("tv.display.output: Virtual-2 shows with the launcher, Virtual-1 is off"):
            retry(lambda _: showing("Virtual-2"), timeout_seconds=60)

        with subtest("the settings page lists both screens, the one showing marked"):
            rows = display_rows()
            assert ("output:Virtual-1", False) in rows and ("output:Virtual-2", True) in rows, rows

        with subtest("the other screen on trial takes the launcher along; without an answer it goes back"):
            setting("output", "Virtual-1")
            retry(lambda _: showing("Virtual-1"), timeout_seconds=10)
            retry(lambda _: showing("Virtual-2"), timeout_seconds=25)
            assert "displayOutput" not in state()

        with subtest("kept, it is saved and outlasts a sway reload"):
            setting("output", "Virtual-1")
            retry(lambda _: showing("Virtual-1"), timeout_seconds=10)
            setting("keep")
            retry(lambda _: state().get("displayOutput") == "Virtual-1", timeout_seconds=10)
            machine.sleep(17)
            assert showing("Virtual-1"), "a kept screen went back"
            as_tv("swaymsg reload")
            machine.sleep(5)
            retry(lambda _: showing("Virtual-1"), timeout_seconds=20)
            # The page on the kept screen: gear (Up, Left), the Display tile.
            for k in ["up", "left", "ret", "right", "ret"]:
                machine.send_key(k)
                machine.sleep(1)
            machine.sleep(2)
            grab("display-kept")
            for k in ["esc", "esc"]:
                machine.send_key(k)
                machine.sleep(1)

        with subtest("Back to the default returns to tv.display.output"):
            setting("default")
            retry(lambda _: showing("Virtual-2"), timeout_seconds=10)
            retry(lambda _: "displayOutput" not in state(), timeout_seconds=10)
    '';
}
