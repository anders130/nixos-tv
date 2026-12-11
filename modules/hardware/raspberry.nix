{inputs, ...}: {
    flake-file = {
        nixConfig = {
            extra-substituters = ["https://nixos-raspberrypi.cachix.org"];
            extra-trusted-public-keys = ["nixos-raspberrypi.cachix.org-1:4iMO9LXa8BqhU+Rpg6LQKiGa2lsNh/j2oiYLNOQ5sPI="];
        };
        inputs.nixos-raspberrypi.url = "github:nvmd/nixos-raspberrypi/main";
    };
    flake-follows.exclude = ["nixos-raspberrypi/nixpkgs"];
    den.aspects.raspberry.nixos = {lib, ...}: {
        imports = [inputs.nixos-raspberrypi.nixosModules.sd-image];
        boot.supportedFilesystems.zfs = lib.mkForce false;
    };
}
