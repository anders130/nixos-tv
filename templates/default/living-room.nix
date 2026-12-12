# Raspberry Pi 5: the README's recommended settings.
{
  networking.hostName = "living-room";

  # Volume and standby over HDMI-CEC (a PC usually has no CEC and keeps the
  # default "local": the volume keys change PipeWire's volume).
  tv.volume.mode = "cec";

  tv.display.mode = "1920x1080@60Hz";
  tv.youtube.h264Only = true;
  tv.mpv.flags = ["--profile=fast"];
  tv.moonlight.codec = "h264";

  zramSwap = {
    enable = true;
    memoryPercent = 50;
  };
  boot.kernel.sysctl = {
    "vm.swappiness" = 100;
    "vm.page-cluster" = 0;
  };
  powerManagement.cpuFreqGovernor = "schedutil";
}
