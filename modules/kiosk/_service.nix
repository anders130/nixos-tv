lib: restartSec: unit:
lib.recursiveUpdate {
    wantedBy = ["tv-session.target"];
    partOf = ["tv-session.target"];
    unitConfig.StartLimitIntervalSec = 0;
    serviceConfig = {
        Restart = "always";
        RestartSec = restartSec;
    };
}
unit
