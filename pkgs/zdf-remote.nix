{
    runCommand,
    writeText,
}: let
    script = "remote.js";
    manifest = writeText "manifest.json" (builtins.toJSON {
        manifest_version = 3;
        name = "TV remote for HbbTV apps";
        version = "1";
        content_scripts = [
            {
                matches = ["<all_urls>"];
                js = [script];
                run_at = "document_start";
                world = "MAIN";
            }
        ];
    });
in
    runCommand "zdf-remote" {} ''
        install -D -m 444 ${manifest} $out/manifest.json
        install -m 444 ${./zdf-remote.js} $out/${script}
    ''
