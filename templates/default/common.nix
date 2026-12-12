# Settings both TVs share. Every option: the README's option reference.
{config, ...}: {
  time.timeZone = "Europe/London";

  # The apps on the launcher, in this order. Built in: youtube, moonfin
  # (Jellyfin), moonlight (game streaming from Sunshine), zdf (German public
  # TV), phone (Android screen mirroring), cast (DLNA).
  tv.launcher.apps = with config.tv.apps; [youtube moonfin phone cast];

  # On-screen keyboard letters (an XKB layout, as in services.xserver.xkb).
  tv.keyboard.layout = "gb";

  # Uncomment to log in over SSH (add nixos-tv.nixosModules.ssh in flake.nix):
  # tv.ssh.authorizedKeys = ["ssh-ed25519 AAAA..."];

  system.stateVersion = "26.11";
}
