{
    den.aspects.moonlight.sway.nixos = {
        lib,
        pkgs,
        ...
    }: let
        inherit (pkgs.callPackage ../../../pkgs/moonlight.nix {}) appId;
    in {
        environment.etc."tv/sway.conf".text = lib.mkAfter ''
            for_window [app_id="^${lib.escapeRegex appId}$"] shortcuts_inhibitor disable
        '';
    };
}
