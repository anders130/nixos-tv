{
    den.aspects.launcher.clock.nixos = {lib, ...}: let
        inherit (lib) types;
        inherit (import ./_types.nix lib) option;
    in {
        options.tv.launcher.clock = {
            enable = option types.bool true;
            format = option types.str "%H:%M";
            dateFormat = option types.str "%A, %-d %B";
        };
    };
}
