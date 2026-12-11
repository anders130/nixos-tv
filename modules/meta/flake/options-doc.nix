{
    inputs,
    lib,
    ...
}: let
    begin = "<!-- options:begin -->";
    end = "<!-- options:end -->";
    readme = ../../../README.md;
in {
    perSystem = {pkgs, ...}: let
        inherit (inputs.self.nixosConfigurations.tv-vm) options;
        doc = pkgs.nixosOptionsDoc {
            options.tv = {inherit (options.tv) apps keyboard launcher screensaver settings;};
            warningsAreErrors = false;
            transformOptions = option: option // {declarations = [];};
        };
        table = pkgs.runCommand "launcher-options.md" {nativeBuildInputs = [pkgs.jq];} ''
            {
                echo '| Option | Type | Default |'
                echo '| --- | --- | --- |'
                jq -r '
                    def cell: gsub("\\s+"; " ") | gsub("\\|"; "\\|");
                    to_entries | sort_by(.key) | .[] |
                    "| `\(.key)` | \(.value.type | cell) | \(if .value.default then "`\(.value.default.text | cell)`" else "(required)" end) |"
                ' ${doc.optionsJSON}/share/doc/nixos/options.json
            } > $out
        '';
        splice = pkgs.writeShellApplication {
            name = "options-doc";
            runtimeInputs = [pkgs.gawk];
            text = ''
                awk -v table=${table} -v begin=${lib.escapeShellArg begin} -v end=${lib.escapeShellArg end} '
                    $0 == begin { print; while ((getline line < table) > 0) print line; skip = 1; opened = 1; next }
                    $0 == end { skip = 0; closed = 1 }
                    !skip { print }
                    END {
                        if (!opened || !closed) {
                            print "options-doc: " FILENAME " lacks the markers " begin " and " end > "/dev/stderr"
                            exit 1
                        }
                    }
                ' "''${1:-README.md}"
            '';
        };
    in {
        packages.options-doc = table;
        apps.options-doc = {
            type = "app";
            program = "${pkgs.writeShellScript "options-doc-write" ''
                ${lib.getExe splice} README.md > README.md.new && mv README.md.new README.md || { rm -f README.md.new; exit 1; }
            ''}";
        };
        checks.options-doc = pkgs.runCommand "options-doc" {} ''
            ${lib.getExe splice} ${readme} > spliced
            if ! diff -u ${readme} spliced; then
                echo "README.md option reference is out of date: nix run .#options-doc" >&2
                exit 1
            fi
            touch $out
        '';
    };
}
