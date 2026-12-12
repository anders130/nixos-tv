let
    renamed = "Fresh Tube";
    dateFormat = "Week %V";
    words = ["Osten" "Bled"];
    seeded = {
        key = "wikimedia:File:Seeded.jpg";
        location = "https://upload.wikimedia.org/Seeded.jpg";
        title = "Seeded Lakeside";
        author = "Cache";
        licence = "CC0";
        page = "";
    };
in {
    name = "wallpaper";

    nodes.machine = {
        config,
        lib,
        pkgs,
        aspects,
        self,
        ...
    }: let
        apps = rename:
            lib.mapAttrs (id: app:
                app
                // {
                    command = "${pkgs.foot}/bin/foot --app-id=dummy-${id}";
                    name = rename id app.name;
                })
            self.nixosConfigurations.tv-vm.config.tv.apps;
    in {
        imports = with aspects; [kiosk vm-display];
        virtualisation = {
            memorySize = 2048;
            qemu.options = ["-vga none -device virtio-gpu-pci,xres=${toString config.tv.display.width},yres=${toString config.tv.display.height}"];
        };
        environment = {
            sessionVariables.WLR_RENDERER = "pixman";
            etc = {
                "wallpaper-seed.jpg".source = "${pkgs.callPackage ../pkgs/commons-samples.nix {}}/2-bled.jpg";
                "wallpaper-seed.json".text = builtins.toJSON seeded;
            };
        };
        systemd.user.services.tv-launcher.environment.QT_QUICK_BACKEND = "software";
        tv = {
            apps = lib.mkForce (apps (_: name: name));
            launcher.apps = map (app: app.id) self.nixosConfigurations.tv-vm.config.tv.launcher.apps;
            launcher.wallpaper = {
                sources = [
                    {
                        type = "local";
                        path = pkgs.callPackage ../pkgs/commons-samples.nix {};
                    }
                ];
                mode = "sequential";
                interval = "60s";
            };
        };
        specialisation = {
            reloaded.configuration.tv = {
                apps = lib.mkOverride 40 (apps (id: name:
                    if id == "youtube"
                    then renamed
                    else name));
                launcher = {
                    clock = {inherit dateFormat;};
                    wallpaper.mode = lib.mkForce "random";
                };
            };
            offline.configuration.tv.launcher.wallpaper.sources = lib.mkForce [{type = "wikimedia";}];
        };
        system.stateVersion = "26.11";
    };

    testScript = {nodes, ...}: let
        inherit (nodes.machine.nixpkgs) pkgs;
        sock = nodes.machine.environment.sessionVariables.SWAYSOCK;
        samples = (builtins.head nodes.machine.tv.launcher.wallpaper.sources).path;
        word = builtins.elemAt words;
        specialisation = name: "/run/current-system/specialisation/${name}/bin/switch-to-configuration test";
        base = "${nodes.machine.system.build.toplevel}/bin/switch-to-configuration test";
        cache = "${nodes.machine.users.users.tv.home}/.cache/tv-launcher/wallpapers";
    in ''
        import json
        import subprocess

        def focused(node):
            if node.get("focused"):
                yield node.get("app_id")
            for child in node["nodes"] + node.get("floating_nodes", []):
                yield from focused(child)

        def swaymsg(*args):
            return machine.succeed("su tv -c 'swaymsg -s ${sock} " + " ".join(args) + "'")

        def pids():
            return [machine.succeed(f"systemctl --user --machine=tv@.host show -p MainPID --value {unit}").strip() for unit in ("tv-launcher", "tv-launcherd")]

        def journal():
            return machine.succeed("journalctl _SYSTEMD_USER_UNIT=tv-launcherd.service -o cat")

        def shown():
            return [line for line in journal().splitlines() if "wallpaper: showing" in line]

        def screenshot(name):
            machine.screenshot(name)
            return machine.out_dir / f"{name}.png"

        # OCR of the whole 2560x1440 photo takes minutes (tesseract reads
        # every rock as text), longer than the 60 s rotation. Read only the
        # strip where the text sits: well under a second.
        regions = {
            "bottom": ("south", "100%x10%"),  # attribution, focused tile label
            "clock": ("northeast", "25%x18%"),  # clock and date
        }

        # White text over a bright part of a photo needs a second look:
        # as shot, and greyscale with only the brightest pixels kept, inverted.
        variants = [[], ["-colorspace", "gray", "-threshold", "75%", "-negate"]]

        def read(region):
            gravity, size = regions[region]
            shot = machine.out_dir / f"ocr-{region}.png"
            machine.screenshot(str(shot))
            texts = []
            for index, variant in enumerate(variants):
                path = shot.with_name(f"ocr-{region}-{index}.png")
                subprocess.run(["${pkgs.imagemagick}/bin/magick", str(shot), "-gravity", gravity, "-crop", f"{size}+0+0", "+repage", *variant, str(path)], check=True)
                texts.append(subprocess.run(
                    ["${pkgs.tesseract}/bin/tesseract", str(path), "-", "--psm", "11"],
                    check=True, capture_output=True, text=True,
                ).stdout)
            text = "\n".join(texts)
            machine.log(f"OCR {region}: {' '.join(text.split())}")
            return text

        def wait_for_text(text, region="bottom", timeout=60):
            retry(lambda _: text in read(region), timeout_seconds=timeout)

        def sky(path):
            pixel = subprocess.run(
                ["${pkgs.imagemagick}/bin/magick", str(path), "-crop", "640x320+960+80", "-resize", "1x1!", "-format", "%[fx:r*255] %[fx:g*255] %[fx:b*255]", "info:"],
                check=True, capture_output=True, text=True,
            ).stdout.split()
            return [float(v) for v in pixel]

        machine.wait_for_file("${sock}")
        retry(lambda _: "tv.launcher" in focused(json.loads(swaymsg("-t get_tree"))), timeout_seconds=60)
        retry(lambda _: len(shown()) >= 1, timeout_seconds=60)
        machine.sleep(3)
        first = sky(screenshot("wallpaper-first"))
        wait_for_text("${word 0}")
        assert max(first) > 40, f"top of the screen is still the dark backdrop: {first}"

        retry(lambda _: len(shown()) >= 2, timeout_seconds=90)
        machine.sleep(3)
        second = sky(screenshot("wallpaper-second"))
        wait_for_text("${word 1}")
        assert sum(abs(a - b) for a, b in zip(first, second)) > 20, (first, second)
        assert "local:${samples}/1-" in shown()[0] and "local:${samples}/2-" in shown()[1], shown()

        machine.send_key("right")
        machine.sleep(2)
        screenshot("wallpaper-second-app")
        machine.send_key("left")

        before = pids()
        machine.succeed("${specialisation "reloaded"}")
        wait_for_text("${renamed}")
        wait_for_text("Week", "clock")
        assert pids() == before, "the launcher restarted instead of reloading"
        retry(lambda _: "mode Random" in journal(), timeout_seconds=10)
        machine.sleep(2)
        screenshot("wallpaper-reloaded")

        machine.succeed("${base}")
        machine.succeed("su tv -c 'mkdir -p ${cache} && cp /etc/wallpaper-seed.jpg ${cache}/seeded.jpg && cp /etc/wallpaper-seed.json ${cache}/seeded.json'")
        count = len(shown())
        machine.succeed("/run/current-system/specialisation/offline/bin/switch-to-configuration test")
        retry(lambda _: "${seeded.key}" in "\n".join(shown()[count:]), timeout_seconds=60)
        assert "source unreachable" in journal()
        wait_for_text("Seeded")
        assert pids() == before, "the launcher restarted when going offline"
        machine.sleep(2)
        offline = sky(screenshot("wallpaper-offline"))
        assert max(offline) > 40, f"offline the backdrop went dark: {offline}"
    '';
}
