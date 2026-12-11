{
    den.aspects.sway.nixos = {
        config,
        pkgs,
        ...
    }: let
        sock = config.environment.sessionVariables.SWAYSOCK;
        home = "home";
        apps = "apps";
        backstage = "HEADLESS-1";
    in {
        environment = {
            sessionVariables.SWAYSOCK = "/run/user/${toString config.users.users.tv.uid}/sway-ipc.sock";
            etc."tv/sway.conf".text = ''
                default_border none
                default_floating_border none
                assign [app_id="^tv\.launcher$"] workspace ${home}
                assign [shell=".*"] workspace ${apps}
                for_window [shell=".*"] fullscreen enable
                for_window [app_id="^(?!tv\.launcher$)"] move container to workspace ${apps}
                output ${backstage} mode 1920x1080
                workspace ${apps} output ${backstage}
                exec swaymsg workspace ${home} && swaymsg create_output
                seat * hide_cursor 3000
                bindsym --locked XF86HomePage exec tv-home
                exec systemctl --user import-environment WAYLAND_DISPLAY SWAYSOCK && systemctl --user start tv-session.target
            '';
        };

        system.activationScripts.tv-sway-reload = {
            deps = ["etc"];
            text = ''
                if [ -S ${sock} ]; then
                    ${pkgs.coreutils}/bin/timeout 5 ${config.programs.sway.package}/bin/swaymsg -s ${sock} reload > /dev/null 2>&1 || echo "tv: sway reload failed" >&2
                fi
            '';
        };

        systemd.user = {
            targets.tv-session = {
                description = "TV session";
                bindsTo = ["graphical-session.target"];
            };
            services.tv-launcherd.environment.TV_LAUNCHERD_BACKSTAGE = backstage;
        };
    };
}
