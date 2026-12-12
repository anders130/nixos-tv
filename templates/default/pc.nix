# An x86_64 PC or laptop. Disks and kernel modules come from
# hardware-configuration.nix (nixos-generate-config).
{
  networking.hostName = "pc";

  boot.loader = {
    systemd-boot.enable = true;
    efi.canTouchEfiVariables = true;
  };

  hardware.graphics.enable = true;
}
