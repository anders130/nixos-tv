{
    den.aspects.zdf.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        icons = pkgs.callPackage ../../pkgs/simple-icons.nix {};
        remote = pkgs.callPackage ../../pkgs/zdf-remote.nix {};
        flags =
            [
                "--ozone-platform=wayland"
                "--password-store=basic"
                "--no-first-run"
                "--kiosk"
                "--autoplay-policy=no-user-gesture-required"
                "--disable-features=DisableLoadExtensionCommandLineSwitch"
                "--load-extension=${remote}"
            ]
            ++ config.tv.keyboard.chromiumFlags
            ++ config.tv.chromium.flags;
    in {
        options.tv.zdf.url = lib.mkOption {
            type = lib.types.str;
            default = "https://new-hbbtv.zdf.de/";
        };

        config.tv.apps.zdf = {
            order = 50;
            name = "ZDF";
            command = "exec env DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null ${pkgs.chromium}/bin/chromium ${lib.escapeShellArgs flags} --user-data-dir=$HOME/.local/share/tv/zdf ${lib.escapeShellArg config.tv.zdf.url}";
            description = "ZDF Mediathek: live TV, series, films and documentaries";
            color = "#FA7D19";
            icon = icons.zdf "#FFFFFF";
        };
    };
}
