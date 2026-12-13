# An x86_64 PC or laptop (nixosModules.pc and pc-image do the hardware).
{
  nixpkgs.hostPlatform = "x86_64-linux";
  networking.hostName = "pc";
}
