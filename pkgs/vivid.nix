{
    stdenv,
    kernel,
    kernelModuleMakeFlags,
}:
stdenv.mkDerivation {
    pname = "vivid";
    inherit (kernel) version src;

    __structuredAttrs = true;
    strictDeps = true;
    nativeBuildInputs = kernel.moduleBuildDependencies;

    unpackPhase = ''
        tar -xf $src --strip-components=1 --wildcards '*/drivers/media/test-drivers/vivid' '*/drivers/media/common/v4l2-tpg'
        mkdir module
        cp drivers/media/test-drivers/vivid/*.[ch] drivers/media/common/v4l2-tpg/*.c module/
        {
            echo "ccflags-y += -DCONFIG_VIDEO_VIVID_CEC=1 -DCONFIG_VIDEO_VIVID_MAX_DEVS=64"
            sed -n '/^vivid-objs :=/,/[^\\]$/p' drivers/media/test-drivers/vivid/Makefile
            echo "vivid-objs += vivid-cec.o"
            grep '^v4l2-tpg-objs' drivers/media/common/v4l2-tpg/Makefile
            echo "obj-m += v4l2-tpg.o vivid.o"
        } > module/Kbuild
    '';

    makeFlags =
        kernelModuleMakeFlags
        ++ [
            "-C"
            "${kernel.dev}/lib/modules/${kernel.modDirVersion}/build"
            "M=$(NIX_BUILD_TOP)/module"
            "KERNELRELEASE=${kernel.modDirVersion}"
        ];
    buildFlags = ["modules"];
    installTargets = ["modules_install"];
    installFlags = [
        "DEPMOD=true"
        "INSTALL_MOD_PATH=${placeholder "out"}"
    ];
}
