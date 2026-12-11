{
    den.aspects.vm-phone.nixos = let
        guest = (import ../apps/phone/_stream.nix).port;
    in {
        virtualisation.forwardPorts = [
            {
                from = "host";
                host.port = guest + 10000;
                guest.port = guest;
            }
        ];
    };
}
