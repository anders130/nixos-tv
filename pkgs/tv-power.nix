{
    lib,
    writeShellApplication,
    coreutils,
    gawk,
    jq,
    gnugrep,
    util-linux,
    v4l-utils,
    sway,
    systemd,
    launcher,
    settings,
}:
writeShellApplication {
    name = "tv-power";
    runtimeInputs = [coreutils gawk jq gnugrep util-linux v4l-utils sway systemd launcher];
    bashOptions = ["nounset" "pipefail"];
    text = lib.toShellVars settings + "\n" + builtins.readFile ./tv-cec.sh + "\n" + builtins.readFile ./tv-power.sh;
}
