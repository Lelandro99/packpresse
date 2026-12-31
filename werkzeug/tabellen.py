"""Erzeugt die Umwandlungstabellen in src/tabellen/ aus Dateilisten der Spielversionen.

Aufruf: python werkzeug/tabellen.py <Referenzordner>

Der Referenzordner enthält nur Listen und Beschreibungen, keine Bilder:
  baum/<Version>.txt   Zeilen "Prüfsumme Größe Pfad" aller Dateien unter assets/
  slicer/*.java        Zuschnittlisten aus https://github.com/Mojang/slicer (MIT)
  tex13.json           Umbenennungen der Texturen von 1.12 nach 1.13
Gleiche Prüfsumme unter neuem Namen heißt: Mojang hat die Datei nur umbenannt.
"""
import collections
import difflib
import json
import pathlib
import re
import sys

from von_hand import AB, AUSNAHMEN, GETEILT, HAND, META, NICHT_KOPIEREN, ZUSCHNITT

STUFEN = ["1.8.9", "1.10.2", "1.11.2", "1.12.2", "1.13.2", "1.14.4", "1.15.2", "1.16.1", "1.16.5", "1.17.1", "1.18.2",
          "1.19.2", "1.19.3", "1.19.4", "1.20.1", "1.20.2", "1.20.4", "1.20.6", "1.21.1", "1.21.3", "1.21.4", "1.21.5",
          "1.21.6", "1.21.8", "1.21.10", "1.21.11", "26.1.2", "26.2", "26.3", "26.4.1"]
REF = pathlib.Path(sys.argv[1])
ZIEL = pathlib.Path(__file__).resolve().parent.parent / "src" / "tabellen"
MC = "assets/minecraft/"


def liste(version):
    dateien = {}
    for zeile in (REF / "baum" / f"{version}.txt").read_text(encoding="utf8").splitlines()[1:]:
        summe, _, pfad = zeile.split(" ", 2)
        dateien[pfad] = summe
    return dateien


BAUM = [liste(v) for v in STUFEN]


def auszug(stufe, ordner, endung):
    return {p[len(ordner):-len(endung)]: s for p, s in BAUM[stufe].items() if p.startswith(ordner) and p.endswith(endung)}


TEX = [auszug(i, MC + "textures/", ".png") for i in range(len(STUFEN))]


def aehnlich(a, b):
    return difflib.SequenceMatcher(None, a, b).ratio()


def texturen():
    t13 = json.loads((REF / "tex13.json").read_text(encoding="utf8"))
    aus = []
    for i in range(len(STUFEN) - 1):
        alt, neu = TEX[i], TEX[i + 1]
        hand = HAND.get(i, "").split("\n")
        paare, kopien = {}, {}
        for zeile in hand:
            teile = zeile.split()
            if not teile:
                continue
            if teile[0] == "+":
                kopien[teile[2]] = teile[1]
            else:
                paare[teile[0]] = teile[1]
        weg = [p for p in alt if p not in neu and p not in paare and p not in AUSNAHMEN]
        frei = {p for p in neu if p not in alt and p not in paare.values() and p not in kopien}
        if i == 3:
            for p in list(weg):
                if p in t13 and t13[p] in frei:
                    paare[p] = t13[p]
            frei -= set(paare.values())
        nach_summe = collections.defaultdict(list)
        for p in frei:
            nach_summe[neu[p]].append(p)
        kandidaten = sorted(((-aehnlich(a, n), a, n) for a in weg if a not in paare for n in nach_summe.get(alt[a], [])))
        for _, a, n in kandidaten:
            if a not in paare and n in frei:
                paare[a] = n
                frei.discard(n)
        # Neue Datei mit dem Inhalt einer anderen: im Spiel sieht beides gleich aus, also im Pack auch.
        quelle = collections.defaultdict(list)
        for p, s in alt.items():
            quelle[s].append(p)
        for n in sorted(frei):
            herkunft = [p for p in quelle.get(neu[n], []) if p not in NICHT_KOPIEREN]
            if herkunft and n not in NICHT_KOPIEREN:
                kopien[n] = max(herkunft, key=lambda p: (aehnlich(p, n), p))
        for a, n in paare.items():
            assert n in neu, (STUFEN[i], a, n)
            assert a in alt, (STUFEN[i], a, n)
        for n, a in kopien.items():
            assert n in neu and a in alt, (STUFEN[i], a, n)
        if paare or kopien:
            aus.append(f"@{i}")
            aus += [f"{a} {n}" for a, n in sorted(paare.items())]
            aus += [f"+ {a} {n}" for n, a in sorted(kopien.items())]
    return aus


# --- Zuschnittlisten: die Java-Ausdrücke werden mit gleichnamigen Python-Funktionen ausgewertet. ---

def kurz(pfad):
    pfad = pfad.removeprefix("assets/").removesuffix(".png")
    raum, rest = pfad.split("/textures/", 1)
    return rest if raum == "minecraft" else f"{raum}:{rest}"


class Teil:
    def __init__(self, ziel, box):
        self.ziel, self.box, self.zusatz = kurz(ziel), box, []

    def metadata(self, text):
        self.zusatz.append("meta=" + json.dumps(json.loads(text), separators=(",", ":")))
        return self

    def apply(self, was):
        self.zusatz.append(was)
        return self


def Box(*werte):
    return werte


def L(*werte):
    return list(werte)


def TransformedBox(box, wandel, dx, dy):
    ops = {"mirrorVertically": "v", "mirrorHorizontally": "h", "rotate90": "1", "rotate180": "2", "rotate270": "3"}
    return "|" + " ".join(map(str, box)) + f" {dx} {dy} " + ("".join(ops[w] for w in wandel) or "-")


def MultipartOutputFile(ziel, breite, hoehe, *teile):
    return [f">{kurz(ziel)} {breite} {hoehe}", *teile]


def eingabe(pfad, *teile):
    return kurz(pfad), teile


def umgebung():
    knopf = '{"gui":{"scaling":{"type":"nine_slice","width":200,"height":20,"border":{"left":20,"top":4,"right":20,"bottom":4}}}}'
    reiter = '{"gui":{"scaling":{"type":"nine_slice","width":130,"height":24,"border":{"left":2,"top":2,"right":2,"bottom":0}}}}'
    gui = lambda raum, name: f"assets/{raum}/textures/gui/{name}.png"
    ganz = (0, 0, 1, 1, 1, 1)
    fest = lambda box, x, y, w, h: tuple(b * f for b, f in zip(box, (w, h, w, h))) + (256, 256)

    def raster(ordner, w, h, xo=0, yo=0):
        def f(name, x, y, *rest):
            if len(rest) == 4:
                return Teil(f"assets/minecraft/textures/{ordner}/{name}.png",
                            (w * x + rest[0], h * y + rest[1], w * rest[2], h * rest[3], 256, 256))
            b, t = rest or (1, 1)
            return Teil(f"assets/minecraft/textures/{ordner}/{name}.png", (w * x + xo, h * y + yo, w * b, h * t, 256, 256))
        return f

    def clip(name, *rest):
        ziel, box = rest if len(rest) == 2 else (name, rest[0])
        return kurz(gui("minecraft", name)), (Teil(gui("minecraft", ziel), box).apply("clip"),)

    bewege = lambda a, b: (kurz(a), (Teil(b, ganz),))
    return dict(
        Box=Box, L=L, TransformedBox=TransformedBox, MultipartOutputFile=MultipartOutputFile, SimpleOutputFile=Teil,
        input=eingabe, painting=raster("painting", 16, 16), effect=raster("mob_effect", 18, 18, 0, 198),
        particle=raster("particle", 8, 8),
        explosion=lambda n, x, y: Teil(f"assets/minecraft/textures/particle/{n}.png", (32 * x, 32 * y, 32, 32, 128, 128)),
        sweep=lambda i, x, y: Teil(f"assets/minecraft/textures/particle/sweep_{i}.png",
                                   (32 * x, 16 * y, 32, 16, 128, 32)).apply("quad"),
        b256=lambda *b: (*b, 256, 256), b128=lambda *b: (*b, 128, 128),
        mapDecoration=lambda n, i: Teil(f"assets/minecraft/textures/map/decorations/{n}.png",
                                        (i % 16 * 8, i // 16 * 8, 8, 8, 128, 128)),
        STANDARD_CONTAINER_BOX=(0, 0, 176, 166, 256, 256), BUTTON_WIDGET_METADATA=knopf, TAB_WIDGET_METADATA=reiter,
        clip=clip, move=bewege, copy=lambda n: bewege(gui("minecraft", n), gui("minecraft", n)),
        moveRealmsToMinecraft=lambda n: bewege(gui("realms", n), gui("minecraft", n)),
        flipFrameAxis=lambda n: f"streifen={n}",
        spriteExtender=lambda *w: "rand=" + ",".join(map(str, w)),
    )


def zuschnitt():
    aus = []
    for datei, stufe in (("1.14", 4), ("1.20.2", 14), ("1.20.5", 16), ("26.2", 26)):
        java = (REF / "slicer" / f"{datei}.java").read_text(encoding="utf8")
        welt = umgebung()
        python = lambda s: re.sub(r"TransformedBox::(\w+)", r"'\1'", re.sub(r"//.*", "", s)).replace("new ", "").replace("List.of(", "L(")
        if datei == "26.2":
            muster = r"private static InputFile (make\w+)\((?:final String (\w+))?\) \{\s*return (.*?);\s*\n    \}"
            for name, wert, rumpf in re.findall(muster, java, re.S):
                exec(f"def {name}({wert}): return ({python(rumpf)})", welt)
        ausdruck = re.search(r"INPUTS = (List\.of\(.*?\n    \));", java, re.S)[1]
        aus.append(f"@{stufe}")
        bekannt = set(auszug(stufe, MC + "textures/", ".png"))
        for quelle, teile in eval(python(ausdruck), welt):
            if ":" not in quelle and quelle not in bekannt:
                continue  # gab es nur in Vorabversionen
            teile = [t for t in teile if (t[0][1:].split()[0] if isinstance(t, list) else t.ziel) not in GETEILT]
            aus.append("<" + quelle)
            for t in teile:
                if isinstance(t, list):
                    aus += t
                else:
                    ab = next((v for k, v in AB.items() if re.fullmatch(k, t.ziel)), None)
                    zusatz = t.zusatz + ([f"ab={ab}"] if ab else [])
                    if t.ziel in META:
                        zusatz.append("meta=" + META[t.ziel])
                    aus.append(" ".join([t.ziel, *map(str, t.box), *zusatz]))
    for stufe, text in ZUSCHNITT.items():
        aus += [f"@{stufe}", *text.strip().split("\n")]
    return aus


def namen():
    """Welche Namen kennt das Spiel in welchen Stufen? Eine Zeile je Ordner und Stufenbereich."""
    aus = []
    for kennung, ordner, endung in (("T", MC + "textures/", ".png"), ("B", MC + "models/block/", ".json"),
                                    ("I", MC + "models/item/", ".json"), ("S", MC + "blockstates/", ".json"),
                                    ("J", MC + "items/", ".json")):
        stufen = collections.defaultdict(list)
        for i in range(len(STUFEN)):
            for p in auszug(i, ordner, endung):
                stufen[p].append(i)
        gruppen = collections.defaultdict(list)
        for p, l in stufen.items():
            bereiche = []
            for i in l:
                if bereiche and bereiche[-1][1] == i - 1:
                    bereiche[-1][1] = i
                else:
                    bereiche.append([i, i])
            vorn, _, name = p.rpartition("/")
            gruppen[vorn, ",".join(f"{a}-{b}" for a, b in bereiche)].append(name)
        for (vorn, bereich), l in sorted(gruppen.items()):
            aus.append(f"{kennung} {vorn or '.'} {bereich} {' '.join(sorted(l))}")
    return aus


def schreiben(name, zeilen):
    text = "\n".join(zeilen) + "\n"
    (ZIEL / name).write_text(text, encoding="utf8", newline="\n")
    print(f"{name}: {len(zeilen)} Zeilen, {len(text) // 1024} KB")


if __name__ == "__main__":
    ZIEL.mkdir(parents=True, exist_ok=True)
    schreiben("texturen.txt", texturen())
    schreiben("zuschnitt.txt", zuschnitt())
    schreiben("namen.txt", namen())
