#!/usr/bin/env python3
"""Build a sample library for trying Hub without going online.

    scripts/sample-library.py [games] [video] [music] [comics]   # default: all
    .media-test/run.sh                                           # run Hub on it

Real metadata and artwork are downloaded from public sources, none of which needs
a key, and written in the formats Hub reads. The content itself is fake: ROMs and
videos are empty files. Tracks and comics hold only their metadata, because Hub
reads that from inside the file.

Everything goes in `.media-test/`, which git ignores. Hub's own configuration is
not touched: `run.sh` uses a profile in there, with online lookups off. Downloads
are kept in `.media-test/downloads`, so building again is quick and works offline.

Needs ImageMagick (`magick`). Sources: LaunchBox Games Database, libretro
thumbnails, TMDB (through a dataset on Hugging Face), TVmaze, MusicBrainz, Cover
Art Archive, MangaDex, Open Library and Wikipedia. Their artwork is not ours to
pass on; do not commit or publish the result.
"""

import collections
import hashlib
import html
import json
import re
import shutil
import subprocess
import sys
import threading
import time
import unicodedata
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / ".media-test"
DOWNLOADS = ROOT / "downloads"
USER_AGENT = "offline-sample-builder/1.0"

# Seconds between requests, for the services that ask for it. Others get 0.
INTERVALS = {
    "musicbrainz.org": 1.1,
    "api.tvmaze.com": 0.55,
    "api.mangadex.org": 0.3,
    "openlibrary.org": 1.0,
    "en.wikipedia.org": 0.2,
    "datasets-server.huggingface.co": 0.5,
}

quote = urllib.parse.quote


# --- Downloading -----------------------------------------------------------

_hosts = collections.defaultdict(threading.Lock)
_next = collections.defaultdict(float)


def wait_turn(host):
    with _hosts[host]:
        time.sleep(max(0, _next[host] - time.monotonic()))
        _next[host] = time.monotonic() + INTERVALS.get(host, 0)


def fetch(url, tries=10):
    """The body at `url`, from the downloads if it is there; None if there is none."""
    kept = DOWNLOADS / hashlib.sha1(url.encode()).hexdigest()
    if kept.exists():
        return kept.read_bytes() or None
    host = urllib.parse.urlsplit(url).hostname
    for attempt in range(tries):
        wait_turn(host)
        try:
            request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
            with urllib.request.urlopen(request, timeout=60) as response:
                body = response.read()
            break
        except urllib.error.HTTPError as error:
            if error.code in (400, 403, 404, 410):
                body = b""  # Remembered, so that it is not asked for again.
                break
            problem = error
            # Being told to slow down is meant for every request to the host.
            after = error.headers.get("Retry-After", "")
            pause = min(int(after), 120) if after.isdigit() else 5 * (attempt + 1)
            with _hosts[host]:
                _next[host] = time.monotonic() + pause
            if error.code in (429, 503):
                continue
        except OSError as error:
            problem = error
        time.sleep(2 * (attempt + 1))
    else:
        print(f"  gave up on {url}: {problem}", file=sys.stderr)
        return None
    part = kept.with_suffix(f".{threading.get_ident()}")
    part.write_bytes(body)
    part.rename(kept)
    return body or None


def fetch_json(url):
    body = fetch(url)
    try:
        return json.loads(body) if body else None
    except ValueError:
        return None


def save_image(urls, target, size):
    """Writes the first of `urls` that is an image to `target`, as a JPEG that
    fits in `size`. Returns whether there was one."""
    if target.exists():
        return True
    for url in filter(None, urls):
        body = fetch(url)
        if not body or not body.startswith((b"\xff\xd8", b"\x89PNG", b"RIFF")):
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        options = ["-background", "#202020", "-flatten", "-resize", f"{size}>"]
        command = ["magick", "-[0]", *options, "-strip", "-quality", "85", f"jpg:{target}"]
        if subprocess.run(command, input=body, capture_output=True).returncode == 0:
            return True
        target.unlink(missing_ok=True)
    return False


COVER, BACKDROP = "600x900", "1280x720"


# --- Writing ---------------------------------------------------------------


def safe(name):
    """A file name every filesystem takes."""
    name = re.sub(r"\s*:\s*", " - ", name)
    name = re.sub(r'[/\\*?"<>|\x00-\x1f]', "_", name).strip(" .")
    return name.encode()[:180].decode(errors="ignore").strip()


def put(path, contents=b""):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(contents.encode() if isinstance(contents, str) else contents)


def element(tag, fields):
    """An XML element with a child per field; a list repeats the child."""
    node = ET.Element(tag)
    for key, value in fields:
        for one in value if isinstance(value, list) else [value]:
            if one not in (None, ""):
                text = re.sub(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", "", str(one))
                ET.SubElement(node, key).text = text
    return node


def xml(node):
    ET.indent(node)
    return ET.tostring(node, encoding="utf-8", xml_declaration=True)


def plain(text):
    """Text without HTML or Markdown marks."""
    text = html.unescape(re.sub(r"<[^>]+>", "", text or ""))
    text = re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", text)
    text = re.split(r"\n\s*(?:---|\*\*\*|___)", text)[0]
    return re.sub(r"\*\*|__", "", text).strip()


def in_parallel(work, items, workers=8):
    with ThreadPoolExecutor(workers) as pool:
        return list(pool.map(work, items))


# --- Games -----------------------------------------------------------------

# Folder, extension, LaunchBox platform, libretro database, how many games. Without
# a database, a .zip is named by its arcade code and anything else by its title.
SYSTEMS = [
    ("atari2600", "a26", "Atari 2600", "Atari - 2600", 20),
    ("atari5200", "a52", "Atari 5200", "Atari - 5200", 12),
    ("atari7800", "a78", "Atari 7800", "Atari - 7800", 12),
    ("lynx", "lnx", "Atari Lynx", "Atari - Lynx", 12),
    ("jaguar", "j64", "Atari Jaguar", "Atari - Jaguar", 12),
    ("coleco", "col", "ColecoVision", "Coleco - ColecoVision", 12),
    ("intellivision", "int", "Mattel Intellivision", "Mattel - Intellivision", 12),
    ("vectrex", "vec", "GCE Vectrex", "GCE - Vectrex", 10),
    ("nes", "nes", "Nintendo Entertainment System", "Nintendo - Nintendo Entertainment System", 32),
    ("snes", "sfc", "Super Nintendo Entertainment System",
     "Nintendo - Super Nintendo Entertainment System", 32),
    ("n64", "z64", "Nintendo 64", "Nintendo - Nintendo 64", 32),
    ("gc", "rvz", "Nintendo GameCube", "Nintendo - GameCube", 24),
    ("wii", "wbfs", "Nintendo Wii", "Nintendo - Wii", 24),
    ("gb", "gb", "Nintendo Game Boy", "Nintendo - Game Boy", 20),
    ("gbc", "gbc", "Nintendo Game Boy Color", "Nintendo - Game Boy Color", 16),
    ("gba", "gba", "Nintendo Game Boy Advance", "Nintendo - Game Boy Advance", 32),
    ("nds", "nds", "Nintendo DS", "Nintendo - Nintendo DS", 24),
    ("virtualboy", "vb", "Nintendo Virtual Boy", "Nintendo - Virtual Boy", 10),
    ("sg-1000", "sg", "Sega SG-1000", "Sega - SG-1000", 10),
    ("mastersystem", "sms", "Sega Master System", "Sega - Master System - Mark III", 16),
    ("gamegear", "gg", "Sega Game Gear", "Sega - Game Gear", 16),
    ("megadrive", "md", "Sega Genesis", "Sega - Mega Drive - Genesis", 32),
    ("segacd", "chd", "Sega CD", "Sega - Mega-CD - Sega CD", 12),
    ("sega32x", "32x", "Sega 32X", "Sega - 32X", 12),
    ("saturn", "chd", "Sega Saturn", "Sega - Saturn", 16),
    ("dreamcast", "gdi", "Sega Dreamcast", "Sega - Dreamcast", 20),
    ("pcengine", "pce", "NEC TurboGrafx-16", "NEC - PC Engine - TurboGrafx 16", 12),
    ("pcenginecd", "chd", "NEC TurboGrafx-CD", "NEC - PC Engine CD - TurboGrafx-CD", 10),
    ("neogeo", "zip", "SNK Neo Geo AES", None, 16),
    ("ngpc", "ngc", "SNK Neo Geo Pocket Color", "SNK - Neo Geo Pocket Color", 10),
    ("wonderswancolor", "wsc", "WonderSwan Color", "Bandai - WonderSwan Color", 10),
    ("3do", "chd", "3DO Interactive Multiplayer", "The 3DO Company - 3DO", 12),
    ("arcade", "zip", "Arcade", None, 32),
    ("psx", "chd", "Sony Playstation", "Sony - PlayStation", 32),
    ("ps2", "iso", "Sony Playstation 2", "Sony - PlayStation 2", 32),
    ("ps3", "iso", "Sony Playstation 3", "Sony - PlayStation 3", 20),
    ("psp", "cso", "Sony PSP", "Sony - PlayStation Portable", 20),
    ("xbox", "iso", "Microsoft Xbox", "Microsoft - Xbox", 16),
    ("xbox360", "iso", "Microsoft Xbox 360", None, 20),
]

# These get their names from a RetroArch playlist and their artwork from its
# thumbnail directory instead of the gamelist, so that both ways are tried.
THROUGH_RETROARCH = {"gb", "gamegear", "n64", "dreamcast"}


def matching_key(title):
    """What two spellings of a game's title have in common."""
    title = re.split(r"[(\[]", title)[0]
    title = unicodedata.normalize("NFKD", title).encode("ascii", "ignore").decode().lower()
    words = re.findall(r"[a-z0-9]+", title.replace("'", ""))
    return "".join(word for word in words if word not in ("the", "a", "an", "and"))


def launchbox():
    """The well-described games per platform, best known first, and the arcade
    ROM names by title."""
    digest = DOWNLOADS / "launchbox.json"
    if digest.exists():
        return json.loads(digest.read_text())
    archive = DOWNLOADS / "launchbox.zip"
    if not archive.exists():
        print("games: downloading the LaunchBox database (110 MB)")
        body = urllib.request.Request(
            "https://gamesdb.launchbox-app.com/Metadata.zip", headers={"User-Agent": USER_AGENT}
        )
        part = archive.with_suffix(".part")
        with urllib.request.urlopen(body, timeout=60) as response, open(part, "wb") as file:
            shutil.copyfileobj(response, file)
        part.rename(archive)

    wanted = {platform for _, _, platform, _, _ in SYSTEMS}
    kinds = {"Box - Front", "Fanart - Background", "Screenshot - Gameplay"}
    fields = ("Name", "Overview", "ReleaseDate", "ReleaseYear", "MaxPlayers", "Genres",
              "Developer", "Publisher", "CommunityRatingCount", "CommunityRating", "DatabaseID")
    games = collections.defaultdict(list)
    images = collections.defaultdict(dict)
    arcade = {}
    with zipfile.ZipFile(archive) as files:
        for _, node in ET.iterparse(files.open("Metadata.xml")):
            if node.tag == "Game":
                if node.findtext("Platform") in wanted:
                    game = {field: node.findtext(field) or "" for field in fields}
                    games[node.findtext("Platform")].append(game)
                node.clear()
            elif node.tag == "GameImage":
                kind, region = node.findtext("Type"), node.findtext("Region") or ""
                if kind in kinds:
                    of_game = images[node.findtext("DatabaseID")]
                    if kind not in of_game or region in ("North America", "United States"):
                        of_game[kind] = node.findtext("FileName")
                node.clear()
        for _, node in ET.iterparse(files.open("Mame.xml")):
            if node.tag == "MameFile":
                if not node.findtext("CloneOf") and node.findtext("Name"):
                    arcade.setdefault(matching_key(node.findtext("Name")), node.findtext("FileName"))
                node.clear()

    best = {}
    needed = ("Overview", "Developer", "Publisher", "Genres", "MaxPlayers")
    for platform, listed in games.items():
        full = [
            game | {"images": images[game["DatabaseID"]]}
            for game in listed
            if all(game[field] for field in needed)
            and (game["ReleaseDate"] or game["ReleaseYear"])
            and "Box - Front" in images[game["DatabaseID"]]
        ]
        full.sort(key=lambda game: -int(game["CommunityRatingCount"] or 0))
        best[platform] = full[:300]
    digest.write_text(json.dumps({"games": best, "arcade": arcade}))
    return json.loads(digest.read_text())


def rom_names(database):
    """No-Intro/Redump names by title, from the listing of libretro's box art."""
    repository = database.replace(" ", "_")
    listing = fetch_json(
        f"https://api.github.com/repos/libretro-thumbnails/{repository}/git/trees/master?recursive=1"
    )
    names = collections.defaultdict(list)
    unofficial = re.compile(r"\((Beta|Proto|Demo|Sample|Hack|Unl|Pirate|Aftermarket|Virtual)")
    for file in (listing or {}).get("tree", []):
        found = re.fullmatch(r"Named_Boxarts/(.+)\.png", file["path"])
        # A link to another image is of another mode.
        if found and file["mode"] == "100644" and not unofficial.search(found[1]):
            names[matching_key(found[1])].append(found[1])
    return names


def pick_name(names, index):
    """One release of a game: mostly the American one, sometimes another."""
    order = ["(USA", "(World", "(Europe", "(Japan"]
    if index % 5 == 4:
        order = ["(Europe", "(Japan", *order]

    def rank(name):
        region = next((i for i, region in enumerate(order) if region in name), len(order))
        return region, len(name), name

    return min(names, key=rank)


def build_system(system, database_of_games):
    folder, extension, platform, database, count = system
    root = ROOT / "games" / folder
    names = rom_names(database) if database else {}
    entries, playlist, used = [], [], set()
    for game in database_of_games["games"].get(platform, []):
        if len(entries) == count:
            break
        key = matching_key(game["Name"])
        if database:
            found = names.get(key)
            name = pick_name(found, len(entries)) if found else None
        elif extension == "zip":
            name = database_of_games["arcade"].get(key)
        else:
            name = f"{safe(game['Name'])} (USA)"
        if not name or name in used:
            continue
        used.add(name)

        pictures = game["images"]
        launchbox_url = lambda kind: (
            pictures.get(kind) and "https://images.launchbox-app.com/" + quote(pictures[kind])
        )
        box = [launchbox_url("Box - Front")]
        if database:
            repository = database.replace(" ", "_")
            box.insert(0, "https://raw.githubusercontent.com/libretro-thumbnails/"
                          f"{repository}/master/Named_Boxarts/{quote(name)}.png")
        scene = [launchbox_url("Fanart - Background"), launchbox_url("Screenshot - Gameplay")]

        # A game on several discs is an .m3u naming them.
        disc = re.search(r" \(Disc [1A]\)", name)
        if disc:
            whole = name.replace(disc[0], "")
            discs = [f"{name.replace(disc[0], f' (Disc {n})')}.{extension}" for n in (1, 2)]
            for file in discs:
                put(root / file)
            rom = root / f"{whole}.m3u"
            put(rom, "\n".join(discs) + "\n")
        else:
            rom = root / f"{name}.{extension}"
            put(rom)

        fields = [
            ("path", f"./{rom.name}"),
            ("name", game["Name"]),
            ("desc", game["Overview"]),
            ("releasedate", (game["ReleaseDate"][:10].replace("-", "") or
                             game["ReleaseYear"] + "0101") + "T000000"),
            ("developer", game["Developer"]),
            ("publisher", game["Publisher"]),
            ("genre", game["Genres"].replace("; ", ", ").replace(";", ", ")),
            ("rating", str(float(game["CommunityRating"] or 0) / 5)),
            ("players", f"1-{game['MaxPlayers']}" if game["MaxPlayers"] != "1" else "1"),
        ]
        if folder in THROUGH_RETROARCH:
            thumbnails = ROOT / "retroarch" / "thumbnails" / database
            file = re.sub(r'[&*/:`<>?\\|"]', "_", game["Name"]) + ".png"
            cover = thumbnails / "Named_Boxarts" / file
            background = thumbnails / "Named_Snaps" / file
            fields = [field for field in fields if field[0] != "name"]
            playlist.append({
                "path": str(rom), "label": game["Name"], "core_path": "DETECT",
                "core_name": "DETECT", "crc32": "DETECT", "db_name": f"{database}.lpl",
            })
        else:
            cover = root / "media" / "covers" / f"{rom.stem}.jpg"
            background = root / "media" / "fanart" / f"{rom.stem}.jpg"
            fields.append(("image", f"./{cover.relative_to(root)}"))
            fields.append(("fanart", f"./{background.relative_to(root)}"))
        entries.append((fields, (box, cover, COVER), (scene, background, BACKDROP)))

    in_parallel(lambda job: save_image(*job), [job for entry in entries for job in entry[1:]], 6)
    gamelist = ET.Element("gameList")
    gamelist.extend(element("game", entry[0]) for entry in entries)
    put(root / "gamelist.xml", xml(gamelist))
    if playlist:
        put(ROOT / "retroarch" / "playlists" / f"{database}.lpl",
            json.dumps({"version": "1.5", "items": playlist}, indent=2))
    if len(entries) < count:
        print(f"games: {folder} has {len(entries)} of {count}")


def games():
    known = launchbox()
    in_parallel(lambda system: build_system(system, known), SYSTEMS, 4)
    # No metadata at all: titles come from file names, covers are placeholders.
    snes = ROOT / "games" / "snes"
    put(snes / "Unknown Homebrew, The - No Metadata Here (World) (Rev 1).sfc")
    put(snes / "A Game With an Extremely Long Name That Goes On and On - The Subtitle Is Not "
               "Short Either, and It Still Has to Fit on a Card (Europe) (En,Fr,De,Es,It).sfc")
    put(ROOT / "games" / "arcade" / "zzunknown.zip")


# --- Video -----------------------------------------------------------------

MOVIES = 400
SHOWS = [
    "Game of Thrones", "Breaking Bad", "Better Call Saul", "Firefly", "The Wire", "The Sopranos",
    "Stranger Things", "The Office", "Friends", "Seinfeld", "Chernobyl", "Band of Brothers",
    "True Detective", "Fargo", "Westworld", "The Expanse", "Black Mirror", "Sherlock",
    "Doctor Who", "The X-Files", "Twin Peaks", "Lost", "Dark", "Money Heist", "Squid Game",
    "Attack on Titan", "Death Note", "Cowboy Bebop", "Fullmetal Alchemist: Brotherhood",
    "Neon Genesis Evangelion", "Avatar: The Last Airbender", "Arcane", "Rick and Morty",
    "BoJack Horseman", "The Mandalorian", "Severance", "Succession", "The Last of Us",
    "Battlestar Galactica", "Star Trek: The Next Generation", "Planet Earth", "Mr. Robot",
]
# Enough for long lists, without a show taking over the library.
SEASONS = 4


def movies():
    rows = []
    source = ("https://datasets-server.huggingface.co/rows?dataset=ada-datadruids/"
              "full_tmdb_movies_dataset&config=default&split=train")
    offset = 0
    while len(rows) < MOVIES and offset < 1000:
        page = fetch_json(f"{source}&offset={offset}&length=100") or {"rows": []}
        needed = ("title", "overview", "genres", "production_companies", "release_date",
                  "poster_path", "backdrop_path")
        rows += [r["row"] for r in page["rows"]
                 if not r["row"]["adult"] and all(r["row"][key] for key in needed)]
        offset += 100

    def build(row):
        year = row["release_date"][:4]
        name = f"{safe(row['title'])} ({year})"
        folder = ROOT / "video" / "Movies" / name
        put(folder / f"{name}.mkv")
        put(folder / f"{name}.nfo", xml(element("movie", [
            ("title", row["title"]),
            ("originaltitle", row["original_title"]),
            ("year", year),
            ("premiered", row["release_date"]),
            ("plot", row["overview"]),
            ("tagline", row["tagline"]),
            ("runtime", row["runtime"]),
            ("genre", row["genres"].split(", ")),
            ("studio", row["production_companies"].split(", ")),
            ("rating", row["vote_average"]),
            ("votes", row["vote_count"]),
        ])))
        images = "https://image.tmdb.org/t/p"
        save_image([f"{images}/w500{row['poster_path']}"], folder / "poster.jpg", COVER)
        save_image([f"{images}/w1280{row['backdrop_path']}"], folder / "fanart.jpg", BACKDROP)

    in_parallel(build, rows[:MOVIES], 10)
    # Named only by the file, as a download would be.
    put(ROOT / "video" / "Movies" / "Some.Unknown.Movie.2019.1080p.BluRay.x264.mkv")
    put(ROOT / "video" / "Movies" / "Home video without a year.mp4")


def show(title):
    found = fetch_json(f"https://api.tvmaze.com/singlesearch/shows?q={quote(title)}")
    if not found:
        return print(f"video: no show {title}")
    about = fetch_json(f"https://api.tvmaze.com/shows/{found['id']}?embed[]=episodes&embed[]=images")
    if not about:
        return print(f"video: nothing about {title}")
    year = (about["premiered"] or "")[:4]
    station = (about["network"] or about["webChannel"] or {}).get("name")
    genres = about["genres"] or [about["type"]]
    name = f"{safe(about['name'])} ({year})"
    folder = ROOT / "video" / "Shows" / name
    put(folder / "tvshow.nfo", xml(element("tvshow", [
        ("title", about["name"]),
        ("year", year),
        ("plot", plain(about["summary"])),
        ("genre", genres),
        ("studio", station),
        ("rating", (about["rating"] or {}).get("average")),
    ])))
    poster = (about["image"] or {}).get("original")
    images = about["_embedded"]["images"]
    wide = [i["resolutions"]["original"]["url"] for i in images if i["type"] == "background"]
    save_image([poster], folder / "poster.jpg", COVER)
    save_image(wide[:3], folder / "fanart.jpg", BACKDROP)
    for episode in about["_embedded"]["episodes"]:
        season, number = episode["season"], episode["number"]
        if not number or season > SEASONS:
            continue
        file = f"{safe(about['name'])} S{season:02}E{number:02} {safe(episode['name'])}"
        path = folder / f"Season {season:02}" / f"{file}.mkv"
        put(path)
        put(path.with_name(f"{file}.nfo"), xml(element("episodedetails", [
            ("title", episode["name"]),
            ("showtitle", about["name"]),
            ("season", season),
            ("episode", number),
            ("aired", episode["airdate"]),
            ("plot", plain(episode["summary"])),
            ("genre", genres),
            ("studio", station),
            ("rating", (episode["rating"] or {}).get("average")),
        ])))


def video():
    with ThreadPoolExecutor(2) as pool:
        for job in [pool.submit(movies), pool.submit(in_parallel, show, SHOWS, 6)]:
            job.result()
    for number in (1, 2, 3):
        put(ROOT / "video" / "Shows" / "Unknown Show" / f"Unknown.Show.S01E0{number}.720p.mkv")


# --- Music -----------------------------------------------------------------

ALBUMS = [
    ("Pink Floyd", "The Dark Side of the Moon"), ("Pink Floyd", "The Wall"),
    ("Pink Floyd", "Wish You Were Here"), ("The Beatles", "Abbey Road"),
    ("The Beatles", "Revolver"), ("The Beatles", "The Beatles"), ("Queen", "A Night at the Opera"),
    ("Led Zeppelin", "Led Zeppelin IV"), ("Fleetwood Mac", "Rumours"),
    ("David Bowie", "The Rise and Fall of Ziggy Stardust and the Spiders From Mars"),
    ("Michael Jackson", "Thriller"), ("Michael Jackson", "Bad"), ("Prince", "Purple Rain"),
    ("Nirvana", "Nevermind"), ("Radiohead", "OK Computer"), ("Radiohead", "Kid A"),
    ("Radiohead", "In Rainbows"), ("Daft Punk", "Discovery"), ("Daft Punk", "Homework"),
    ("Daft Punk", "Random Access Memories"), ("Massive Attack", "Mezzanine"),
    ("Portishead", "Dummy"), ("Björk", "Homogenic"), ("Sigur Rós", "Ágætis byrjun"),
    ("Miles Davis", "Kind of Blue"), ("John Coltrane", "A Love Supreme"),
    ("The Dave Brubeck Quartet", "Time Out"), ("Nina Simone", "Pastel Blues"),
    ("Bob Marley & The Wailers", "Exodus"), ("Bob Dylan", "Highway 61 Revisited"),
    ("The Clash", "London Calling"), ("Joy Division", "Unknown Pleasures"),
    ("The Cure", "Disintegration"), ("Depeche Mode", "Violator"), ("U2", "The Joshua Tree"),
    ("Metallica", "Master of Puppets"), ("Metallica", "Metallica"), ("Iron Maiden", "Powerslave"),
    ("AC/DC", "Back in Black"), ("Guns N’ Roses", "Appetite for Destruction"),
    ("Nas", "Illmatic"), ("Dr. Dre", "2001"), ("Kendrick Lamar", "good kid, m.A.A.d city"),
    ("Kendrick Lamar", "To Pimp a Butterfly"), ("Kendrick Lamar", "DAMN."),
    ("Kanye West", "My Beautiful Dark Twisted Fantasy"), ("OutKast", "Stankonia"),
    ("Lauryn Hill", "The Miseducation of Lauryn Hill"), ("Frank Ocean", "Blonde"),
    ("Amy Winehouse", "Back to Black"), ("Adele", "21"), ("Adele", "25"),
    ("Taylor Swift", "1989"), ("Taylor Swift", "folklore"), ("Beyoncé", "Lemonade"),
    ("Billie Eilish", "WHEN WE ALL FALL ASLEEP, WHERE DO WE GO?"), ("Lorde", "Melodrama"),
    ("Lana Del Rey", "Norman Fucking Rockwell!"), ("Arctic Monkeys", "AM"),
    ("Tame Impala", "Currents"), ("Arcade Fire", "Funeral"), ("The Strokes", "Is This It"),
    ("Gorillaz", "Demon Days"), ("Coldplay", "Parachutes"), ("Linkin Park", "Hybrid Theory"),
    ("Red Hot Chili Peppers", "Californication"),
    ("The Smashing Pumpkins", "Mellon Collie and the Infinite Sadness"),
    ("Pearl Jam", "Ten"), ("Rage Against the Machine", "Rage Against the Machine"),
    ("Tool", "Lateralus"), ("Kraftwerk", "Trans-Europe Express"), ("Aphex Twin", "Drukqs"),
    ("Boards of Canada", "Music Has the Right to Children"), ("Burial", "Untrue"),
    ("ABBA", "Arrival"), ("Stevie Wonder", "Songs in the Key of Life"),
    ("Marvin Gaye", "What’s Going On"), ("Buena Vista Social Club", "Buena Vista Social Club"),
    ("宇多田ヒカル", "First Love"), ("椎名林檎", "勝訴ストリップ"), ("BTS", "MAP OF THE SOUL : 7"),
    ("Sơn Tùng M‐TP", "m-tp M-TP"), ("Various Artists", "Pulp Fiction: Music From the Motion Picture"),
    ("Hans Zimmer", "Interstellar"), ("Howard Shore", "The Fellowship of the Ring"),
]


def id3(frames):
    """An ID3v2.4 tag holding `frames`."""
    sized = lambda n: bytes((n >> shift) & 0x7F for shift in (21, 14, 7, 0))
    body = b""
    for name, text in frames:
        if text:
            data = b"\x03" + str(text).encode()
            body += name.encode() + sized(len(data)) + b"\0\0" + data
    return b"ID3\x04\0\0" + sized(len(body)) + body


# MPEG-1 layer III frames, 128 kbit/s at 44.1 kHz, of silence: 26 ms each. A tag
# with no audio after it is not a file any reader accepts.
SILENCE = (b"\xff\xfb\x90\xc4" + bytes(413)) * 4


def credited(credits):
    return "".join(credit["name"] + credit.get("joinphrase", "") for credit in credits)


def album(wanted):
    artist, title = wanted
    service = "https://musicbrainz.org/ws/2"
    query = f'release:"{title}" AND artist:"{artist}" AND status:official'
    found = fetch_json(f"{service}/release?query={quote(query)}&fmt=json&limit=25") or {}

    def rank(release):
        group = release["release-group"]
        exact = matching_title(group.get("title", "")) == matching_title(title)
        # A reissue with bonus discs has more tracks than the album.
        plain_album = group.get("primary-type") == "Album"
        return not exact, not plain_album, release.get("date") or "9999", release["id"]

    releases = [release for release in found.get("releases", []) if release["score"] >= 70]
    if not releases:
        return print(f"music: no album {artist} - {title}")
    release = min(releases, key=rank)
    include = "recordings+artist-credits+release-groups+genres"
    about = fetch_json(f"{service}/release/{release['id']}?inc={include}&fmt=json")
    if not about:
        return print(f"music: nothing about {artist} - {title}")

    group = about["release-group"]
    genres = [g for source in (group, about, about["artist-credit"][0]["artist"])
              for g in sorted(source.get("genres", []), key=lambda g: -g["count"])]
    genre = genres[0]["name"].title() if genres else None
    year = (group.get("first-release-date") or about.get("date") or "")[:4]
    album_artist = credited(about["artist-credit"])
    folder = ROOT / "music" / safe(album_artist) / safe(group["title"])
    discs = [medium for medium in about["media"] if medium.get("tracks")]
    for disc, medium in enumerate(discs, 1):
        for track in medium["tracks"]:
            number = track["position"]
            prefix = f"{disc}{number:02}" if len(discs) > 1 else f"{number:02}"
            tags = id3([
                ("TIT2", track["title"]),
                ("TPE1", credited(track["artist-credit"])),
                ("TPE2", album_artist),
                ("TALB", group["title"]),
                ("TPOS", f"{disc}/{len(discs)}"),
                ("TRCK", f"{number}/{len(medium['tracks'])}"),
                ("TDRC", year),
                ("TCON", genre),
            ])
            put(folder / f"{prefix} - {safe(track['title'])}.mp3", tags + SILENCE)
    archive = "https://coverartarchive.org"
    save_image([f"{archive}/release-group/{group['id']}/front-500",
                f"{archive}/release/{about['id']}/front-500"], folder / "cover.jpg", "600x600")


def matching_title(title):
    return "".join(c for c in title.casefold() if c.isalnum())


def music():
    in_parallel(album, ALBUMS, 3)
    # Untagged: artist, album and number come from the path.
    for number, title in enumerate(["First Track", "Second Track", "Third Track"], 1):
        path = ROOT / "music" / "Unknown Artist" / "Untagged Album" / f"0{number} - {title}.mp3"
        put(path, SILENCE)


# --- Comics ----------------------------------------------------------------

# Title, as MangaDex has it, and its publisher in Japan or Korea.
MANGA = [
    ("One Piece", "Shueisha"), ("Naruto", "Shueisha"), ("Bleach", "Shueisha"),
    ("Dragon Ball", "Shueisha"), ("Death Note", "Shueisha"), ("Slam Dunk", "Shueisha"),
    ("Hunter x Hunter", "Shueisha"), ("Jujutsu Kaisen", "Shueisha"),
    ("Demon Slayer: Kimetsu no Yaiba", "Shueisha"), ("My Hero Academia", "Shueisha"),
    ("Spy x Family", "Shueisha"), ("One-Punch Man", "Shueisha"), ("Haikyuu!!", "Shueisha"),
    ("Dr. Stone", "Shueisha"), ("Attack on Titan", "Kodansha"), ("Vinland Saga", "Kodansha"),
    ("Akira", "Kodansha"), ("Fairy Tail", "Kodansha"), ("Blue Lock", "Kodansha"),
    ("Vagabond", "Kodansha"), ("Yotsuba&!", "ASCII Media Works"),
    ("Fullmetal Alchemist", "Square Enix"), ("Frieren: Beyond Journey's End", "Shogakukan"),
    ("Monster", "Shogakukan"), ("20th Century Boys", "Shogakukan"),
    ("Detective Conan", "Shogakukan"), ("Delicious in Dungeon", "Enterbrain"),
    ("Solo Leveling", "D&C Media"),
]
VOLUMES = 12

# Series, writer, publisher, genre and the article about it on Wikipedia.
WESTERN = [
    ("Saga", "Brian K. Vaughan", "Image Comics", "Science Fiction, Fantasy", "Saga (comics)"),
    ("The Walking Dead", "Robert Kirkman", "Image Comics", "Horror",
     "The Walking Dead (comic book)"),
    ("Invincible", "Robert Kirkman", "Image Comics", "Superhero", "Invincible (comics)"),
    ("Paper Girls", "Brian K. Vaughan", "Image Comics", "Science Fiction, Mystery", "Paper Girls"),
    ("Monstress", "Marjorie Liu", "Image Comics", "Fantasy, Steampunk", "Monstress (comics)"),
    ("Descender", "Jeff Lemire", "Image Comics", "Science Fiction", "Descender (comics)"),
    ("Chew", "John Layman", "Image Comics", "Comedy, Crime", "Chew (comics)"),
    ("The Wicked + The Divine", "Kieron Gillen", "Image Comics", "Fantasy",
     "The Wicked + The Divine"),
    ("Y: The Last Man", "Brian K. Vaughan", "Vertigo", "Science Fiction", "Y: The Last Man"),
    ("Preacher", "Garth Ennis", "Vertigo", "Horror, Western", "Preacher (comics)"),
    ("Fables", "Bill Willingham", "Vertigo", "Fantasy", "Fables (comics)"),
    ("Transmetropolitan", "Warren Ellis", "Vertigo", "Cyberpunk", "Transmetropolitan"),
    ("Batman", "Scott Snyder", "DC Comics", "Superhero", "Batman"),
    ("Nightwing", "Kyle Higgins", "DC Comics", "Superhero", "Nightwing"),
    ("Locke & Key", "Joe Hill", "IDW Publishing", "Horror", "Locke & Key"),
    ("Hellboy", "Mike Mignola", "Dark Horse Comics", "Horror, Superhero", "Hellboy"),
    ("Black Hammer", "Jeff Lemire", "Dark Horse Comics", "Superhero", "Black Hammer (comics)"),
    ("Ultimate Spider-Man", "Brian Michael Bendis", "Marvel Comics", "Superhero",
     "Ultimate Spider-Man"),
    ("Hawkeye", "Matt Fraction", "Marvel Comics", "Superhero", "Hawkeye (Clint Barton)"),
]
NUMBERS = ("one two three four five six seven eight nine ten eleven twelve").split()


def comic(path, fields):
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("ComicInfo.xml", xml(element("ComicInfo", fields)))


def manga(wanted):
    title, publisher = wanted
    service = "https://api.mangadex.org"
    ratings = "contentRating[]=safe&contentRating[]=suggestive"
    found = fetch_json(f"{service}/manga?title={quote(title)}&limit=25&{ratings}"
                       "&includes[]=author&order[followedCount]=desc") or {"data": []}

    def titles(entry):
        about = entry["attributes"]
        return [name for names in [about["title"], *about["altTitles"]] for name in names.values()]

    exact = [entry for entry in found["data"]
             if matching_title(title) in map(matching_title, titles(entry))]
    if not exact:
        return print(f"comics: no manga {title}")
    entry = exact[0]
    about = entry["attributes"]
    author = next((r["attributes"]["name"] for r in entry["relationships"]
                   if r["type"] == "author" and r.get("attributes")), None)
    tags = [t["attributes"] for t in about["tags"]]
    genres = [t["name"]["en"] for t in tags if t["group"] == "genre"]
    covers = fetch_json(f"{service}/cover?manga[]={entry['id']}&limit=100&order[volume]=asc")
    volumes = {}
    for cover in (covers or {"data": []})["data"]:
        cover = cover["attributes"]
        volume = cover["volume"]
        if volume and volume.isdigit() and int(volume) > 0:
            # The first printing's, where there are translated ones too.
            if int(volume) not in volumes or cover["locale"] in ("ja", "ko"):
                volumes[int(volume)] = cover["fileName"]
    if not volumes:
        return print(f"comics: no volumes of {title}")
    folder = ROOT / "comics" / "Manga" / safe(title)
    for volume in sorted(volumes)[:VOLUMES]:
        path = folder / f"{safe(title)} v{volume:02}.cbz"
        comic(path, [
            ("Title", f"{title}, Volume {volume}"),
            ("Series", title),
            ("Number", volume),
            ("Volume", volume),
            ("Summary", plain(about["description"].get("en"))),
            ("Year", about["year"]),
            ("Writer", author),
            ("Publisher", publisher),
            ("Genre", ", ".join(genres)),
            ("Manga", "YesAndRightToLeft"),
        ])
        image = f"https://uploads.mangadex.org/covers/{entry['id']}/{volumes[volume]}.512.jpg"
        save_image([image], path.with_suffix(".jpg"), COVER)


def western(wanted):
    title, writer, publisher, genre, article = wanted
    service = "https://openlibrary.org"
    fields = "key,title,subtitle,first_publish_year,cover_i"
    found = fetch_json(f"{service}/search.json?title={quote(title)}&author={quote(writer)}"
                       f"&limit=100&fields={fields}") or {"docs": []}
    summary = fetch_json(
        f"https://en.wikipedia.org/api/rest_v1/page/summary/{quote(article.replace(' ', '_'), safe='')}"
    ) or {}

    # `Saga, Vol. 1`, with a subtitle, or `Saga` with the subtitle `Volume One`.
    volumes = {}
    spelled = re.escape(title.lower()).replace(":", ":?")
    numbered = re.compile(rf"{spelled}[\s,:]*vol(?:ume|\.)?\s*(\d+|{'|'.join(NUMBERS)})\b[\s:]*(.*)")
    for book in found["docs"]:
        full = f"{book['title']} {book.get('subtitle') or ''}"
        parts = numbered.fullmatch(full.lower().strip())
        if parts and book.get("cover_i") and book.get("first_publish_year"):
            word = parts[1]
            number = int(word) if word.isdigit() else NUMBERS.index(word) + 1
            name = full.strip()[parts.start(2):].strip() if parts[2] else ""
            volumes.setdefault(number, (book, name))
    if not volumes:
        return print(f"comics: no volumes of {title}")

    folder = ROOT / "comics" / "Comics" / safe(title)
    for number in sorted(volumes)[:VOLUMES]:
        book, name = volumes[number]
        about = (fetch_json(f"{service}{book['key']}.json") or {}).get("description") or ""
        about = plain(about["value"] if isinstance(about, dict) else about)
        year = book["first_publish_year"]
        path = folder / f"{safe(title)} v{number:02} ({year}).cbz"
        comic(path, [
            ("Title", name or f"{title}, Volume {number}"),
            ("Series", title),
            ("Number", number),
            ("Volume", number),
            # Some are in the language of a translation.
            ("Summary", about if " the " in about else summary.get("extract")),
            ("Year", year),
            ("Writer", writer),
            ("Publisher", publisher),
            ("Genre", genre),
        ])
        image = f"https://covers.openlibrary.org/b/id/{book['cover_i']}-L.jpg"
        save_image([image], path.with_suffix(".jpg"), COVER)


def comics():
    with ThreadPoolExecutor(2) as pool:
        for job in [pool.submit(in_parallel, manga, MANGA, 6),
                    pool.submit(in_parallel, western, WESTERN, 6)]:
            job.result()
    comic(ROOT / "comics" / "Unknown Comic #001 (2012).cbz", [])
    comic(ROOT / "comics" / "A one-shot without a number.cbz", [])


# --- The profile Hub runs with ---------------------------------------------

RUN = """#!/bin/sh
# Runs Hub on the sample library, with settings of its own.
here=$(cd "$(dirname "$0")" && pwd)
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
# A home where the sample is in the usual places, which is where Hub looks for content.
export HOME="$here/home" CREDENZA_DATA_DIR="$here/data"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
cd "$here/.." && exec cargo run -p hub-desktop "$@"
"""


def profile():
    """Links the sample to where Hub looks for content without any settings."""
    home = ROOT / "home"
    links = {"ROMs": "games", "Videos": "video", "Music": "music", "Comics": "comics"}
    links |= {f".config/retroarch/{k}": f"retroarch/{k}" for k in ("playlists", "thumbnails")}
    for name, target in links.items():
        link = home / name
        link.parent.mkdir(parents=True, exist_ok=True)
        (ROOT / target).mkdir(parents=True, exist_ok=True)
        if not link.is_symlink():
            link.symlink_to(ROOT / target)
    (ROOT / "data").mkdir(exist_ok=True)
    put(ROOT / "run.sh", RUN)
    (ROOT / "run.sh").chmod(0o755)


KINDS = {"games": games, "video": video, "music": music, "comics": comics}


def main():
    chosen = sys.argv[1:] or list(KINDS)
    if unknown := [kind for kind in chosen if kind not in KINDS]:
        sys.exit(f"unknown: {', '.join(unknown)}; expected {', '.join(KINDS)}")
    if not shutil.which("magick"):
        sys.exit("this needs ImageMagick (magick)")
    DOWNLOADS.mkdir(parents=True, exist_ok=True)
    profile()
    in_parallel(lambda kind: KINDS[kind](), chosen, len(KINDS))
    for kind in chosen:
        files = [file for file in (ROOT / kind).rglob("*") if file.is_file()]
        images = sum(file.suffix in (".jpg", ".png") for file in files)
        size = sum(file.stat().st_size for file in files) / 1e6
        print(f"{kind}: {len(files)} files, {images} of them images, {size:.0f} MB")


if __name__ == "__main__":
    main()
