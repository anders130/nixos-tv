{den, ...}: {
    den = {
        hosts.x86_64-linux.tv-vm = {};
        aspects.tv-vm = {
            includes = with den.aspects; [kiosk remote vm-display];
            nixos = {
                config,
                lib,
                ...
            }: let
                ids = lib.splitString ":" config.tv.remote.ids;
                usbHost = "usb-host,vendorid=0x${lib.elemAt ids 0},productid=0x${lib.elemAt ids 1}";
            in {
                nixpkgs.hostPlatform = "x86_64-linux";
                boot.loader.grub.device = "nodev";
                fileSystems."/" = {
                    device = "/dev/vda";
                    fsType = "ext4";
                };
                system.stateVersion = "26.11";
                time.timeZone = "Europe/Berlin";
                tv.launcher.apps = with config.tv.apps; [youtube moonfin moonlight zdf phone cast];

                hardware.graphics.enable = true;

                virtualisation.vmVariant = {
                    imports = [(den.lib.aspects.resolve "nixos" den.aspects.vm-logs) (den.lib.aspects.resolve "nixos" den.aspects.vm-phone)];
                    virtualisation = {
                        memorySize = 8192;
                        cores = 4;
                        diskSize = 16384;
                        qemu.options = [
                            "-device virtio-vga-gl"
                            "-display gtk,gl=on,zoom-to-fit=on"
                            "-device qemu-xhci"
                            "-device ${usbHost}"
                            "-audiodev pipewire,id=a"
                            "-device intel-hda"
                            "-device hda-duplex,audiodev=a"
                        ];
                    };
                };
            };
        };
    };
}
