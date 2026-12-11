{
    name = "volume";

    nodes.machine = {
        config,
        lib,
        pkgs,
        aspects,
        ...
    }: let
        remoteDevice = pkgs.writers.writePython3Bin "remote-device" {
            libraries = [pkgs.python3Packages.evdev];
            flakeIgnore = ["E501"];
        } (builtins.readFile ./remote-device.py);
    in {
        imports = with aspects; [kiosk remote];
        tv = {
            volume.mode = "cec";
            apps = lib.mkForce {};
        };
        virtualisation.qemu.options = ["-vga none -device virtio-gpu-pci"];
        environment = {
            sessionVariables.WLR_RENDERER = "pixman";
            systemPackages = [remoteDevice];
        };
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        boot = {
            kernelModules = ["uinput" "vivid"];
            extraModulePackages = [(config.boot.kernelPackages.callPackage ../pkgs/vivid.nix {})];
            extraModprobeConfig = "options vivid n_devs=1 num_inputs=1 input_types=0x03 num_outputs=1 output_types=0x01";
        };
        services.udev.extraRules = ''
            SUBSYSTEM=="input", ATTRS{name}=="vivid-*", ENV{LIBINPUT_IGNORE_DEVICE}="1"
        '';
        systemd.services.hdmi-sink = {
            description = "Emulated TV with an audio system on vivid's HDMI input";
            wantedBy = ["multi-user.target"];
            before = ["greetd.service"];
            path = [pkgs.v4l-utils];
            serviceConfig = {
                Type = "oneshot";
                RemainAfterExit = true;
            };
            script = ''
                until [ -e /dev/video0 ] && [ -e /dev/cec1 ]; do sleep 0.1; done
                v4l2-ctl -d /dev/video0 -c hdmi_000_0_is_connected_to=2
                cec-ctl -s -a vivid-000-vid-cap0 --tv --audio --cec-version-1.4 -o Sink
            '';
        };
        services.pipewire.extraConfig.pipewire."10-null-sink"."context.objects" = [
            {
                factory = "adapter";
                args = {
                    "factory.name" = "support.null-audio-sink";
                    "node.name" = "null-sink";
                    "media.class" = "Audio/Sink";
                    "audio.position" = ["FL" "FR"];
                };
            }
        ];
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        runtimeDir = "/run/user/${toString nodes.machine.users.users.tv.uid}";
    in ''
        import re

        sink = "-a vivid-000-vid-cap0"

        def user(cmd):
            return machine.succeed(f"systemctl --user --machine=tv@.host {cmd}")

        def journal():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-volume.service -o cat")

        def wait_log(text):
            retry(lambda _: text in journal(), timeout_seconds=30)

        def press(key, seconds=0.1):
            machine.succeed(f"echo {key} {seconds} > /tmp/remote.fifo")

        def volume():
            return machine.succeed("su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} wpctl get-volume @DEFAULT_AUDIO_SINK@'").strip()

        def watch():
            machine.succeed("systemctl stop sink-monitor || true; rm -f /tmp/cec.log")
            machine.succeed(f"systemd-run -E PATH=/run/current-system/sw/bin --unit=sink-monitor sh -c 'stdbuf -oL cec-ctl -s {sink} -m > /tmp/cec.log'")
            machine.wait_until_succeeds("grep -q 'Initial Event' /tmp/cec.log")

        def messages():
            log = machine.succeed("cat /tmp/cec.log")
            return re.findall(r"Received from .*? \((\d+) to (\d+)\): (\S+)[^\n]*(?:\n\s+ui-cmd: (\S+))?", log)

        def pressed(ui, to):
            return [m for m in messages() if m[1] == to and m[2] == "USER_CONTROL_PRESSED" and m[3] == ui]

        def released(to):
            return [m for m in messages() if m[1] == to and m[2] == "USER_CONTROL_RELEASED"]

        def restart_daemon():
            user("restart tv-volume")

        machine.wait_for_unit("hdmi-sink.service")
        machine.succeed("mkfifo /tmp/remote.fifo")
        machine.succeed("systemd-run --unit=remote-device remote-device /tmp/remote.fifo")
        machine.wait_until_succeeds("journalctl -u keyd | grep -q \"DEVICE: match.*1915:1001\"")
        machine.wait_until_succeeds("su tv -c 'XDG_RUNTIME_DIR=${runtimeDir} wpctl inspect @DEFAULT_AUDIO_SINK@' | grep -q null-sink", timeout=60)
        wait_log("CEC volume on /dev/cec1")
        assert "to logical address 5" in journal(), journal()
        assert "--release XF86AudioRaiseVolume" in machine.succeed("cat /etc/tv/sway.conf")
        status = machine.succeed(f"cec-ctl -s {sink} -t 4 --give-device-power-status")
        assert "pwr-state: on" in status and "Timeout" not in status, status

        with subtest("a tap sends one press and a release to the audio system"):
            watch()
            before = volume()
            press("KEY_VOLUMEUP", 0.1)
            retry(lambda _: len(released("5")) == 1, timeout_seconds=10)
            assert len(pressed("volume-up", "5")) == 1, messages()
            assert volume() == before

        with subtest("holding repeats the press until the key is released"):
            watch()
            press("KEY_VOLUMEDOWN", 2)
            retry(lambda _: len(released("5")) == 1, timeout_seconds=10)
            count = len(pressed("volume-down", "5"))
            assert 5 <= count <= 9, messages()
            machine.sleep(2)
            assert len(pressed("volume-down", "5")) == count, messages()
            assert len(released("5")) == 1, messages()

        with subtest("mute is one press and a release"):
            watch()
            press("KEY_MUTE", 1)
            retry(lambda _: len(released("5")) == 1, timeout_seconds=10)
            assert len(pressed("mute", "5")) == 1, messages()

        with subtest("Feature Abort switches to the local volume"):
            machine.succeed(f"cec-ctl -s {sink} -f 5 -t 4 --feature-abort abort-msg=0x44,reason=unrecognized-op")
            wait_log("refused the volume keys (Feature Abort)")
            watch()
            before = volume()
            press("KEY_VOLUMEDOWN")
            retry(lambda _: volume() != before, timeout_seconds=10)
            assert pressed("volume-down", "5") == [], messages()

        with subtest("without an audio system the TV gets the keys"):
            machine.succeed(f"cec-ctl -s {sink} -C && cec-ctl -s {sink} --tv -o Sink")
            restart_daemon()
            retry(lambda _: journal().count("CEC volume on /dev/cec1") == 2, timeout_seconds=30)
            assert re.findall(r"CEC volume on .*", journal())[-1].endswith("to logical address 0"), journal()
            watch()
            press("KEY_VOLUMEUP", 0.1)
            retry(lambda _: len(released("0")) == 1, timeout_seconds=10)
            assert len(pressed("volume-up", "0")) == 1, messages()

        with subtest("no answer on the bus falls back to the local volume"):
            machine.succeed(f"cec-ctl -s {sink} -C")
            restart_daemon()
            wait_log("CEC volume unavailable (no answer from logical address 5 or 0), using local PipeWire volume")
            before = volume()
            press("KEY_VOLUMEUP")
            retry(lambda _: volume() != before, timeout_seconds=10)

        with subtest("no connected CEC adapter falls back to the local volume"):
            machine.succeed("systemctl stop sink-monitor")
            user("stop tv-volume")
            machine.succeed("v4l2-ctl -d /dev/video0 -c hdmi_000_0_is_connected_to=1")
            user("start tv-volume")
            wait_log("CEC volume unavailable (no connected CEC adapter), using local PipeWire volume")
            before = volume()
            press("KEY_VOLUMEDOWN")
            retry(lambda _: volume() != before, timeout_seconds=10)
            assert journal().count("no connected CEC adapter") == 1
    '';
}
