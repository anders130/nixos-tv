let
    window = 60;
in {
    name = "idle";

    nodes.machine = {
        config,
        lib,
        pkgs,
        aspects,
        self,
        ...
    }: {
        imports = with aspects; [kiosk vm-display];
        virtualisation.qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
        environment.sessionVariables.WLR_RENDERER = "pixman";
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        tv = {
            apps = lib.mkForce (lib.mapAttrs (id: app: app // {command = "while :; do :; done & exec ${pkgs.foot}/bin/foot --app-id=dummy-${id}";}) self.nixosConfigurations.tv-vm.config.tv.apps);
            launcher.apps = map (app: app.id) self.nixosConfigurations.tv-vm.config.tv.launcher.apps;
            launcher.wallpaper.sources = lib.mkForce [
                {
                    type = "local";
                    path = pkgs.callPackage ../pkgs/commons-samples.nix {};
                }
            ];
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
    in ''
        import json

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def pid(unit):
            return int(machine.succeed(f"systemctl --user --machine=tv@.host show -p MainPID --value {unit}").strip())

        def sample(p):
            stat = machine.succeed(f"cat /proc/{p}/stat").rsplit(")", 1)[1].split()
            ticks = int(stat[11]) + int(stat[12])
            switches = int(machine.succeed(f"cat /proc/{p}/task/*/status | awk '/ctxt_switches/ {{s += $2}} END {{print s}}'").strip())
            rss = int(machine.succeed(f"awk '/^VmRSS/ {{print $2}}' /proc/{p}/status").strip())
            threads = set(machine.succeed(f"ls /proc/{p}/task").split())
            return ticks, switches, rss, threads

        machine.wait_for_file("${sock}")
        retry(lambda _: "tv.launcher" in focused(json.loads(machine.succeed("su tv -c 'swaymsg -s ${sock} -t get_tree'"))), timeout_seconds=60)
        machine.wait_until_succeeds("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat | grep -q 'wallpaper: showing'", timeout=60)
        tv = "su tv -c 'XDG_RUNTIME_DIR=${builtins.dirOf sock} WAYLAND_DISPLAY=wayland-1 {}'"
        machine.succeed(tv.format("tv-launch youtube"))
        retry(lambda _: "dummy-youtube" in focused(json.loads(machine.succeed("su tv -c 'swaymsg -s ${sock} -t get_tree'"))), timeout_seconds=60)
        machine.succeed(tv.format("tv-home"))
        background = machine.succeed("systemctl --user --machine=tv@.host show -p ControlGroup --value tv-app-youtube").strip()
        assert "frozen 1" in machine.succeed(f"cat /sys/fs/cgroup{background}/app/cgroup.events")

        def app_cpu_usec():
            return int(machine.succeed(f"awk '/^usage_usec/ {{print $2}}' /sys/fs/cgroup{background}/cpu.stat").strip())

        machine.sleep(60)
        app_before = app_cpu_usec()
        hz = int(machine.succeed("getconf CLK_TCK").strip())
        units = {"tv-launcherd": pid("tv-launcherd"), "tv-launcher (qs)": pid("tv-launcher")}
        before = {name: sample(p) for name, p in units.items()}
        machine.sleep(${toString window})
        after = {name: sample(p) for name, p in units.items()}
        results = {"background app (frozen busy loop)": {"cpu_usec": app_cpu_usec() - app_before}}
        for name in units:
            (t0, s0, _, threads0), (t1, s1, rss, threads) = before[name], after[name]
            if threads != threads0:
                print(f"warning: {name} changed threads during the window ({sorted(threads0)} -> {sorted(threads)}); wakeups count only the threads alive at each sample")
            results[name] = {
                "cpu_percent": round(100 * (t1 - t0) / hz / ${toString window}, 2),
                "wakeups_per_s": round((s1 - s0) / ${toString window}, 2),
                "rss_mib": round(rss / 1024, 1),
                "threads": len(threads),
                "threads_changed": threads != threads0,
            }
        print(json.dumps(results, indent=2))
        (machine.out_dir / "idle.json").write_text(json.dumps(results, indent=2))
        assert results["background app (frozen busy loop)"]["cpu_usec"] == 0, results
        assert results["tv-launcherd"]["cpu_percent"] < 1, results
        assert results["tv-launcher (qs)"]["cpu_percent"] < 5, results
    '';
}
