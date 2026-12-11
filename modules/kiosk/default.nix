{den, ...}: {
    den.aspects.kiosk.includes = with den.aspects; [
        cast
        chromium
        cursor
        display
        keyring
        keyboard
        keys
        launcher
        locale
        moonfin
        moonlight
        mpv
        phone
        power
        session
        sway
        volume
        youtube
        zdf
    ];
}
