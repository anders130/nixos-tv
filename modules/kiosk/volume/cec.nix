{
    den.aspects.volume.cec.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        cfg = config.tv.volume;
        fifo = "/run/user/${toString config.users.users.tv.uid}/tv-volume.fifo";
        service = import ../_service.nix lib;
        daemon = pkgs.callPackage ../../../pkgs/tv-volume.nix {
            settings = {
                inherit fifo;
                device = toString cfg.cec.device;
                targetName = cfg.cec.target;
                targets = {
                    auto = "5 0";
                    audio = "5";
                    tv = "0";
                };
                fallback = if cfg.cec.fallback then 1 else 0;
                # tv-power answers instead, with the real power state.
                answerPower =
                    if config.tv.power.enable && config.tv.power.cec.enable
                    then 0
                    else 1;
                osdName = config.tv.cec.osdName;
                repeat = 300000;
                keepalive = 1000000;
                guard = 200000;
                retry = 60;
                ui = lib.mapAttrs (_: key: key.cec) cfg.keys;
                localArgs = lib.mapAttrs (_: key: key.wpctl) cfg.keys;
            };
        };
        send = pkgs.writeShellScript "tv-volume-key" ''
            echo "$1 $2" | ${pkgs.coreutils}/bin/dd of=${fifo} oflag=nonblock status=none
        '';
        bind = name: key: ''
            bindsym --locked ${key.sym} exec ${send} press ${name}
            bindsym --locked --release ${key.sym} exec ${send} release ${name}
        '';
    in
        lib.mkIf (cfg.mode == "cec") {
            environment = {
                systemPackages = [pkgs.v4l-utils];
                etc."tv/sway.conf".text = lib.concatStrings (lib.mapAttrsToList bind cfg.keys);
            };
            services.udev.extraRules = ''
                SUBSYSTEM=="cec", KERNEL=="cec[0-9]*", GROUP="video", MODE="0660"
            '';
            systemd.user.services.tv-volume = service "1s" {
                description = "Remote volume keys over HDMI-CEC";
                serviceConfig.ExecStart = lib.getExe daemon;
            };
        };
}
