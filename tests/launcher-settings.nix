{
    pkgs,
    self,
}: let
    rendered = pkgs.writeText "launcher.json" self.nixosConfigurations.tv-vm.config.environment.etc."tv/launcher.json".text;
in
    pkgs.runCommand "launcher-settings" {nativeBuildInputs = [pkgs.jq];} ''
        diff <(jq -S 'del(.apps)' ${rendered}) <(jq -S . ${./fixtures/launcher.json})
        diff <(jq -c '[.apps[] | [.id, .order]]' ${rendered}) <(echo '[["youtube",10],["moonfin",20],["moonlight",40],["zdf",50],["phone",60],["cast",70]]')
        touch $out
    ''
