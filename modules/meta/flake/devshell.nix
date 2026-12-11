{
    perSystem = {pkgs, ...}: {
        devShells.default = pkgs.mkShell {
            packages = with pkgs; [
                cargo
                clippy
                rustc
                rustfmt
                quickshell
            ];
        };
    };
}
