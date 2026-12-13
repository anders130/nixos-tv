{
    flake.templates.default = {
        path = ../../../templates/default;
        description = "A Raspberry Pi 5 TV and a PC TV built with nixos-tv";
        welcomeText = ''
            # nixos-tv

            - `common.nix`: time zone, keyboard layout, apps; `living-room.nix`: the Pi 5; `pc.nix`: a PC.
            - Pi 5 image: `nix build .#nixosConfigurations.living-room.config.system.build.sdImage`
            - PC disk image: `nix build .#nixosConfigurations.pc.config.system.build.image`, write `result/nixos-tv.img` to its disk or a USB stick

            Option reference: the README of github:anders130/nixos-tv.
        '';
    };
}
