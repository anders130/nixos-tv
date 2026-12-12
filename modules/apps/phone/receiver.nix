{inputs, ...}: {
    den.aspects.phone.receiver.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.phone;
        stream = import ./_stream.nix;
        service = import ../../kiosk/_service.nix lib;
        lan = ["10.0.0.0/8" "172.16.0.0/12" "192.168.0.0/16" "169.254.0.0/16" "fc00::/7" "fe80::/10"];
        local = ["127.0.0.1" "::1"];
        # From this flake's nixpkgs: the Pi hosts' nixpkgs (nixos-raspberrypi) ships mediamtx 1.18, which lacks moq and runOnAvailable.
        mediamtx = inputs.nixpkgs.legacyPackages.${pkgs.stdenv.hostPlatform.system}.mediamtx;
        settings = {
            logLevel = "info";
            api = true;
            apiAddress = stream.api;
            rtsp = true;
            rtspAddress = ":${toString stream.port}";
            rtspTransports = ["tcp"];
            rtmp = false;
            hls = false;
            webrtc = false;
            srt = false;
            moq = false;
            authMethod = "internal";
            authInternalUsers = [
                {
                    user = "any";
                    pass = "";
                    ips = local;
                    permissions = map (action: {inherit action;}) ["read" "api"];
                }
                {
                    user =
                        if cfg.password == null
                        then "any"
                        else stream.user;
                    pass = lib.defaultTo "" cfg.password;
                    ips = lan ++ local;
                    permissions = [
                        {
                            action = "publish";
                            inherit (stream) path;
                        }
                    ];
                }
            ];
            paths.${stream.path} = lib.optionalAttrs cfg.show {
                runOnAvailable = "${lib.getExe' config.tv.launcher.package "tv-launch"} ${stream.app}";
            };
        };
    in
        lib.mkIf (lib.any (app: app.id == stream.app) config.tv.launcher.apps) {
            networking.firewall.allowedTCPPorts = [stream.port];
            systemd.user.services.tv-phone-receiver = service "1s" {
                description = "Phone screen receiver (RTSP)";
                serviceConfig.ExecStart = "${lib.getExe mediamtx} ${(pkgs.formats.yaml {}).generate "mediamtx.yml" settings}";
            };
        };
}
