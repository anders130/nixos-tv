{
    # A declarative NetworkManager Wi-Fi profile whose SSID and password come
    # from an environment file (WIFI_SSID=..., WIFI_PSK=...) outside the Nix
    # store, e.g. a sops-nix or agenix template. Unset: no profile.
    den.aspects.wifi.nixos = {
        config,
        lib,
        ...
    }: let
        file = config.tv.wifi.environmentFile;
    in {
        options.tv.wifi.environmentFile = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
            example = "/run/secrets/wifi.env";
            description = "An environment file (outside the Nix store) defining WIFI_SSID and WIFI_PSK for the declarative Wi-Fi profile `wifi`.";
        };

        config = lib.mkIf (file != null) {
            networking.networkmanager = {
                enable = true;
                ensureProfiles = {
                    environmentFiles = [file];
                    profiles.wifi = {
                        connection = {
                            id = "wifi";
                            type = "wifi";
                            autoconnect = true;
                        };
                        wifi = {
                            mode = "infrastructure";
                            ssid = "$WIFI_SSID";
                        };
                        wifi-security = {
                            key-mgmt = "wpa-psk";
                            psk = "$WIFI_PSK";
                        };
                        ipv4.method = "auto";
                        ipv6.method = "auto";
                    };
                };
            };
        };
    };
}
