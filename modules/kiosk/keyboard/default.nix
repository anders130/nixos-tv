{den, ...}: {
    den.aspects.keyboard = {
        includes = [den.aspects.keyboard._];
        nixos = {
            config,
            lib,
            pkgs,
            ...
        }: let
            inherit (lib) mkOption types;
            cfg = config.tv.keyboard;
        in {
            options.tv.keyboard = {
                enable = mkOption {
                    type = types.bool;
                    default = true;
                };
                layout = mkOption {
                    type = types.strMatching "[a-z]+";
                    default = "us";
                    example = "fr";
                    description = ''
                        The XKB layout (as in `services.xserver.xkb.layout`) the on-screen keyboard's letters follow, e.g. `"de"`, `"fr"`, `"cz"`.
                        The grid is generated from xkeyboard-config at build time: the letters of the three letter rows, other letters of the layout (e.g. `ß`) on the shortest row or a row of their own, and the layout's currency on the symbols page; an unknown layout fails the build.
                        Typing does not depend on it: the keyboard sends text, not key codes.
                    '';
                };
                variant = mkOption {
                    type = types.strMatching "[a-z0-9_]*";
                    default = "";
                    example = "dvorak";
                    description = "The XKB variant of `tv.keyboard.layout` (as in `services.xserver.xkb.variant`); empty for the basic one.";
                };
                package = mkOption {
                    type = types.package;
                    default = pkgs.callPackage ../../../pkgs/tv-keyboard.nix {};
                    defaultText = lib.literalExpression "pkgs.callPackage ./pkgs/tv-keyboard.nix { }";
                };
                shell = mkOption {
                    type = types.path;
                    default = cfg.package.shell;
                    defaultText = lib.literalExpression "config.tv.keyboard.package.shell";
                };
                chromiumFlags = mkOption {
                    type = types.listOf types.str;
                    readOnly = true;
                    default = lib.optionals cfg.enable ["--enable-wayland-ime" "--wayland-text-input-version=3"];
                    defaultText = lib.literalExpression ''lib.optionals config.tv.keyboard.enable [ "--enable-wayland-ime" "--wayland-text-input-version=3" ]'';
                };
                hidePreview = mkOption {
                    type = types.listOf types.str;
                    default = [];
                };
                backspaceIsBack = mkOption {
                    type = types.listOf types.str;
                    default = [];
                };
                optOut = mkOption {
                    type = types.str;
                    readOnly = true;
                    default = "QT_IM_MODULE=compose GTK_IM_MODULE=gtk-im-context-simple";
                };
            };

            config = lib.mkIf cfg.enable {
                environment = {
                    systemPackages = [cfg.package];
                    etc = {
                        "tv/keyboard.json".text = builtins.toJSON {
                            version = 1;
                            inherit (cfg) layout size hidePreview backspaceIsBack;
                            layoutFile = cfg.package.layoutFor cfg.layout cfg.variant;
                            phone = {
                                inherit (cfg.phone) enable port linger host;
                                allow = cfg.phone.allowFrom;
                            };
                            inherit (config.tv.launcher) theme;
                        };
                        "tv/keyboard-shell".source = cfg.shell;
                    };
                };
            };
        };
    };
}
