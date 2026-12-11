{
    den.aspects.launcher.background.nixos = {lib, ...}: let
        inherit (lib) types;
        inherit (import ./_types.nix lib) option;
    in {
        options.tv.launcher.background = {
            enable = option types.bool true;
            max = option types.ints.positive 3;
            freeze = option types.bool true;
        };
    };
}
