{den, ...}: {
    den.aspects.phone = {
        includes = [den.aspects.phone._];
        nixos = {
            config,
            lib,
            pkgs,
            ...
        }: let
            inherit (lib) mkOption types;
            cfg = config.tv.phone;
            stream = import ./_stream.nix;
            icons = pkgs.callPackage ../../../pkgs/simple-icons.nix {};
            mpv = import ../_mpv.nix {inherit config lib pkgs;};
            screen = {
                socket = "tv-phone-mpv.sock";
                # Seconds. poll: how often the stream and mpv are checked;
                # timeout: one IPC request; hang: mpv silent this long is
                # killed and started again; start / stall: no new frame this
                # long after loading / while playing reloads the stream (the
                # phone sends frames at a steady rate, a key frame every
                # second); grace: SIGTERM to SIGKILL when mpv is stopped.
                poll = 0.5;
                timeout = 1;
                hang = 6;
                start = 10;
                stall = 4;
                grace = 2;
                ip = lib.getExe' pkgs.iproute2 "ip";
                swaymsg = lib.getExe' config.programs.sway.package "swaymsg";
                available = "http://${stream.api}/v3/paths/get/${stream.path}";
                stream = "rtsp://127.0.0.1:${toString stream.port}/${stream.path}";
                advertised = "rtsp://{ip}:${toString stream.port}/${stream.path}";
                title = "Show your phone on the TV";
                lines =
                    [
                        "1. Open ScreenStream on your Android phone"
                        "2. Settings: Stream mode RTSP, then Client mode"
                        "3. Server URL: {url}"
                    ]
                    ++ lib.optional (cfg.password != null) "4. Turn on authentication: user ${stream.user} and the TV's password"
                    ++ ["Start the stream on the phone, it appears here"];
                # A live mirror: no cache (tv.mpv.cache is for Cast). Frames
                # are shown on the phone's clock, and dropped when the TV
                # cannot show them all: with --untimed a player slower than
                # the phone falls ever further behind, until mediamtx drops
                # whole runs of packets ("reader is too slow") and the
                # picture breaks up until the next key frame.
                mpv =
                    mpv "tv.phone"
                    ++ [
                        "--idle=yes"
                        "--profile=low-latency"
                        "--framedrop=vo"
                        "--cache=no"
                        "--rtsp-transport=tcp"
                    ];
            };
        in {
            options.tv.phone = {
                password = mkOption {
                    type = types.nullOr types.str;
                    default = null;
                };
                show = mkOption {
                    type = types.bool;
                    default = true;
                };
            };

            config.tv.apps.${stream.app} = {
                order = 60;
                name = "Phone";
                command = "exec ${lib.getExe (pkgs.callPackage ../../../pkgs/tv-phone.nix {})} ${(pkgs.formats.json {}).generate "tv-phone.json" screen}";
                description = "Mirror an Android phone's screen with ScreenStream";
                color = "#073042";
                icon = icons.android "#3DDC84";
                background = false;
            };
        };
    };
}
