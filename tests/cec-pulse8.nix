# CEC on a PC through a Pulse-Eight USB-CEC adapter: the out-of-tree driver
# binds the adapter (emulated on a pty, attached with inputattach as the udev
# rule does for the real one), tv-cec gives it the physical address from the
# EDID of the screen showing the picture (an HDMI screen at 1.0.0.0 here),
# and tv-power uses it: our input becomes the active source on the bus.
# Moved to another HDMI input (a new EDID and a hot-plug), the adapter gets
# the new address and the TV routing to it wakes the box.
{
    name = "cec-pulse8";

    nodes.machine = {
        lib,
        pkgs,
        aspects,
        ...
    }: let
        emulator = pkgs.writers.writePython3Bin "pulse8-emulator" {flakeIgnore = ["E501"];} (builtins.readFile ./pulse8-emulator.py);
        edid = pkgs.runCommand "edid-hdmi" {nativeBuildInputs = [pkgs.python3];} ''
            mkdir -p $out/lib/firmware/edid
            python3 ${./edid-hdmi.py} $out/lib/firmware/edid/hdmi.bin
            python3 ${./edid-hdmi.py} $out/lib/firmware/edid/hdmi-2.bin 2.0.0.0
        '';
        app = id: {
            name = "App ${lib.toUpper id}";
            command = "${pkgs.foot}/bin/foot --app-id=dummy-${id}";
        };
    in {
        imports = with aspects; [kiosk pc];
        tv = {
            volume.mode = "cec";
            launcher.apps = ["a"];
            apps = lib.mkForce {a = app "a";};
            launcher.wallpaper.enable = false;
        };
        virtualisation = {
            memorySize = 3072;
            qemu.options = ["-vga none -device bochs-display"];
        };
        environment = {
            sessionVariables.WLR_RENDERER = "pixman";
            systemPackages = [pkgs.edid-decode];
            etc."tv-test/hdmi-2.bin".source = "${edid}/lib/firmware/edid/hdmi-2.bin";
        };
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        # The screen: an HDMI TV's EDID in place of QEMU's.
        hardware.firmware = [edid];
        boot = {
            kernelParams = ["drm.edid_firmware=Virtual-1:edid/hdmi.bin"];
        };
        systemd.services.pulse8 = {
            description = "Emulated Pulse-Eight USB-CEC adapter";
            wantedBy = ["multi-user.target"];
            before = ["greetd.service"];
            path = [pkgs.linuxConsoleTools];
            script = "exec ${emulator}/bin/pulse8-emulator /var/lib/cec.log /run/tv-bus";
        };
        # A VM has no hot-plug detection: a synthetic uevent (an argument
        # gets the prefix SYNTH_ARG_) stands in for the real one.
        services.udev.packages = [
            (pkgs.writeTextDir "lib/udev/rules.d/10-test-hotplug.rules" ''
                SUBSYSTEM=="drm", ACTION=="change", ENV{SYNTH_ARG_HOTPLUG}=="1", ENV{HOTPLUG}="1"
            '')
        ];
        system.stateVersion = "26.11";
    };

    testScript = ''
        # A real adapter (USB, ttyACM) starts inputattach from udev: the rule
        # and the unit it starts exist (the hot-plug itself needs the USB device).
        machine.succeed("udevadm verify --no-style /etc/udev/rules.d/*.rules")
        machine.succeed("grep -q 'tv-pulse8-cec@%k.service' /etc/udev/rules.d/*.rules")
        machine.succeed("systemctl show -P ExecStart tv-pulse8-cec@ttyACM0.service | grep -q 'inputattach --pulse8-cec /dev/ttyACM0 '")

        machine.wait_for_unit("pulse8.service")
        machine.wait_until_succeeds("cec-ctl -d /dev/cec0 | grep -q 'Driver.*pulse8-cec'", timeout=60)
        print(machine.succeed("cat /sys/class/drm/card*-Virtual-1/status; edid-decode /sys/class/drm/card*-Virtual-1/edid | grep -i 'physical address'"))

        # tv-power finds the adapter, which has no address of its own until
        # tv-cec sets it from the screen's EDID, and claims the TV's input.
        machine.wait_until_succeeds("journalctl -b | grep -q 'CEC power control on /dev/cec0 (physical address 1.0.0.0)'", timeout=120)
        machine.succeed("journalctl -b | grep -q 'tv-cec: /dev/cec0: physical address 1.0.0.0 from /sys/class/drm/card.-Virtual-1/edid'")
        machine.wait_until_succeeds("grep -q '^4f:82:10:00$' /var/lib/cec.log", timeout=30)
        print(machine.succeed("cec-ctl -d /dev/cec0; cat /var/lib/cec.log"))

        def power_log():
            return machine.succeed("journalctl -b _SYSTEMD_USER_UNIT=tv-power.service -o cat")

        def wait_power_log(text):
            machine.wait_until_succeeds(f"journalctl -b _SYSTEMD_USER_UNIT=tv-power.service -o cat | grep -qF '{text}'", timeout=30)

        def tv_says(frame):
            machine.succeed(f"echo {frame} > /run/tv-bus")

        with subtest("another HDMI input: the address follows the screen"):
            # The screen of the new input (an EDID with 2.0.0.0), then the
            # hot-plug the graphics card would report (bochs reads the EDID
            # again whenever the outputs are probed).
            debugfs = machine.succeed("ls -d /sys/kernel/debug/dri/*/Virtual-1 | head -n 1").strip()
            machine.succeed(f"cat /etc/tv-test/hdmi-2.bin > {debugfs}/edid_override")
            machine.succeed("echo 'change 00000000-0000-0000-0000-000000000000 HOTPLUG=1' > $(dirname $(readlink -f /sys/class/drm/card*-Virtual-1))/uevent")
            machine.wait_until_succeeds("journalctl -b -u tv-cec-address | grep -q 'tv-cec: /dev/cec0: physical address 2.0.0.0 from'", timeout=60)
            machine.wait_until_succeeds("grep -q '^4f:84:20:00:04$' /var/lib/cec.log", timeout=30)
            wait_power_log("CEC physical address now 2.0.0.0")

        with subtest("the TV routes to the new address, not the old one"):
            tv_says("0f:36")  # <Standby>
            wait_power_log("standby: the TV went to standby")
            tv_says("0f:86:10:00")  # <Set Stream Path> 1.0.0.0
            machine.sleep(3)
            assert "wake:" not in power_log(), power_log()
            tv_says("0f:86:20:00")  # <Set Stream Path> 2.0.0.0
            wait_power_log("wake: the TV switched to this input")
            machine.wait_until_succeeds("grep -q '^4f:82:20:00$' /var/lib/cec.log", timeout=30)
            print(power_log())

        with subtest("tv-diag: a summary first, the CEC bus, the screen"):
            report = machine.succeed("tv-diag")
            print(report)
            summary = report.split("=====")[2]
            assert "ok  CEC: the TV answers on /dev/cec0 (we are 2.0.0.0, logical 4" in summary, summary
            assert "--  screen: TV on card0-Virtual-1, CEC address 2.0.0.0" in summary, summary
            # The VM has neither a video decoder nor a GPU.
            assert "!!  video: no hardware decoder found" in summary, summary
            assert "!!  GL: software rendering" in summary, summary
            assert "===== CEC =====" in report and "===== audio =====" in report and "===== boot =====" in report
            machine.fail("tv-diag 2>&1 | grep -i -E 'unbound variable|syntax error|command not found'")
    '';
}
