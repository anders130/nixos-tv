{writers}:
writers.writePython3Bin "tv-phone" {flakeIgnore = ["E501"];} (builtins.readFile ./tv-phone.py)
