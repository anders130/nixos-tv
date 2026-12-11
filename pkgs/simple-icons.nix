{
    lib,
    fetchurl,
    runCommand,
    librsvg,
    imagemagick,
}: let
    version = "15.0.0";
    hashes = {
        android = "sha256-/1ccXiEWPwfdcXbUZwQRNE9VQJ0262NGtAIhCtfALEs=";
        dlna = "sha256-eSFH6Z5HBHyEEG3NMHUak1qvBsl5lsbi4egstVGAwsw=";
        youtube = "sha256-UDiAisu8Tm7doWy+scxt7IDk5O5OIn4DnEEin6Iiqow=";
        zdf = "sha256-CyHK9RAiuwh5PvW0muxAmZdnZAK0rVIrrMh8j1m7xqg=";
    };
    render = slug: hash: fill:
        runCommand "${slug}-icon.png" {nativeBuildInputs = [librsvg imagemagick];} ''
            sed 's|<svg |<svg fill="${fill}" |' ${fetchurl {
                url = "https://cdn.jsdelivr.net/npm/simple-icons@${version}/icons/${slug}.svg";
                inherit hash;
            }} > icon.svg
            rsvg-convert --width 1024 --keep-aspect-ratio icon.svg -o full.png
            magick full.png -trim +repage $out
        '';
in
    lib.mapAttrs render hashes
