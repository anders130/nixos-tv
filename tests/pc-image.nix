# The PC image (nixosModules.pc + pc-image) as a user writes it to a disk:
# UEFI firmware (OVMF) boots it from a disk 2 GiB larger than the image, the
# root partition grows to the disk, and the kiosk session comes up with the
# launcher. The image gets a unit that reports this on the serial port and
# powers off.
{
    pkgs,
    self,
}: let
    uid = system.config.users.users.tv.uid;
    system = self.inputs.nixpkgs.lib.nixosSystem {
        modules = [
            self.nixosModules.default
            self.nixosModules.pc
            self.nixosModules.pc-image
            ({config, ...}: {
                nixpkgs.hostPlatform = pkgs.stdenv.hostPlatform.system;
                system.stateVersion = "26.11";
                tv.launcher = {
                    apps = with config.tv.apps; [youtube cast];
                    wallpaper.enable = false;
                };
                environment.sessionVariables.WLR_RENDERER = "pixman";
                boot.kernelParams = ["console=ttyS0"];
                systemd.services.image-ready = {
                    wantedBy = ["multi-user.target"];
                    path = [pkgs.coreutils pkgs.util-linux config.systemd.package];
                    serviceConfig.Type = "oneshot";
                    script = ''
                        for _ in $(seq 240); do
                            systemctl --machine=tv@.host --user is-active --quiet tv-launcher.service && break
                            sleep 1
                        done
                        launcher=$(systemctl --machine=tv@.host --user is-active tv-launcher.service || true)
                        socket=no
                        [ -S /run/user/${toString uid}/tv-launcherd.sock ] && socket=yes
                        echo "IMAGE-READY launcher=$launcher socket=$socket root=$(df --output=size -BM / | tail -1 | tr -d ' ') boot=$(findmnt -no SOURCE /boot)" > /dev/ttyS0
                        systemctl poweroff
                    '';
                };
            })
        ];
    };
    image = system.config.system.build.image;
in
    pkgs.runCommand "pc-image" {
        nativeBuildInputs = [pkgs.qemu_kvm];
        requiredSystemFeatures = ["kvm"];
    } ''
        file=${image}/${system.config.image.fileName}
        imageMiB=$(( $(stat -c %s "$file") / 1048576 ))
        qemu-img create -q -f qcow2 -F raw -b "$file" disk.qcow2 $(( imageMiB + 2048 ))M
        cp ${pkgs.OVMF.fd}/FV/OVMF_VARS.fd vars.fd
        chmod u+w vars.fd
        timeout 900 qemu-system-x86_64 \
            -machine q35,accel=kvm -cpu host -m 2048 -smp 2 \
            -drive if=pflash,format=raw,readonly=on,file=${pkgs.OVMF.fd}/FV/OVMF_CODE.fd \
            -drive if=pflash,format=raw,file=vars.fd \
            -drive file=disk.qcow2,if=virtio \
            -vga none -device virtio-gpu-pci -display none \
            -nic none -serial file:serial.log -no-reboot || true
        line=$(grep -a IMAGE-READY serial.log || true)
        echo "''${line:-no IMAGE-READY line}"
        if [ -z "$line" ]; then tail -n 60 serial.log; exit 1; fi
        case "$line" in *launcher=active*) ;; *) echo "the launcher did not come up"; exit 1 ;; esac
        case "$line" in *socket=yes*) ;; *) echo "no tv-launcherd socket"; exit 1 ;; esac
        case "$line" in *boot=/dev/vda[0-9]*) ;; *) echo "/boot is not the image's ESP"; exit 1 ;; esac
        root=$(echo "$line" | sed -n 's/.*root=\([0-9]*\)M.*/\1/p')
        # The image's root partition is smaller than the image; grown, it
        # takes most of the 2 GiB more.
        if [ "$root" -lt "$imageMiB" ]; then echo "root did not grow to the disk: ''${root} MiB, image ''${imageMiB} MiB"; exit 1; fi
        echo "$line" > $out
    ''
