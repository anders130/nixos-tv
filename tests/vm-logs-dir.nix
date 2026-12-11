{
    pkgs,
    self,
}: let
    vm = self.nixosConfigurations.tv-vm.config.system.build.vm;
    source = self.nixosConfigurations.tv-vm.config.virtualisation.vmVariant.virtualisation.sharedDirectories.vm-logs.source;
in
    pkgs.runCommand "vm-logs-dir" {} ''
        grep -qF -- ${pkgs.lib.escapeShellArg source} ${vm}/bin/run-*-vm
        mkdir start other
        cd start
        NIX_DISK_IMAGE=$(readlink -f "''${NIX_DISK_IMAGE:-./nixos.qcow2}")
        cd ../other
        dir=${source}
        test "$dir" = "$TMPDIR/start/vm-logs"
        test -d "$TMPDIR/start/vm-logs"
        touch $out
    ''
