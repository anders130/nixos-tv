{
    den.aspects.launcher.layout.nixos = {lib, ...}: let
        inherit (lib) types;
        inherit (import ./_types.nix lib) option fraction;
        px = option types.ints.unsigned;
    in {
        options.tv.launcher.layout = {
            inset = px 96;
            top = px 64;
            bottom = px 100;
            clock = {
                position = option (types.enum ["top-right" "top-left"]) "top-right";
                gap = px 2;
            };
            card = {
                width = px 256;
                height = px 144;
                spacing = px 32;
                spinnerMargin = px 14;
                marker = px 5;
            };
            label.gap = px 22;
            logo = {
                width = option fraction 0.62;
                height = option fraction 0.56;
            };
            attribution.bottom = px 36;
            menu = {
                width = px 300;
                padding = px 8;
                indent = px 20;
                row = px 56;
                title = px 40;
                gap = px 24;
            };
            toast = {
                paddingX = px 28;
                paddingY = px 14;
            };
        };
    };
}
