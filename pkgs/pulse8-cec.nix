# The Pulse-Eight USB-CEC adapter's driver, built out of tree: the NixOS
# kernel leaves MEDIA_CEC_SUPPORT (and so every USB CEC driver) off. The
# adapter is a USB serial device; `inputattach --pulse8-cec` binds it.
{
    stdenv,
    kernel,
    kernelModuleMakeFlags,
}:
stdenv.mkDerivation {
    pname = "pulse8-cec";
    inherit (kernel) version src;

    __structuredAttrs = true;
    strictDeps = true;
    nativeBuildInputs = kernel.moduleBuildDependencies;

    unpackPhase = ''
        tar -xf $src --strip-components=1 --wildcards '*/drivers/media/cec/usb/pulse8'
        mkdir module
        cp drivers/media/cec/usb/pulse8/pulse8-cec.c module/
        echo "obj-m += pulse8-cec.o" > module/Kbuild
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
