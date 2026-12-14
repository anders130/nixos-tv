# Suspend on a PC (tv.power.suspendAfter). Covered here: the remote's USB
# device gets wakeup enabled (QEMU's USB tablet stands in for the remote);
# `tv-power resumed`, what tv-resume runs after a suspend, wakes the box from
# standby; and after the minute in standby the box suspends to RAM through
# logind (the VM reaches S3). Not covered: the resume itself. QEMU's USB
# controllers hang on S3 resume and, without them, the test driver loses the
# guest; real hardware has to show it.
{
    name = "suspend";

    nodes.machine = {
        lib,
        pkgs,
        aspects,
        ...
    }: let
        app = id: {
            name = "App ${lib.toUpper id}";
            command = "${pkgs.foot}/bin/foot --app-id=dummy-${id}";
        };
    in {
        imports = with aspects; [kiosk pc];
        tv = {
            power.suspendAfter = 1;
            # QEMU's USB tablet as the remote: its wakeup rule applies to it.
            remote = {
                ids = "0627:0001";
                home = "homepage";
                back = "back";
                ok = "enter";
                power = "power";
                volumeUp = "volumeup";
                volumeDown = "volumedown";
            };
            launcher.apps = ["a"];
            apps = lib.mkForce {a = app "a";};
            launcher.wallpaper.enable = false;
        };
        virtualisation = {
            memorySize = 3072;
            qemu.options = ["-vga none -device virtio-gpu-pci"];
            # virtiofs cannot suspend: the store on a disk image, no shared
            # directories.
            useNixStoreImage = true;
            mountHostNixStore = false;
            sharedDirectories = lib.mkForce {};
        };
        environment.sessionVariables.WLR_RENDERER = "pixman";
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
    in ''
        import json

        def power_log():
            return machine.succeed("journalctl -b _SYSTEMD_USER_UNIT=tv-power.service -o cat")

        def wait_power_log(text):
            machine.wait_until_succeeds(f"journalctl -b _SYSTEMD_USER_UNIT=tv-power.service -o cat | grep -qF '{text}'", timeout=30)

        def powered():
            outputs = json.loads(machine.succeed("su tv -c 'swaymsg -s ${sock} -r -t get_outputs'"))
            return [o["power"] for o in outputs if not o["name"].startswith("HEADLESS-")][0]

        machine.wait_for_file("${sock}")
        machine.wait_until_succeeds("test -p /run/user/$(id -u tv)/tv-power.fifo", timeout=60)

        with subtest("the remote may wake the box"):
            machine.succeed("udevadm verify --no-style /etc/udev/rules.d/*.rules")
            machine.succeed("for d in /sys/bus/usb/devices/*; do [ \"$(cat $d/idVendor 2>/dev/null):$(cat $d/idProduct 2>/dev/null)\" = 0627:0001 ] && grep -qx enabled $d/power/wakeup && exit 0; done; exit 1")

        with subtest("resumed: the box wakes from standby"):
            machine.succeed("tv-power standby")
            wait_power_log("standby: requested")
            retry(lambda _: not powered(), timeout_seconds=15)
            # What tv-resume runs (only after a suspend that succeeded).
            machine.succeed("systemctl show -P ExecStart tv-resume.service | grep -q 'tv-power resumed'")
            machine.succeed("systemctl show -P ExecCondition tv-resume.service | grep -q tv-suspended")
            machine.succeed("tv-power resumed")
            wait_power_log("wake: resumed from suspend")
            retry(lambda _: powered(), timeout_seconds=15)

        with subtest("standby, and a minute later suspend"):
            machine.succeed("tv-power standby")
            retry(lambda _: not powered(), timeout_seconds=15)
            machine.sleep(30)
            assert "suspend:" not in power_log(), "not before the minute is up"
            machine.wait_for_console_text("suspend: 1 min in standby", timeout=60)
            # No guest commands while it sleeps: they would wait for it.
            retry(lambda _: "suspended" in machine.send_monitor_command("info status"), timeout_seconds=60)
            machine.crash()
    '';
}
