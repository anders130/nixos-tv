{
    stdenv,
    lib,
    fetchurl,
    runCommand,
    autoPatchelfHook,
    makeWrapper,
    alsa-lib,
    at-spi2-atk,
    fontconfig,
    gtk3,
    libarchive,
    libepoxy,
    libGL,
    libsecret,
    libsoup_3,
    mpv-unwrapped,
    sqlite,
    webkitgtk_4_1,
    xdg-user-dirs,
}: let
    version = "3.1.1";
    platform =
        {
            x86_64-linux = {
                tag = "Linux";
                hash = "sha256-tuaqj8rPFw4oqdt7faPvkge/mpXAFRukk2PrrglYcyY=";
                libmpv = [];
            };
            aarch64-linux = {
                tag = "LinuxARM64";
                hash = "sha256-wCsF5fdxar88SpuTjX0Uj4dIAZ+56X5Qwwl/LMq641E=";
                libmpv = [libmpv1];
            };
        }.${
            stdenv.hostPlatform.system
        };
    libmpv1 = runCommand "libmpv.so.1" {} "mkdir -p $out/lib && ln -s ${mpv-unwrapped}/lib/libmpv.so.2 $out/lib/libmpv.so.1";
    dlopened = [libGL mpv-unwrapped sqlite] ++ platform.libmpv;
in
    stdenv.mkDerivation {
        pname = "moonfin";
        inherit version;

        src = fetchurl {
            url = "https://github.com/Moonfin-Client/Moonfin-Core/releases/download/${version}/Moonfin_${platform.tag}_v${version}_system-libs.tar.gz";
            inherit (platform) hash;
        };

        nativeBuildInputs = [autoPatchelfHook makeWrapper];
        buildInputs = [alsa-lib at-spi2-atk fontconfig gtk3 libarchive libepoxy libsecret libsoup_3 webkitgtk_4_1] ++ dlopened;
        autoPatchelfIgnoreMissingDeps = ["libjvm.so"];

        installPhase = ''
            runHook preInstall
            mkdir -p $out/bin $out/lib/moonfin
            cp -r data lib moonfin-bin $out/lib/moonfin/
            cp -r share $out/share
            makeWrapper $out/lib/moonfin/moonfin-bin $out/bin/moonfin \
                --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath dlopened} \
                --prefix PATH : ${lib.makeBinPath [xdg-user-dirs]}
            runHook postInstall
        '';

        passthru.appId = "org.moonfin.linux";

        meta = {
            description = "Jellyfin, Emby and Plex client";
            homepage = "https://github.com/Moonfin-Client/Moonfin-Core";
            license = lib.licenses.gpl2Only;
            sourceProvenance = [lib.sourceTypes.binaryNativeCode];
            platforms = ["x86_64-linux" "aarch64-linux"];
            mainProgram = "moonfin";
        };
    }
