{
    den.aspects.youtube.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.youtube;
        icons = pkgs.callPackage ../../pkgs/simple-icons.nix {};
        h264 = pkgs.callPackage ../../pkgs/youtube-h264.nix {};
        flags =
            [
                "--ozone-platform=wayland"
                "--password-store=basic"
                "--kiosk"
                "--user-agent=Mozilla/5.0 (SMART-TV; Linux; Tizen 6.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/6.0 TV Safari/538.1"
            ]
            ++ lib.optionals cfg.h264Only [
                "--disable-features=DisableLoadExtensionCommandLineSwitch"
                "--load-extension=${h264}"
            ]
            ++ config.tv.chromium.flags;
    in {
        options.tv.youtube = {
            url = lib.mkOption {
                type = lib.types.str;
                default = "https://www.youtube.com/tv";
                description = "The page the YouTube tile opens.";
            };
            h264Only = lib.mkOption {
                type = lib.types.bool;
                default = false;
                description = ''
                    Tell YouTube that VP8, VP9 and AV1 cannot be played, so it streams H.264 (like the h264ify extension).
                    For machines where Chromium decodes video on the CPU (Raspberry Pi: Chromium has no decoder for the Pi 5's HEVC block or the Pi 3's H.264 block): H.264 is several times cheaper to decode than VP9 or AV1. YouTube offers H.264 up to 1080p, so this caps videos at 1080p.
                '';
            };
        };

        config.tv.apps.youtube = {
            order = 10;
            name = "YouTube";
            command = "exec env DBUS_SESSION_BUS_ADDRESS=unix:path=/dev/null ${pkgs.chromium}/bin/chromium ${lib.escapeShellArgs flags} --user-data-dir=$HOME/.local/share/tv/youtube ${lib.escapeShellArg cfg.url}";
            description = "Videos, music and channels on the big screen";
            color = "#FF0033";
            icon = icons.youtube "#FFFFFF";
        };
    };
}
