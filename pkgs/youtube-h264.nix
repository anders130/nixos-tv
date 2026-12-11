{
    runCommand,
    writeText,
}: let
    script = "h264.js";
    manifest = writeText "manifest.json" (builtins.toJSON {
        manifest_version = 3;
        name = "H.264 only";
        version = "1";
        content_scripts = [
            {
                matches = ["<all_urls>"];
                js = [script];
                run_at = "document_start";
                all_frames = true;
                world = "MAIN";
            }
        ];
    });
in
    runCommand "youtube-h264" {} ''
        install -D -m 444 ${manifest} $out/manifest.json
        install -m 444 ${./youtube-h264.js} $out/${script}
    ''
