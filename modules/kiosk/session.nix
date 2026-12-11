{
    den.aspects.session.nixos = {
        config,
        pkgs,
        ...
    }: let
        session = {
            user = "tv";
            command = "sway --config /etc/${config.environment.etc."tv/sway.conf".target}";
        };
    in {
        users.users.tv = {
            isNormalUser = true;
            uid = 1000;
            extraGroups = ["video" "audio" "input"];
        };

        services = {
            greetd = {
                enable = true;
                settings = {
                    initial_session = session;
                    default_session = session;
                };
            };
            pipewire = {
                enable = true;
                alsa.enable = true;
                pulse.enable = true;
            };
        };

        programs.sway.enable = true;
        security.rtkit.enable = true;
        fonts.packages = [pkgs.noto-fonts];
    };
}
