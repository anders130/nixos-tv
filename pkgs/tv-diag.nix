{
    lib,
    writeShellApplication,
    coreutils,
    edid-decode,
    gawk,
    gnugrep,
    gnused,
    iproute2,
    iputils,
    iw,
    jq,
    libva-utils,
    mesa-demos,
    procps,
    sway,
    systemd,
    util-linux,
    v4l-utils,
    wireplumber,
    # Only on Raspberry Pi hosts (nixos-raspberrypi): vcgencmd.
    raspberrypi-utils ? null,
    settings,
}:
writeShellApplication {
    name = "tv-diag";
    runtimeInputs =
        [coreutils edid-decode gawk gnugrep gnused iproute2 iputils iw jq libva-utils mesa-demos procps sway systemd util-linux v4l-utils wireplumber]
        ++ lib.optional (raspberrypi-utils != null) raspberrypi-utils;
    text = lib.toShellVars settings + "\n" + builtins.readFile ./tv-diag.sh;
}
