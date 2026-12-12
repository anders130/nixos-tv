{
    den.aspects.cast.renderer.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.cast;
        cast = import ./_cast.nix;
        service = import ../../kiosk/_service.nix lib;
        renderer = pkgs.callPackage ../../../pkgs/tv-cast.nix {};
        media = ["video/mp4" "video/x-matroska" "video/webm" "video/quicktime" "video/x-msvideo" "video/mpeg" "video/MP2T" "application/vnd.apple.mpegurl" "application/x-mpegURL" "audio/mpeg" "audio/mp4" "audio/flac" "audio/ogg" "audio/wav" "image/jpeg" "image/png" "image/gif"];
        settings = {
            inherit (cfg) name port interface;
            inherit (cast) socket;
            ip = lib.getExe' pkgs.iproute2 "ip";
            launch = [(lib.getExe' config.tv.launcher.package "tv-launch") cast.app];
            poll = 1;
            reply = 2;
            settle = 1;
            linger = 2;
            start = 30;
            recheck = 30;
            sink = map (type: "http-get:*:${type}:*") media;
            title = "Cast to the TV";
            lines = [
                "In a phone app that sends to DLNA / UPnP TVs (BubbleUPnP, Web Video Caster, …)"
                "choose “{name}” as the player"
                "Videos and pictures open here by themselves"
            ];
        };
    in
        lib.mkIf (lib.any (app: app.id == cast.app) config.tv.launcher.apps) {
            networking.firewall = {
                allowedTCPPorts = [cfg.port];
                allowedUDPPorts = [cast.ssdp];
            };
            systemd.user.services.tv-cast-renderer = service "2s" {
                description = "DLNA media renderer";
                serviceConfig.ExecStart = "${lib.getExe renderer} ${(pkgs.formats.json {}).generate "tv-cast.json" settings}";
            };
        };
}
