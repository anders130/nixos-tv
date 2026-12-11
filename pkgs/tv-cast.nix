{
    writers,
    python3Packages,
}:
writers.writePython3Bin "tv-cast" {
    libraries = [python3Packages.async-upnp-client];
    flakeIgnore = ["E501"];
} (builtins.readFile ./tv-cast.py)
