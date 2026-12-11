{
    den.aspects.keyboard.size.nixos = {lib, ...}: let
        inherit (import ../launcher/_types.nix lib) option;
        px = option lib.types.ints.positive;
    in {
        options.tv.keyboard.size = {
            key = px 64;
            unit = px 92;
            gap = px 12;
            radius = px 16;
            label = px 30;
            action = px 22;
            glyph = px 30;
            preview = px 60;
            previewText = px 30;
            previewGap = px 24;
            top = px 28;
            bottom = px 44;
            fade = px 140;
        };
    };
}
