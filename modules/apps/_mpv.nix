{
    config,
    lib,
    pkgs,
}: let
    input = pkgs.writeText "tv-mpv-input.conf" ''
        ESC quit
        BS quit
        ENTER cycle pause
    '';
in
    appId: [
        (lib.getExe config.tv.mpv.package)
        "--force-window=immediate"
        "--wayland-app-id=${appId}"
        "--osc=no"
        # No status line: on a journal it is a line per frame.
        "--quiet"
        "--gpu-context=waylandvk,wayland"
        "--input-conf=${input}"
    ]
    ++ config.tv.mpv.flags
