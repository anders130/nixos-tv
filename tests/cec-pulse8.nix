# CEC on a PC through a Pulse-Eight USB-CEC adapter: the out-of-tree driver
# binds the adapter (emulated on a pty, attached with inputattach as the udev
# rule does for the real one), tv-cec gives it the physical address from the
# EDID of the screen showing the picture (an HDMI screen at 1.0.0.0 here),
# and tv-power uses it: our input becomes the active source on the bus.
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
            qemu.options = ["-vga none -device virtio-gpu-pci"];
        };
        environment = {
            sessionVariables.WLR_RENDERER = "pixman";
            systemPackages = [pkgs.edid-decode];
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
            script = "exec ${emulator}/bin/pulse8-emulator /var/lib/cec.log";
        };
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
    '';
}
