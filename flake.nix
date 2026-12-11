# DO-NOT-EDIT. This file was auto-generated using github:denful/flake-file.
# Use `nix run .#write-flake` to regenerate it.
{
    description = "NixOS smart TV kiosk";

    outputs = inputs: import ./outputs.nix inputs;

    nixConfig = {
        abort-on-warn = true;
        extra-experimental-features = ["pipe-operators"];
        extra-substituters = ["https://nixos-raspberrypi.cachix.org"];
        extra-trusted-public-keys = ["nixos-raspberrypi.cachix.org-1:4iMO9LXa8BqhU+Rpg6LQKiGa2lsNh/j2oiYLNOQ5sPI="];
    };

    inputs = {
        den.url = "github:denful/den";
        flake-file.url = "github:vic/flake-file";
        flake-follows.url = "github:anders130/flake-follows";
        flake-parts = {
            url = "github:hercules-ci/flake-parts";
            inputs.nixpkgs-lib.follows = "nixpkgs-lib";
        };
        import-tree.url = "github:denful/import-tree";
        nix-lib = {
            url = "github:anders130/nix-lib";
            inputs = {
                flake-parts.follows = "flake-parts";
                import-tree.follows = "import-tree";
                nixpkgs-lib.follows = "nixpkgs-lib";
            };
        };
        nixos-raspberrypi.url = "github:nvmd/nixos-raspberrypi/main";
        nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
        nixpkgs-lib.follows = "nixpkgs";
    };
}
