{
    den.aspects.keyring.nixos = let
        keyrings = "%h/.local/share/keyrings";
    in {
        services.gnome.gnome-keyring.enable = true;
        systemd.user.tmpfiles.rules = [
            "d ${keyrings} 0700 - - -"
            "f ${keyrings}/login.keyring 0600 - - - [keyring]\\ndisplay-name=login\\n"
            "f ${keyrings}/default 0600 - - - login"
        ];
    };
}
