{inputs, ...}: {
    flake-file = {
        nixConfig = {
            extra-substituters = ["https://nixos-raspberrypi.cachix.org"];
            extra-trusted-public-keys = ["nixos-raspberrypi.cachix.org-1:4iMO9LXa8BqhU+Rpg6LQKiGa2lsNh/j2oiYLNOQ5sPI="];
        };
        inputs.nixos-raspberrypi.url = "github:nvmd/nixos-raspberrypi/main";
    };
    flake-follows.exclude = ["nixos-raspberrypi/nixpkgs"];
    den.aspects.raspberry.nixos = {
        config,
        lib,
        pkgs,
        ...
    }: let
        # Raspberry Pi's FFmpeg fork with the V4L2 request API (the HEVC
        # decoder of the Pi 4 and 5), as nixos-raspberrypi builds and caches
        # it; the headless variant is the one whose headers are cached too.
        ffmpeg = inputs.nixos-raspberrypi.packages.${pkgs.stdenv.hostPlatform.system}.ffmpeg_8-headless;
        mpv = pkgs.mpv.override {mpv-unwrapped = pkgs.mpv-unwrapped.override {inherit ffmpeg;};};
    in {
        imports = [inputs.nixos-raspberrypi.nixosModules.sd-image];

        options.tv.raspberry.hevc.enable = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Hardware HEVC decoding in mpv (Phone, Cast) on a Pi 4 or 5: mpv built against Raspberry Pi's FFmpeg (V4L2 request API) with --hwdec=drm-copy. FFmpeg comes from the nixos-raspberrypi cache; mpv itself is built from source (on an x86 machine under aarch64 emulation).";
        };

        config = {
            boot.supportedFilesystems.zfs = lib.mkForce false;
            tv.mpv = lib.mkIf config.tv.raspberry.hevc.enable {
                package = mpv;
                flags = lib.mkBefore ["--hwdec=drm-copy"];
            };
        };
    };
}
