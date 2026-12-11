inputs:
inputs.nix-lib.lib.mkFlake {
    inherit inputs;
    module = inputs.import-tree [./hosts ./modules];
}
