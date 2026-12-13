{
    den,
    lib,
    ...
}: let
    resolve = aspect: den.lib.aspects.resolve "nixos" aspect;
in {
    # nixosModules.default is the kiosk; the others are opt-in pieces for hosts:
    # raspberry (sd-image, nixos-raspberrypi; import it on a host built with
    # nixos-raspberrypi's lib.nixosSystem), remote (key map preset), wifi
    # (tv.wifi.environmentFile), ssh (tv.ssh.authorizedKeys), pc (an x86_64
    # PC: VA-API, lid), pc-image (its disk as a UEFI image).
    flake.nixosModules =
        {default = resolve den.aspects.kiosk;}
        // lib.genAttrs ["raspberry" "pc" "pc-image" "remote" "wifi" "ssh"] (name: resolve den.aspects.${name});
}
