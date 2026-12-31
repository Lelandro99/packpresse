"""Erzeugt die Tabellen für Modelle, Blockzustände und Gegenstände in src/tabellen/.

Aufruf: python werkzeug/modelle.py <Referenzordner>

Zusätzlich zu den Listen aus tabellen.py braucht es die JSON-Beschreibungen aller Versionen:
  alle/<Version>-roh.json                     bis 1.16.5: {"models/block/stone": "<JSON-Text>", ...}
  alle/<Version>-{blockstates,models_block,models_item,items}.json   danach: {"stone": {...}, ...}
Zwei Modelle gelten als dasselbe, wenn sie nach dem Umbenennen ihrer Verweise gleich sind.
"""
import collections
import difflib
import json
import re

from tabellen import REF, STUFEN, schreiben, texturen
from von_hand import MODELLE, MODELLE_NICHT, VERTAUSCHT, ZUSTAND


def laden(version):
    if (roh := REF / "alle" / f"{version}-roh.json").exists():
        return {k: json.loads(t) for k, t in json.loads(roh.read_text(encoding="utf8")).items()}
    aus = {}
    for datei, vorn in (("blockstates", "blockstates/"), ("models_block", "models/block/"), ("models_item", "models/item/")):
        teil = json.loads((REF / "alle" / f"{version}-{datei}.json").read_text(encoding="utf8"))
        aus |= {vorn + k: w for k, w in teil.items()}
    return aus


ALLE = [laden(v) for v in STUFEN]


def textur_paare():
    aus, i = collections.defaultdict(dict), None
    for zeile in texturen():
        if zeile[0] == "@":
            i = int(zeile[1:])
        elif not zeile.startswith("+"):
            alt, neu = zeile.split(" ")
            aus[i][alt] = neu
    return aus


TEX = textur_paare()


def textur(name, i):
    name = name.removeprefix("minecraft:")
    if name in TEX[i]:
        return TEX[i][name]
    return re.sub("^(block|item)s/", r"\1/", name) if i == 3 else name


def gestalt(modell, i=None, paare=None):
    """Vergleichbarer Text. Mit `i` werden die Verweise vorher auf die nächste Stufe umbenannt."""
    kurz = lambda p: (paare or {}).get(p.removeprefix("minecraft:"), p.removeprefix("minecraft:"))
    m = {k: w for k, w in json.loads(json.dumps(modell)).items() if k not in ("__comment", "credit", "gui_light")}
    if "parent" in m:
        m["parent"] = kurz(m["parent"])
    if "textures" in m:
        m["textures"] = {k: w if not isinstance(w, str) else textur(w, i) if i is not None else w.removeprefix("minecraft:")
                         for k, w in m["textures"].items()}
    for o in m.get("overrides", []):
        o["model"] = kurz(o["model"])
    return json.dumps(m, sort_keys=True)


def modellpaare(i):
    alt, neu = ({k[7:]: w for k, w in ALLE[j].items() if k.startswith("models/")} for j in (i, i + 1))
    paare = {}
    for zeile in MODELLE.get(i, "").strip().split("\n"):
        if zeile:
            a, n = zeile.split()
            if not a.startswith(("S:", "J:")):
                assert a in alt, (i, a)
                assert n in neu or n == "block/template_anvil", (i, n)  # Gibt es nur im Pack selbst.
            paare[a] = n
    tausch = VERTAUSCHT.get(i, [])
    weg = [k for k in alt if k not in paare and k not in MODELLE_NICHT and (k not in neu or k in tausch)]
    frei = {k for k in neu if (k not in alt or k in tausch) and k not in paare.values()}
    gefunden = True
    while gefunden:
        nach_gestalt = collections.defaultdict(list)
        for n in frei:
            nach_gestalt[gestalt(neu[n])].append(n)
        kandidaten = sorted((-difflib.SequenceMatcher(None, a, n).ratio(), a, n) for a in weg if a not in paare
                            for n in nach_gestalt.get(gestalt(alt[a], i, paare), []))
        gefunden = False
        for _, a, n in kandidaten:
            if a not in paare and n in frei:
                paare[a] = n
                frei.discard(n)
                gefunden = True
    return paare


def eigenschaften(zustand):
    """Welche Eigenschaften mit welchen Werten kommen vor? Dazu, ob die Datei aus Teilen besteht."""
    aus, teile = collections.defaultdict(set), "multipart" in zustand
    offen = [t.get("when", {}) for t in zustand.get("multipart", [])]
    while offen:
        for k, w in offen.pop().items():
            if k in ("OR", "AND"):
                offen += w
            else:
                aus[k] |= set(str(w).lower().lstrip("!").split("|"))
    for schluessel in zustand.get("variants", {}):
        for t in schluessel.split(","):
            if "=" in t:
                k, w = t.split("=")
                aus[k].add(w)
    return dict(aus), teile


def vertraeglich(a, b):
    (wa, ta), (wb, tb) = eigenschaften(a), eigenschaften(b)
    if set(wa) != set(wb):
        return False
    return all(wa[k] == wb[k] or ((ta or tb) and (wa[k] <= wb[k] or wb[k] <= wa[k])) for k in wa)


def modelle():
    aus = []
    regeln = {re.split(r"[\[ ]", z)[0] for z in ZUSTAND} | {re.split(r"[\[ ]", z.split(" ")[1])[0] for z in ZUSTAND}
    for i in range(len(STUFEN) - 1):
        zeilen = [f"{a} {n}" for a, n in sorted(modellpaare(i).items())]
        alt, neu = ({k[12:]: w for k, w in ALLE[j].items() if k.startswith("blockstates/")} for j in (i, i + 1))
        for name in sorted(set(alt) & set(neu)):
            geregelt = i == 3 and name in regeln or i == 6 and (name.endswith("_wall") or name == "redstone_ore")
            if not geregelt and not vertraeglich(alt[name], neu[name]):
                zeilen.append(f"S:{name} -")
        if zeilen:
            aus += [f"@{i}", *zeilen]
    return aus


def zustand():
    """Regeln für 1.12 <-> 1.13, dazu die vollständigen Schlüssel von 1.8 bis 1.12, denn damals durfte keiner fehlen."""
    aus = list(dict.fromkeys(ZUSTAND))
    alt, neu = ({k[12:] for k in ALLE[j] if k.startswith("blockstates/")} for j in (3, 4))
    for z in aus:
        a, n = z.split(" ")[:2]
        assert a.split("[")[0] in alt, z
        assert n.split("[")[0] in neu, z
    gruppen = collections.defaultdict(list)
    for name in sorted(alt):
        varianten = ALLE[3]["blockstates/" + name].get("variants")
        if varianten and list(varianten) != ["normal"]:
            gruppen["|".join(sorted(",".join(sorted(k.split(","))) for k in varianten))].append(name)
    for schluessel, namen in gruppen.items():
        werte = collections.defaultdict(list)
        for s in schluessel.split("|"):
            for t in s.split(","):
                k, _, w = t.partition("=")
                if w not in werte[k]:
                    werte[k].append(w)
        anzahl = 1
        for w in werte.values():
            anzahl *= len(w)
        if anzahl == len(schluessel.split("|")) and "" not in werte.values():
            kurz = "* " + ",".join(f"{k}={'/'.join(w)}" if w != [""] else k for k, w in werte.items())
        else:
            kurz = "= " + schluessel
        aus.append(f"{kurz} {' '.join(namen)}")
    return aus


def modellverweise(beschreibung):
    aus, offen = set(), [beschreibung]
    while offen:
        w = offen.pop()
        if isinstance(w, dict):
            for k, v in w.items():
                if k in ("model", "base") and isinstance(v, str):
                    aus.add(v.removeprefix("minecraft:"))
            offen += w.values()
        elif isinstance(w, list):
            offen += w
    return aus


def gegenstaende():
    """1.21.4: welche Gegenstände ihr gleichnamiges Modell nicht benutzen, eingefärbt sind oder wie ein Werkzeug gehalten werden."""
    items = json.loads((REF / "alle" / "1.21.4-items.json").read_text(encoding="utf8"))
    fremd, farben, werkzeug = [], collections.defaultdict(list), []
    for name, w in sorted(items.items()):
        m = w["model"]
        if f"item/{name}" not in modellverweise(m):
            fremd.append(name)
        offen = [m]
        while offen:
            x = offen.pop()
            if isinstance(x, dict):
                if x.get("tints"):
                    farben[json.dumps(x["tints"], separators=(",", ":"))].append(name)
                    break
                offen += x.values()
            elif isinstance(x, list):
                offen += x
    for name in sorted(items):
        if ALLE[18].get(f"models/item/{name}", {}).get("parent", "").endswith("item/handheld"):
            werkzeug.append(name)
    return ["fremd " + " ".join(fremd), "werkzeug " + " ".join(werkzeug),
            *(f"farbe {t} {' '.join(n)}" for t, n in sorted(farben.items()))]


if __name__ == "__main__":
    schreiben("modelle.txt", modelle())
    schreiben("zustand.txt", zustand())
    schreiben("gegenstaende.txt", gegenstaende())
