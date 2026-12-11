{
    # Preset key map for the ZhenYe Tech BLE Remote Keyboard, a cheap TV remote
    # whose USB dongle reports as 1915:1001. Other remotes: set `tv.remote`
    # yourself (`evtest` shows the key names).
    den.aspects.remote.nixos.tv.remote = {
        ids = "1915:1001";
        home = "homepage";
        back = "back";
        ok = "c0041";
        power = "power";
        volumeUp = "volumeup";
        volumeDown = "volumedown";
    };
}
