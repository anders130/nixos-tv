{
    den.aspects = {
        # An x86_64 PC or laptop as the TV box: Intel or AMD graphics with
        # video decoding (VA-API), firmware, the disk controllers a generic
        # image needs, and a laptop that keeps running with its lid closed.
        pc.nixos = {
            config,
            lib,
            pkgs,
            ...
        }: let
            pulse8 = config.boot.kernelPackages.callPackage ../../pkgs/pulse8-cec.nix {};
        in {
            hardware = {
                enableRedistributableFirmware = lib.mkDefault true;
                cpu = {
                    intel.updateMicrocode = lib.mkDefault true;
                    amd.updateMicrocode = lib.mkDefault true;
                };
                # AMD: Mesa's radeonsi VA-API driver comes with Mesa. Intel:
                # iHD from Broadwell (2014) on, i965 before.
                graphics = {
                    enable = true;
                    extraPackages = with pkgs; [intel-media-driver intel-vaapi-driver];
                };
            };

            # Disks of PCs, plus virtio for trying the image in a VM.
            boot.initrd.availableKernelModules = ["nvme" "ahci" "xhci_pci" "ehci_pci" "usb_storage" "uas" "sd_mod" "sdhci_pci" "rtsx_pci_sdmmc" "virtio_pci" "virtio_blk"];

            # A TV box sleeps through tv.power (standby), never through logind:
            # a closed lid (laptop on a shelf, screen on HDMI) and a laptop
            # keyboard's sleep keys change nothing.
            services.logind.settings.Login = {
                HandleLidSwitch = "ignore";
                HandleLidSwitchExternalPower = "ignore";
                HandleLidSwitchDocked = "ignore";
                HandleSuspendKey = "ignore";
                HandleHibernateKey = "ignore";
            };

            # Hardware video decoding: Chromium (YouTube, ZDF) through VA-API
            # (off by default on Linux), mpv (Phone, Cast) with whatever the
            # GPU offers and a fallback to software for the rest.
            tv.chromium.flags = ["--enable-features=AcceleratedVideoDecodeLinuxGL"];
            tv.mpv.flags = ["--hwdec=auto-safe"];

            environment.systemPackages = [pkgs.libva-utils];

            # CEC (with tv.power.cec, i.e. tv.volume.mode = "cec"): a
            # DisplayPort-to-HDMI adapter with CEC needs nothing here (the
            # kernel's drm_dp_cec makes it a /dev/cec* that knows the
            # screen's address). A Pulse-Eight USB-CEC adapter (USB
            # 2548:1001 or 1002) needs its driver, built out of tree, and
            # inputattach to bind its serial port, from udev when it is
            # plugged in; tv-cec gives it the address from the EDID of the
            # screen showing the picture.
            boot.extraModulePackages = lib.mkIf config.tv.power.cec.enable [pulse8];
            boot.kernelModules = lib.mkIf config.tv.power.cec.enable ["serport"];
            services.udev.extraRules = lib.mkIf config.tv.power.cec.enable ''
                SUBSYSTEM=="tty", KERNEL=="ttyACM[0-9]*", ATTRS{idVendor}=="2548", ATTRS{idProduct}=="1001|1002", ENV{ID_MM_DEVICE_IGNORE}="1", TAG+="systemd", ENV{SYSTEMD_WANTS}+="tv-pulse8-cec@%k.service"
            '';
            systemd.services."tv-pulse8-cec@" = lib.mkIf config.tv.power.cec.enable {
                description = "Pulse-Eight USB-CEC adapter on /dev/%I";
                bindsTo = ["dev-%i.device"];
                after = ["dev-%i.device"];
                serviceConfig = {
                    ExecStart = "${pkgs.linuxConsoleTools}/bin/inputattach --pulse8-cec /dev/%I";
                    Restart = "on-failure";
                };
            };
        };

        # The PC's disk as a UEFI image (nixpkgs' disk-image module): root
        # and ESP by label, systemd-boot, the root partition grows to the
        # disk on first boot. Build it with system.build.image, write it to
        # the PC's disk (or a USB stick), boot; later nixos-rebuild runs on
        # the same configuration, no hardware-configuration.nix needed.
        pc-image.nixos = {
            lib,
            modulesPath,
            ...
        }: {
            imports = ["${modulesPath}/virtualisation/disk-image.nix"];
            image = {
                format = "raw";
                efiSupport = true;
                baseName = lib.mkDefault "nixos-tv";
            };
            # A USB stick or a new disk: no NVRAM entry to write; the image's
            # fallback loader (EFI/BOOT/BOOTX64.EFI) boots.
            boot.loader.efi.canTouchEfiVariables = false;
        };
    };
}
