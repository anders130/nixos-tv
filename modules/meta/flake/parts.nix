{inputs, ...}: {
    imports = [
        inputs.flake-file.flakeModules.default
        inputs.flake-follows.flakeModules.flake-follows
        inputs.den.flakeModule
    ];

    flake-file = {
        description = "NixOS smart TV kiosk";
        nixConfig = {
            abort-on-warn = true;
            extra-experimental-features = ["pipe-operators"];
        };
        formatter = pkgs: (pkgs.extend inputs.nix-lib.overlays.default).alejandra-with-config;
        inputs = {
            flake-file.url = "github:vic/flake-file";
            flake-follows.url = "github:anders130/flake-follows";
            nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
            flake-parts.url = "github:hercules-ci/flake-parts";
            nix-lib.url = "github:anders130/nix-lib";
            import-tree.url = "github:denful/import-tree";
            den.url = "github:denful/den";
            nixpkgs-lib.follows = "nixpkgs";
        };
    };
}
