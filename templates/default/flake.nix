{
  description = "My TVs, built with nixos-tv";

  nixConfig = {
    extra-substituters = ["https://nixos-raspberrypi.cachix.org"];
    extra-trusted-public-keys = ["nixos-raspberrypi.cachix.org-1:4iMO9LXa8BqhU+Rpg6LQKiGa2lsNh/j2oiYLNOQ5sPI="];
  };

  inputs = {
    nixos-tv.url = "github:anders130/nixos-tv";
    nixpkgs.follows = "nixos-tv/nixpkgs";
    nixos-raspberrypi.follows = "nixos-tv/nixos-raspberrypi";
  };

  outputs = {
    nixos-tv,
    nixpkgs,
    nixos-raspberrypi,
    ...
  }: {
    # Raspberry Pi 5. SD card image:
    #   nix build .#nixosConfigurations.living-room.config.system.build.sdImage
    nixosConfigurations.living-room = nixos-raspberrypi.lib.nixosSystem {
      specialArgs = {inherit nixos-raspberrypi;};
      modules = [
        nixos-tv.nixosModules.default
        nixos-tv.nixosModules.remote # key map of the ZhenYe remote; for another one drop it and set tv.remote
        nixos-tv.nixosModules.raspberry
        nixos-raspberrypi.nixosModules.raspberry-pi-5.base
        nixos-raspberrypi.nixosModules.raspberry-pi-5.display-vc4
        ./common.nix
        ./living-room.nix
      ];
    };

    # An x86_64 PC or laptop (UEFI). Disk image:
    #   nix build .#nixosConfigurations.pc.config.system.build.image
    # Write result/nixos-tv.img to the PC's disk (or a USB stick) and boot it;
    # the root partition grows to the disk. Updates, over SSH (see common.nix):
    #   nixos-rebuild switch --flake .#pc --target-host root@pc
    nixosConfigurations.pc = nixpkgs.lib.nixosSystem {
      modules = [
        nixos-tv.nixosModules.default
        nixos-tv.nixosModules.remote # key map of the ZhenYe remote; for another one drop it and set tv.remote
        nixos-tv.nixosModules.pc # Intel/AMD graphics with video decoding, lid
        nixos-tv.nixosModules.pc-image # the disk: UEFI image, root grows on first boot
        ./common.nix
        ./pc.nix
      ];
    };
  };
}
