{
    lib,
    fetchurl,
    linkFarm,
    writeText,
}: let
    thumb = "https://thumb.wikimedia.org/wikipedia/commons/thumb";
    pictures = [
        {
            name = "1-grossvenediger";
            path = "3/3a/Gro%C3%9Fvenediger_von_Osten.jpg/1920px-Gro%C3%9Fvenediger_von_Osten.jpg";
            hash = "sha256-v+86ko/idAFxuuq21cOF8OABuVSJEf5uSzGXbDCVxkU=";
            title = "Großvenediger von Osten";
            author = "Jörg Braukmann";
        }
        {
            name = "2-bled";
            path = "e/ea/Blejski_otok%2C_Bled%2C_Slovenija_%282025%29.jpg/1920px-Blejski_otok%2C_Bled%2C_Slovenija_%282025%29.jpg";
            hash = "sha256-UKv1oeb9TKkpDgSKn4g+7vseWbi/+6RAonBwnzHEjWM=";
            title = "Blejski otok, Bled, Slovenija (2025)";
            author = "Petar Milošević";
        }
        {
            name = "3-maredsous";
            path = "4/41/Maredsous_Abbey_in_2024.jpg/1920px-Maredsous_Abbey_in_2024.jpg";
            hash = "sha256-jFsQW3fU3P8i7JCrwDKzQk0+tyCetgfZC7+JXQUlxeM=";
            title = "Maredsous Abbey in 2024";
            author = "Thomas Fuhrmann";
        }
        {
            name = "4-aurachtal";
            path = "f/f8/Aurachtal_Freileitung-20211024-RM-111013.jpg/1920px-Aurachtal_Freileitung-20211024-RM-111013.jpg";
            hash = "sha256-WblFbgrJqRAjJ4HGL6K/Zeuurf6Z6kaUC1v1TNfRpr0=";
            title = "Aurachtal Freileitung";
            author = "Ermell";
        }
    ];
    files = picture: {
        "${picture.name}.jpg" = fetchurl {
            name = "${picture.name}.jpg";
            url = "${thumb}/${picture.path}";
            inherit (picture) hash;
        };
        "${picture.name}.json" = writeText "${picture.name}.json" (builtins.toJSON {
            inherit (picture) title author;
            licence = "CC BY-SA 4.0";
        });
    };
in
    linkFarm "commons-samples" (lib.mergeAttrsList (map files pictures))
