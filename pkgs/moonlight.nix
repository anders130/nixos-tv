{
    moonlight-qt,
    runCommand,
    librsvg,
}:
moonlight-qt.overrideAttrs (old: {
    passthru =
        old.passthru or {}
        // {
            appId = "com.moonlight_stream.Moonlight";
            color = "#3F51B5";
            icon = runCommand "moonlight-icon.png" {nativeBuildInputs = [librsvg];} ''
                rsvg-convert --width 1024 --keep-aspect-ratio ${moonlight-qt}/share/icons/hicolor/scalable/apps/moonlight.svg -o $out
            '';
        };
})
