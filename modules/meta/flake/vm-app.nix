{inputs, ...}: let
    # The runner of a host's VM (config.system.build.vm) that first hands the
    # remote's USB device node (tv.remote.ids) to the user, so QEMU can pass it
    # through. Exported as lib.mkVmApp for flakes that define their own VM host.
    mkVmApp = pkgs: config: let
        id = builtins.split ":" config.tv.remote.ids;
    in
        pkgs.writeShellApplication {
            name = "tv-vm";
            text = ''
                for dev in /sys/bus/usb/devices/*; do
                    [ "$(cat "$dev/idVendor" 2>/dev/null)" = ${builtins.head id} ] || continue
                    [ "$(cat "$dev/idProduct" 2>/dev/null)" = ${builtins.elemAt id 2} ] || continue
                    node=$(printf '/dev/bus/usb/%03d/%03d' "$(cat "$dev/busnum")" "$(cat "$dev/devnum")")
                    [ -w "$node" ] || sudo chown "$USER" "$node"
                done
                exec ${config.system.build.vm}/bin/run-nixos-vm "$@"
            '';
        };
in {
    flake.lib.mkVmApp = mkVmApp;
    perSystem = {pkgs, ...}: let
        run = mkVmApp pkgs inputs.self.nixosConfigurations.tv-vm.config;
    in {
        packages.tv-vm = run;
        apps.tv-vm = {
            type = "app";
            program = "${run}/bin/tv-vm";
        };
    };
}
