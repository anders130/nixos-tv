{
    den.aspects.chromium.nixos = {lib, ...}: {
        options.tv.chromium.flags = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [];
        };
    };
}
