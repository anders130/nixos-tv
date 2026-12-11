lib: let
    seconds = {
        s = 1;
        min = 60;
        h = 3600;
        d = 86400;
    };
    parts = builtins.match "([1-9][0-9]{0,8})(s|min|h|d)";
    toSeconds = text: let
        match = parts text;
    in
        lib.toInt (lib.head match) * seconds.${lib.last match};
in {
    option = type: default: lib.mkOption {inherit type default;};
    color = lib.types.strMatching "#[0-9a-fA-F]{6}";
    fraction = lib.types.numbers.between 0.0 1.0;
    # "90s", "10min", "1h", "2d": at most a year.
    interval = lib.types.addCheck (lib.types.strMatching "[1-9][0-9]{0,8}(s|min|h|d)") (text: parts text != null && toSeconds text <= 365 * seconds.d) // {description = "an interval up to a year: a number with s, min, h or d";};
    inherit toSeconds;
}
