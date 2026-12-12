let
    tv = apps: extra: {
        config,
        lib,
        pkgs,
        aspects,
        self,
        ...
    }: {
        imports = with aspects; [kiosk vm-display extra];
        virtualisation.qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
        environment.sessionVariables.WLR_RENDERER = "pixman";
        tv.apps = lib.mkForce (lib.mapAttrs (id: app: app // {command = "${pkgs.coreutils}/bin/sleep 120; exec ${pkgs.foot}/bin/foot --app-id=dummy-${id}";}) (apps self));
        tv.launcher.apps = builtins.filter (id: config.tv.apps ? ${id}) (map (app: app.id) self.nixosConfigurations.tv-vm.config.tv.launcher.apps);
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        system.stateVersion = "26.11";
    };
    vmApps = self: self.nixosConfigurations.tv-vm.config.tv.apps;
    pictured = {lib, ...}: {
        tv.launcher.wallpaper.sources = lib.mkForce [
            {
                type = "local";
                path = ./fixtures/wallpaper;
            }
        ];
    };
in {
    name = "launcher-look";

    enableOCR = true;

    nodes = {
        machine = tv vmApps pictured;
        hd = tv vmApps {
            imports = [pictured];
            tv.display = {
                width = 1920;
                height = 1080;
                scale = 1.0;
            };
        };
        empty = tv (_: {}) {tv.launcher.clock.dateFormat = "Week %V";};
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        inherit (nodes.machine.tv.launcher) apps;
        id = n: (builtins.elemAt apps n).id;
    in ''
        import json

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def tree(vm):
            return vm.succeed("su tv -c 'swaymsg -s ${sock} -t get_tree'")

        def launcher_focused(vm):
            return lambda _: "tv.launcher" in focused(json.loads(tree(vm)))

        def launcher_pid(vm):
            return vm.succeed("systemctl --user --machine=tv@.host show -p MainPID --value tv-launcher").strip()

        def journal(vm):
            return vm.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat")

        def wallpaper_shown(vm):
            return lambda _: "wallpaper: showing" in journal(vm)

        start_all()
        machine.wait_for_file("${sock}")
        retry(launcher_focused(machine), timeout_seconds=60)
        retry(wallpaper_shown(machine), timeout_seconds=60)
        machine.sleep(3)
        machine.screenshot("launcher-first")
        machine.send_key("right")
        machine.sleep(1)
        machine.screenshot("launcher-second")
        machine.send_key("ret")
        retry(lambda _: "launch ${id 1}: Started" in journal(machine), timeout_seconds=30)
        machine.sleep(2)
        machine.screenshot("starting-look")
        assert launcher_focused(machine)(None)
        retry(lambda _: "dummy-${id 1}" in tree(machine), timeout_seconds=180)

        empty.wait_for_file("${sock}")
        retry(launcher_focused(empty), timeout_seconds=60)
        empty.wait_for_text("No apps")
        empty.wait_for_text("Week")
        pid = launcher_pid(empty)
        empty.send_key("right")
        empty.send_key("ret")
        empty.sleep(3)
        assert launcher_pid(empty) == pid
        empty.screenshot("launcher-empty")

        hd.wait_for_file("${sock}")
        retry(launcher_focused(hd), timeout_seconds=60)
        retry(wallpaper_shown(hd), timeout_seconds=60)
        hd.sleep(3)
        hd.screenshot("launcher-1080p")
        hd.send_key("right")
        hd.send_key("right")
        hd.sleep(2)
        hd.screenshot("launcher-1080p-third")
        hd.send_monitor_command("sendkey ret ${toString (2 * nodes.hd.tv.launcher.theme.motion.longPress)}")
        hd.sleep(2)
        hd.screenshot("menu-1080p")
        hd.send_key("esc")
        hd.send_key("ret")
        retry(lambda _: "launch ${id 2}: Started" in journal(hd), timeout_seconds=30)
        hd.sleep(2)
        hd.send_monitor_command("sendkey ret ${toString (2 * nodes.hd.tv.launcher.theme.motion.longPress)}")
        hd.sleep(2)
        hd.screenshot("menu-1080p-running")
        hd.send_key("down")
        hd.sleep(1)
        hd.screenshot("menu-1080p-close")
        hd.send_key("esc")
    '';
}
