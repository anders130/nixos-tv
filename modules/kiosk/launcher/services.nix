{
    den.aspects.launcher.services.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.launcher;
        qml = "/etc/${config.environment.etc."tv/launcher-shell".target}";
        service = import ../_service.nix lib;
    in {
        systemd.user.services = {
            tv-launcherd = service "1s" {
                path = [config.systemd.package pkgs.curl pkgs.grim];
                environment = {
                    TV_LAUNCHERD_SHELL = pkgs.runtimeShell;
                    TV_LAUNCHER_QML = qml;
                };
                serviceConfig.ExecStart = lib.getExe cfg.package;
            };
            tv-launcher = service "200ms" {
                wants = ["tv-launcherd.service"];
                after = ["tv-launcherd.service"];
                environment = {QT_QPA_PLATFORM = "wayland";} // config.tv.ui.environment;
                serviceConfig.ExecStart = "${pkgs.quickshell}/bin/qs --path ${qml}";
            };
        };
    };
}
