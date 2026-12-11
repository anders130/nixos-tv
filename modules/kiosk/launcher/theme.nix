{
    den.aspects.launcher.theme.nixos = {lib, ...}: let
        inherit (lib) types;
        inherit (import ./_types.nix lib) option color fraction;
        px = option types.ints.positive;
        ms = option types.ints.unsigned;
        shadow = blur: offset: opacity: {
            blur = px blur;
            offset = option types.ints.unsigned offset;
            opacity = option fraction opacity;
        };
    in {
        options.tv.launcher.theme = {
            font = option types.str "Inter";
            colors = {
                background = option color "#07080c";
                backdrop = option color "#171c28";
                accent = option color "#3d4a63";
                text = option color "#ffffff";
                ring = option color "#ffffff";
                shadow = option color "#000000";
            };
            opacity = {
                label = option fraction 0.85;
                marker = option fraction 0.8;
                date = option fraction 0.8;
                attribution = option fraction 0.72;
                dimmed = option fraction 0.72;
                tint = option fraction 0.3;
                glow = option fraction 0.75;
                wallpaperGlow = option fraction 0.1;
                ring = option fraction 0.95;
                pulse = option fraction 0.55;
                toast = option fraction 0.85;
                toastBorder = option fraction 0.2;
                menu = option fraction 0.88;
                menuBorder = option fraction 0.16;
            };
            scrim = {
                top = option fraction 0.45;
                topReach = option fraction 0.2;
                bottom = option fraction 0.88;
                bottomReach = option fraction 0.45;
            };
            glow = {
                x = option fraction 0.74;
                y = option fraction 0.36;
            };
            shadow = {
                text = {
                    offset = option types.ints.unsigned 2;
                    opacity = option fraction 0.5;
                };
                card = shadow 24 10 0.45;
                glow = shadow 36 12 0.55;
            };
            size = {
                clock = px 56;
                date = px 24;
                label = px 24;
                attribution = px 18;
                monogram = px 64;
                toast = px 26;
                spinner = px 40;
                marker = px 6;
                menu = px 26;
                menuTitle = px 18;
            };
            radius = {
                card = px 22;
                menu = px 20;
            };
            effects = {
                glow = option types.bool true;
                shadows = option types.bool true;
                smoothShapes = option types.bool true;
            };
            focus = {
                scale = option (types.numbers.between 1.0 1.5) 1.1;
                ring = px 4;
            };
            motion = {
                focus = ms 160;
                fade = ms 300;
                backdrop = ms 400;
                wallpaper = ms 1500;
                pulse = ms 700;
                spinner = ms 2000;
                toast = ms 5000;
                longPress = ms 600;
            };
        };
    };
}
