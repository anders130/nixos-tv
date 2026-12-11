{
    lib,
    writeShellApplication,
    coreutils,
    gawk,
    gnugrep,
    util-linux,
    v4l-utils,
    wireplumber,
    settings,
}:
writeShellApplication {
    name = "tv-volume";
    runtimeInputs = [coreutils gawk gnugrep util-linux v4l-utils wireplumber];
    bashOptions = ["nounset" "pipefail"];
    text = lib.toShellVars settings + "\n" + builtins.readFile ./tv-cec.sh + "\n" + builtins.readFile ./tv-volume.sh;
}
