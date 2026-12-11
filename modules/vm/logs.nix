{
    den.aspects.vm-logs.nixos = {
        config,
        lib,
        ...
    }: let
        mount = "/mnt/vm-logs";
        host = config.tv.vmLogs.hostDir;
    in {
        options.tv.vmLogs.hostDir = lib.mkOption {
            type = lib.types.str;
            default = ''$(dirname "$NIX_DISK_IMAGE")/vm-logs'';
        };

        config = {
            virtualisation.sharedDirectories.vm-logs = {
                source = ''"$(mkdir -p "${host}" && echo "${host}")"'';
                target = mount;
                writable = true;
            };

            systemd.services.vm-logs = {
                wantedBy = ["multi-user.target"];
                unitConfig.RequiresMountsFor = mount;
                serviceConfig = {
                    ExecStart = "/bin/sh -c 'exec journalctl -b -f -n all -o short-iso --no-hostname > ${mount}/journal.log'";
                    Restart = "always";
                    RestartSec = 1;
                };
            };
        };
    };
}
