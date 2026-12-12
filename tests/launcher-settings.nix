{
    pkgs,
    self,
}: let
    rendered = pkgs.writeText "launcher.json" self.nixosConfigurations.tv-vm.config.environment.etc."tv/launcher.json".text;
in
    pkgs.runCommand "launcher-settings" {nativeBuildInputs = [pkgs.jq];} ''
        diff <(jq -S 'del(.apps)' ${rendered}) <(jq -S . ${./fixtures/launcher.json})
        diff <(jq -c '[.apps[].id]' ${rendered}) <(echo '["youtube","moonfin","moonlight","zdf","phone","cast"]')
        touch $out
    ''
