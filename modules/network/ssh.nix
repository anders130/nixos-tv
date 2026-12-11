{
    den.aspects.ssh.nixos = {
        config,
        lib,
        ...
    }: let
        keys = config.tv.ssh.authorizedKeys;
    in {
        options.tv.ssh.authorizedKeys = lib.mkOption {
            type = lib.types.listOf lib.types.singleLineStr;
            default = [];
        };

        config = lib.mkIf (keys != []) {
            services.openssh = {
                enable = true;
                settings = {
                    PasswordAuthentication = false;
                    KbdInteractiveAuthentication = false;
                    PermitRootLogin = "prohibit-password";
                };
            };
            users.users.root.openssh.authorizedKeys.keys = keys;
        };
    };
}
