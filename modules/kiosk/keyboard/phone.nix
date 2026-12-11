{
    den.aspects.keyboard.phone.nixos = {
        config,
        lib,
        ...
    }: let
        inherit (lib) mkOption types;
        cfg = config.tv.keyboard.phone;
    in {
        options.tv.keyboard.phone = {
            enable = mkOption {
                type = types.bool;
                default = true;
            };
            port = mkOption {
                type = types.port;
                default = 8765;
            };
            linger = mkOption {
                type = types.ints.positive;
                default = 120;
            };
            allowFrom = mkOption {
                type = types.listOf types.str;
                default = ["10.0.0.0/8" "172.16.0.0/12" "192.168.0.0/16" "fc00::/7" "fe80::/10"];
            };
            host = mkOption {
                type = types.nullOr types.str;
                default = null;
            };
        };

        config = lib.mkIf (config.tv.keyboard.enable && cfg.enable) {
            networking.firewall.allowedTCPPorts = [cfg.port];
        };
    };
}
