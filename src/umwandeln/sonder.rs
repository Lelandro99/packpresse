//! Einzelfälle, bei denen sich der Aufbau eines Bildes geändert hat und Umbenennen nicht reicht.

use super::flaeche::Dreh;
use super::tabellen::{Sorte, gegenstaende, kennt};
use super::verweise::{ordner, zerlegen};
use super::{
    Inhalt, Luecke, Spur, Stand, Wandel, schnitt, tabellen, texturpfad, verweise, zeichen,
};
use crate::bild::Bild;
use serde_json::Value;
use std::rc::Rc;

/// Rechteck in den Maßen des Originals: x, y, Breite, Höhe.
type Feld = (u32, u32, u32, u32);

/// Ein Bild, das in den Maßen des Originals angesprochen wird, egal wie fein es gezeichnet ist.
struct Blatt {
    bild: Bild,
    /// Breite des Originals.
    ganz: u32,
    /// Eine Maske für fehlende Teile: Gefülltes gilt als vorhanden.
    maske: bool,
}

impl Blatt {
    fn px(&self, wert: u32) -> u32 {
        (u64::from(wert) * u64::from(self.bild.breite) / u64::from(self.ganz)) as u32
    }

    fn lage(&self, f: Feld) -> Feld {
        let (x, y) = (self.px(f.0), self.px(f.1));
        (x, y, self.px(f.0 + f.2) - x, self.px(f.1 + f.3) - y)
    }

    fn holen(&self, f: Feld) -> Bild {
        let (x, y, b, h) = self.lage(f);
        self.bild.ausschnitt(x, y, b, h)
    }

    /// Setzt ein Stück ein und gleicht Rundungen bei krummen Maßen aus.
    fn setzen(&mut self, stueck: &Bild, f: Feld) {
        let (x, y, b, h) = self.lage(f);
        if stueck.breite > 0 && stueck.hoehe > 0 {
            self.bild.einsetzen(&stueck.skaliert(b, h), x, y);
        }
    }

    fn kopieren(&mut self, von: Feld, x: u32, y: u32) {
        let s = self.holen(von);
        self.setzen(&s, (x, y, von.2, von.3));
    }

    /// Füllt eine Fläche mit einem Muster, das an anderer Stelle im Bild liegt.
    fn fuellen(&mut self, f: Feld, muster: Feld) {
        let (x, y, b, h) = self.lage(f);
        let (mx, my, mb, mh) = self.lage(muster);
        for v in 0..h {
            for u in 0..b {
                if x + u >= self.bild.breite || y + v >= self.bild.hoehe {
                    continue;
                }
                let farbe = if self.maske || mb == 0 || mh == 0 {
                    [0; 4]
                } else {
                    let (a, c) = (mx + u % mb, my + v % mh);
                    if a >= self.bild.breite || c >= self.bild.hoehe {
                        continue;
                    }
                    self.bild.punkt(a, c)
                };
                self.bild.setze_punkt(x + u, y + v, farbe);
            }
        }
    }

    /// Zeichnet ein Muster aus Zeichen; jedes Zeichen steht für einen Punkt des Originals.
    fn malen(&mut self, x: u32, y: u32, muster: &[&str], farbe: impl Fn(u8) -> [u8; 4]) {
        for (v, zeile) in (0..).zip(muster) {
            for (u, z) in (0..).zip(zeile.bytes()) {
                let f = (x + u, y + v, 1, 1);
                let (_, _, b, h) = self.lage(f);
                // In der Maske heißt durchsichtig: hier fehlt nichts.
                let ton = if self.maske { [0; 4] } else { farbe(z) };
                let punkt = Bild::leer(b.max(1), h.max(1)).umgefaerbt(|_| ton);
                self.setzen(&punkt, f);
            }
        }
    }

    fn leeren(&mut self, f: Feld) {
        let (_, _, b, h) = self.lage(f);
        self.setzen(&Bild::leer(b.max(1), h.max(1)), f);
    }

    fn sichtbar(&self, f: Feld) -> bool {
        self.holen(f).sichtbar()
    }
}

/// Baut eine Textur an Ort und Stelle um, samt der Maske für fehlende Teile.
fn umbauen(w: &mut Wandel, name: &str, ganz: u32, wie: impl Fn(&mut Blatt)) {
    let Some(b) = w.bild(name) else {
        return;
    };
    let mut blatt = Blatt {
        bild: (*b).clone(),
        ganz,
        maske: false,
    };
    wie(&mut blatt);
    let luecke = w.luecke(name).map(|l| {
        let mut m = Blatt {
            bild: (*l.maske).clone(),
            ganz,
            maske: true,
        };
        wie(&mut m);
        Luecke {
            maske: Rc::new(m.bild),
            ..l
        }
    });
    w.zeichnen_mit_luecke(name, blatt.bild, Spur::Angepasst, luecke);
}

// --- 1.8 und 1.9 ---

const ANIMIERT: &str = "{\"animation\":{}}";

/// Uhr und Kompass: bis 1.8 ein Filmstreifen, danach ein Bild je Stellung.
fn zeiger_vor(w: &mut Wandel, name: &str, anzahl: u32) {
    let ganz = format!("items/{name}");
    let Some(b) = w.bild(&ganz) else {
        return;
    };
    let alle = (b.hoehe / b.breite.max(1)).max(1);
    for n in 0..anzahl {
        let bild = b.ausschnitt(0, n * alle / anzahl * b.breite, b.breite, b.breite);
        w.zeichnen(&format!("items/{name}_{n:02}"), bild, Spur::Geschnitten);
    }
    w.entfernen(&ganz);
}

fn zeiger_zurueck(w: &mut Wandel, name: &str, anzahl: u32) {
    let namen: Vec<String> = (0..anzahl)
        .map(|n| format!("items/{name}_{n:02}"))
        .collect();
    let bilder: Vec<_> = namen.iter().filter_map(|n| w.bild(n)).collect();
    if bilder.is_empty() {
        return;
    }
    if bilder.len() < namen.len() {
        for n in &namen {
            w.verloren(
                n,
                "für den Bildstreifen der alten Version fehlen einzelne Stellungen",
            );
        }
        return;
    }
    let breite = bilder.iter().map(|b| b.breite).max().unwrap_or(16);
    let mut streifen = Bild::leer(breite, breite * anzahl);
    for (n, b) in (0..).zip(&bilder) {
        streifen.einsetzen(&b.skaliert(breite, breite), 0, n * breite);
    }
    w.zeichnen(&format!("items/{name}"), streifen, Spur::Geschnitten);
    w.meta_schreiben(&format!("items/{name}"), ANIMIERT, true);
    for n in &namen {
        w.entfernen(n);
    }
}

fn redstone_vor(w: &mut Wandel) {
    if let Some(l) = w.bild("blocks/redstone_dust_line") {
        for n in ["blocks/redstone_dust_line0", "blocks/redstone_dust_line1"] {
            w.zeichnen(n, l.gedreht(Dreh::Viertel(1)), Spur::Angepasst);
        }
    }
    if let Some(k) = w.bild("blocks/redstone_dust_cross") {
        let mut punkt = Blatt {
            bild: Bild::leer(k.breite, k.hoehe),
            ganz: 16,
            maske: false,
        };
        let kreuz = Blatt {
            bild: (*k).clone(),
            ganz: 16,
            maske: false,
        };
        let mitte = (5, 5, 7, 7);
        punkt.setzen(&kreuz.holen(mitte), mitte);
        w.zeichnen("blocks/redstone_dust_dot", punkt.bild, Spur::Geschnitten);
        w.zeichnen(
            "blocks/redstone_dust_overlay",
            Bild::leer(k.breite, k.hoehe),
            Spur::Gezeichnet,
        );
    }
    for n in ["cross", "line", "cross_overlay", "line_overlay"] {
        w.entfernen(&format!("blocks/redstone_dust_{n}"));
    }
}

fn redstone_zurueck(w: &mut Wandel) {
    let l0 = w.bild("blocks/redstone_dust_line0");
    let l1 = w.bild("blocks/redstone_dust_line1").or(l0.clone());
    let punkt = w.bild("blocks/redstone_dust_dot");
    if let Some(l) = &l0 {
        let quer = l.gedreht(Dreh::Viertel(3));
        w.zeichnen("blocks/redstone_dust_line", quer, Spur::Angepasst);
    }
    if let (Some(a), Some(b), Some(p)) = (&l0, &l1, &punkt) {
        let g = a.breite.max(b.breite).max(p.breite);
        let mut kreuz = a.skaliert(g, g);
        kreuz.darueber(&b.gedreht(Dreh::Viertel(3)).skaliert(g, g));
        kreuz.darueber(&p.skaliert(g, g));
        w.zeichnen("blocks/redstone_dust_cross", kreuz, Spur::Angepasst);
        for n in ["cross_overlay", "line_overlay"] {
            let n = format!("blocks/redstone_dust_{n}");
            w.zeichnen(&n, Bild::leer(g, g), Spur::Gezeichnet);
        }
    }
    for n in ["line0", "line1", "dot", "overlay"] {
        w.entfernen(&format!("blocks/redstone_dust_{n}"));
    }
}

const INVENTAR: &str = "gui/container/inventory";
const KREATIV: &str = "gui/container/creative_inventory/tab_inventory";
const BRAUSTAND: &str = "gui/container/brewing_stand";
const KARTE: &str = "map/map_icons";

/// Die Kartensymbole, die 1.8 noch nicht hatte, bis zur angegebenen Nummer.
fn kartenzeichen(bis: usize) -> Vec<&'static str> {
    let blatt = tabellen::zuschnitt(16).iter().find(|s| s.name == KARTE);
    let namen = blatt.map(|s| s.teile.iter().map(|t| t.name).take(bis).skip(7).collect());
    namen.unwrap_or_default()
}

/// Farben der nachgezeichneten Symbole.
fn symbolfarbe(z: u8) -> [u8; 4] {
    match z {
        b'#' => [0, 0, 0, 255],
        b'd' => [60, 60, 60, 255],
        b'g' => [150, 150, 158, 255],
        b'w' => [226, 226, 232, 255],
        b'b' => [112, 78, 48, 255],
        _ => [0; 4],
    }
}

/// Teile, die 1.9 in vorhandenen Bildern ergänzte. Blieben sie leer, wäre im Spiel dort nichts
/// zu sehen: kein Feld für die zweite Hand, keine Angriffsanzeige.
fn neue_anzeigen(w: &mut Wandel) {
    const SCHWERT: [&str; 18] = [
        "........##........",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        "....####ww####....",
        "....#gggggggg#....",
        "....####bb####....",
        ".......#bb#.......",
        ".......#bb#.......",
        ".......#bb#.......",
        "........##........",
    ];
    const BALKEN: [&str; 4] = [
        ".wwwwwwwwwwwwww.",
        "wwwwwwwwwwwwwwww",
        "wwwwwwwwwwwwwwww",
        ".wwwwwwwwwwwwww.",
    ];
    const VOLL: [&str; 9] = [
        ".wwwwwwwwwwwwww.",
        "wwwwwwwwwwwwwwww",
        "wwwwwwwwwwwwwwww",
        ".wwwwwwwwwwwwww.",
        "................",
        "................",
        ".......ww.......",
        "......wwww......",
        ".......ww.......",
    ];
    const PFEIL: [&str; 9] = [
        "........##........",
        ".......#ww#.......",
        "......#wwww#......",
        ".....#wwwwww#.....",
        "....####ww####....",
        ".......#ww#.......",
        ".......#ww#.......",
        ".......#ww#.......",
        "........##........",
    ];
    const BODEN: [&str; 3] = [
        "...############...",
        "...#bbbbbbbbbb#...",
        "...############...",
    ];
    umbauen(w, "gui/widgets", 256, |b| {
        b.leeren((24, 22, 58, 24));
        for x in [24, 60] {
            b.kopieren((0, 0, 21, 22), x, 23);
            b.kopieren((181, 0, 1, 22), x + 21, 23);
        }
    });
    umbauen(w, "gui/icons", 256, |b| {
        b.leeren((0, 94, 84, 18));
        b.malen(0, 94, &SCHWERT, |z| {
            if z == b'#' { symbolfarbe(z) } else { [0; 4] }
        });
        b.malen(18, 94, &SCHWERT, symbolfarbe);
        b.malen(36, 94, &BALKEN, |z| {
            if z == b'w' { symbolfarbe(b'd') } else { [0; 4] }
        });
        b.malen(52, 94, &BALKEN, symbolfarbe);
        b.malen(68, 94, &VOLL, symbolfarbe);
    });
    umbauen(w, "gui/container/stats_icons", 128, |b| {
        let umgekehrt: Vec<&str> = PFEIL.iter().rev().copied().collect();
        for (x, pfeil) in [(90, &PFEIL[..]), (108, &umgekehrt[..])] {
            b.leeren((x, 18, 18, 18));
            b.malen(x, 21, pfeil, symbolfarbe);
            b.malen(x, 31, &BODEN, symbolfarbe);
        }
    });
}

/// Färbt einen Punkt nach seiner Helligkeit ein. Die Anteile sind Prozente, Weiß bleibt weiß.
fn getoent(p: [u8; 4], anteile: [u32; 3]) -> [u8; 4] {
    let hell = u32::from(p[0].max(p[1]).max(p[2]));
    let weiss = u32::from(p[0].min(p[1]).min(p[2]));
    let [r, g, b] =
        anteile.map(|a| ((hell * a * (255 - weiss) + weiss * weiss * 100) / 25_500) as u8);
    [r, g, b, p[3]]
}

/// 1.17 brachte gefrorene Herzen. Sie entstehen aus den eigenen Herzen des Packs in Eisblau.
fn eisherzen(w: &mut Wandel) {
    umbauen(w, "gui/icons", 256, |b| {
        for y in [0, 45] {
            for (von, nach) in [(52, 178), (61, 187)] {
                let mut herz = b.holen((von, y, 9, 9));
                if !b.maske {
                    herz = herz.umgefaerbt(|p| getoent(p, [40, 82, 100]));
                }
                b.setzen(&herz, (nach, y, 9, 9));
            }
        }
    });
}

/// 1.9 schaffte im Inventar Platz für die zweite Hand und im Braustand für Lohenstaub.
fn fenster_vor(w: &mut Wandel) {
    umbauen(w, INVENTAR, 256, |b| {
        let handwerk = b.holen((87, 25, 74, 36));
        b.kopieren((75, 7, 12, 72), 72, 7);
        b.fuellen((87, 25, 74, 36), (80, 25, 4, 36));
        b.setzen(&handwerk, (97, 17, 74, 36));
        b.kopieren((7, 7, 18, 18), 76, 61);
        // Rahmen für die Effektanzeige oben rechts, aus den Ecken des großen Rahmens.
        for x in [141, 165] {
            for (von_x, von_y, dx, dy) in [
                (0, 166, 0, 0),
                (108, 166, 12, 0),
                (0, 186, 0, 12),
                (108, 186, 12, 12),
            ] {
                b.kopieren((von_x, von_y, 12, 12), x + dx, 166 + dy);
            }
        }
    });
    umbauen(w, KREATIV, 256, |b| {
        let ruestung = b.holen((8, 5, 72, 45));
        b.fuellen((8, 5, 72, 45), (128, 5, 40, 45));
        b.setzen(&ruestung, (53, 5, 72, 45));
        b.kopieren((8, 53, 18, 18), 34, 19);
    });
    umbauen(w, BRAUSTAND, 256, |b| {
        let unten = b.holen((50, 44, 76, 29));
        b.fuellen((50, 44, 76, 5), (50, 44, 76, 1));
        b.setzen(&unten, (50, 49, 76, 29));
        b.kopieren((7, 83, 18, 18), 16, 16);
        // Rahmen für die Brennstoffanzeige aus den Kanten eines Feldes.
        for (von, x, y) in [
            ((7, 83, 10, 4), 59, 43),
            ((16, 83, 9, 4), 69, 43),
            ((7, 100, 10, 1), 59, 47),
            ((16, 100, 9, 1), 69, 47),
        ] {
            b.kopieren(von, x, y);
        }
        if !b.maske {
            let (_, _, breite, hoehe) = b.lage((176, 29, 18, 4));
            let mut balken = Bild::leer(breite, hoehe);
            for y in 0..hoehe {
                for x in 0..breite {
                    let hell = y * 2 < hoehe;
                    let farbe = if hell {
                        [255, 170, 40, 255]
                    } else {
                        [214, 110, 10, 255]
                    };
                    balken.setze_punkt(x, y, farbe);
                }
            }
            b.setzen(&balken, (176, 29, 18, 4));
        }
    });
    neue_anzeigen(w);
    if let Some(k) = w.bild(KARTE) {
        let zelle = (k.breite / 4).max(1);
        let mut neu = Bild::leer(zelle * 16, zelle * 16);
        for n in 0..7 {
            let stueck = k.ausschnitt(n % 4 * zelle, n / 4 * zelle, zelle, zelle);
            neu.einsetzen(&stueck, n * zelle, 0);
        }
        // Die übrigen Zeichen kamen erst mit 1.11 und 1.13 dazu.
        let mut maske = Bild::leer(zelle * 16, zelle * 16);
        for n in 7..27 {
            let ab = if n < 10 { 2 } else { 4 };
            for i in 0..zelle * zelle {
                let (x, y) = (n % 16 * zelle + i % zelle, n / 16 * zelle + i / zelle);
                maske.setze_punkt(x, y, [ab, 0, 0, 255]);
            }
        }
        let luecke = Luecke {
            maske: Rc::new(maske),
            fehlend: kartenzeichen(10),
            alle: 10,
        };
        w.zeichnen_mit_luecke(KARTE, neu, Spur::Angepasst, Some(luecke));
    }
}

/// 1.13 verdoppelte die Fläche der Partikel, die alten liegen seitdem links oben.
fn partikel(w: &mut Wandel, vor: bool) {
    const PARTIKEL: &str = "particle/particles";
    let Some(b) = w.bild(PARTIKEL) else {
        return;
    };
    let umrechnen = |b: &Bild| {
        if vor {
            let mut neu = Bild::leer(b.breite * 2, b.hoehe * 2);
            neu.einsetzen(b, 0, 0);
            neu
        } else {
            b.ausschnitt(0, 0, b.breite / 2, b.hoehe / 2)
        }
    };
    let luecke = w.luecke(PARTIKEL).map(|l| Luecke {
        maske: Rc::new(umrechnen(&l.maske)),
        ..l
    });
    w.zeichnen_mit_luecke(PARTIKEL, umrechnen(&b), Spur::Angepasst, luecke);
}

fn fenster_zurueck(w: &mut Wandel) {
    umbauen(w, INVENTAR, 256, |b| {
        let handwerk = b.holen((97, 17, 74, 36));
        b.fuellen((97, 17, 74, 36), (80, 17, 14, 36));
        b.fuellen((76, 61, 18, 18), (96, 61, 18, 18));
        b.kopieren((72, 7, 12, 72), 75, 7);
        b.setzen(&handwerk, (87, 25, 74, 36));
    });
    umbauen(w, KREATIV, 256, |b| {
        let ruestung = b.holen((53, 5, 72, 45));
        b.fuellen((8, 5, 117, 45), (128, 5, 40, 45));
        b.setzen(&ruestung, (8, 5, 72, 45));
    });
    umbauen(w, BRAUSTAND, 256, |b| {
        let unten = b.holen((50, 49, 76, 29));
        // Die Leitung vom Brennstoff zum Braustand.
        b.fuellen((34, 24, 26, 25), (130, 24, 26, 25));
        b.kopieren((59, 42, 19, 1), 59, 43);
        b.fuellen((50, 73, 76, 5), (128, 73, 40, 5));
        b.setzen(&unten, (50, 44, 76, 29));
        b.fuellen((16, 16, 18, 18), (130, 16, 18, 18));
        b.leeren((176, 29, 18, 4));
    });
    let karte = w.bild(KARTE);
    if let Some(k) = karte {
        let zelle = (k.breite / 16).max(1);
        let klein = |b: &Bild| {
            let mut neu = Bild::leer(zelle * 4, zelle * 4);
            for n in 0..7 {
                let stueck = b.ausschnitt(n * zelle, 0, zelle, zelle);
                neu.einsetzen(&stueck, n % 4 * zelle, n / 4 * zelle);
            }
            neu
        };
        let luecke = w.luecke(KARTE).map(|l| Luecke {
            maske: Rc::new(klein(&l.maske)),
            ..l
        });
        w.zeichnen_mit_luecke(KARTE, klein(&k), Spur::Angepasst, luecke);
    }
}

/// 1.11: Das Feld für den Sattel wurde vom Hintergrund zu einem eigenen Bildteil.
fn pferd(w: &mut Wandel, vor: bool) {
    umbauen(w, "gui/container/horse", 256, |b| {
        if vor {
            b.kopieren((7, 17, 18, 18), 18, 220);
            b.kopieren((7, 83, 18, 18), 36, 220);
            b.fuellen((7, 17, 18, 18), (7, 35, 18, 18));
        } else {
            if b.maske || b.sichtbar((18, 220, 18, 18)) {
                b.kopieren((18, 220, 18, 18), 7, 17);
            }
            b.leeren((18, 220, 36, 18));
        }
    });
}

// --- 1.13: Wasser wird vom Biom gefärbt. ---

/// Die Wasserfarbe der meisten Biome.
const WASSER: [u32; 3] = [0x3F, 0x76, 0xE4];

fn helligkeit(r: u32, g: u32, b: u32) -> u32 {
    r * 299 + g * 587 + b * 114
}

fn wasser(w: &mut Wandel, vor: bool) {
    let mut gefaerbt = false;
    for n in ["water_still", "water_flow", "water_overlay"] {
        let (alt, neu) = (format!("blocks/{n}"), format!("block/{n}"));
        let (von, nach) = if vor { (alt, neu) } else { (neu, alt) };
        let Some(b) = w.bild(&von) else {
            continue;
        };
        let voll = helligkeit(WASSER[0], WASSER[1], WASSER[2]);
        let bild = b.umgefaerbt(|p| {
            let [r, g, b] = [p[0], p[1], p[2]].map(u32::from);
            if vor {
                let grau = (helligkeit(r, g, b) * 255 + voll / 2) / voll;
                let grau = grau.min(255) as u8;
                [grau, grau, grau, p[3]]
            } else {
                let mal = |v: u32, f: u32| ((v * f + 127) / 255) as u8;
                [
                    mal(r, WASSER[0]),
                    mal(g, WASSER[1]),
                    mal(b, WASSER[2]),
                    p[3],
                ]
            }
        });
        w.zeichnen(&nach, bild, Spur::Angepasst);
        gefaerbt = true;
    }
    if gefaerbt {
        w.stand.hinweise.insert(
            if vor {
                "Seit 1.13 färbt das Spiel Wasser je nach Biom selbst. Die Wasserbilder sind dafür \
                 in Graustufen umgerechnet."
            } else {
                "Vor 1.13 färbte das Spiel Wasser nicht selbst. Die Wasserbilder haben dafür die \
                 übliche Wasserfarbe bekommen."
            }
            .into(),
        );
    }
}

// --- 1.15: Kisten ---

/// Ein Quader im Bild: Ecke der ausgeklappten Fläche, Breite, Höhe, Tiefe.
#[derive(Clone, Copy)]
struct Quader(u32, u32, u32, u32, u32);

impl Quader {
    /// Oben, unten, links, vorn, rechts, hinten.
    fn flaechen(self) -> [Feld; 6] {
        let Quader(x, y, b, h, t) = self;
        [
            (x + t, y, b, t),
            (x + t + b, y, b, t),
            (x, y + t, t, h),
            (x + t, y + t, b, h),
            (x + t + b, y + t, t, h),
            (x + 2 * t + b, y + t, b, h),
        ]
    }
}

const TRUHE: [Quader; 3] = [
    Quader(0, 0, 14, 5, 14),
    Quader(0, 19, 14, 10, 14),
    Quader(0, 0, 2, 4, 1),
];
const DOPPELT: [Quader; 3] = [
    Quader(0, 0, 30, 5, 14),
    Quader(0, 19, 30, 10, 14),
    Quader(0, 0, 2, 4, 1),
];
const HAELFTE: [Quader; 3] = [
    Quader(0, 0, 15, 5, 14),
    Quader(0, 19, 15, 10, 14),
    Quader(0, 0, 1, 4, 1),
];

/// Stellt alle Quader auf den Kopf. Zweimal angewandt kommt wieder das Ausgangsbild heraus.
fn gewendet(b: &Bild, ganz: u32, teile: &[Quader]) -> Bild {
    let alt = Blatt {
        bild: b.clone(),
        ganz,
        maske: false,
    };
    let mut neu = Blatt {
        bild: Bild::leer(b.breite, b.hoehe),
        ganz,
        maske: false,
    };
    for q in teile {
        let f = q.flaechen();
        for (ziel, quelle, dreh) in [
            (0, 1, Dreh::Kopf),
            (1, 0, Dreh::Kopf),
            (2, 2, Dreh::Viertel(2)),
            (3, 5, Dreh::Viertel(2)),
            (4, 4, Dreh::Viertel(2)),
            (5, 3, Dreh::Viertel(2)),
        ] {
            let stueck = alt.holen(f[quelle]).gedreht(dreh);
            if stueck.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0) {
                neu.setzen(&stueck, f[ziel]);
            }
        }
    }
    neu.bild
}

/// Welche Hälfte einer Fläche der Doppelkiste zu welcher Einzelhälfte gehört:
/// Fläche, und ob dort die hintere Hälfte zum linken Teil gehört.
const GETEILT: [(usize, bool); 4] = [(0, true), (1, true), (3, true), (5, false)];

fn kisten(w: &mut Wandel, vor: bool) {
    for art in ["normal", "trapped", "ender", "christmas"] {
        let einzeln = format!("entity/chest/{art}");
        if let Some(b) = w.bild(&einzeln) {
            w.zeichnen(&einzeln, gewendet(&b, 64, &TRUHE), Spur::Angepasst);
        }
        let doppelt = format!("entity/chest/{art}_double");
        let links = format!("entity/chest/{art}_left");
        let rechts = format!("entity/chest/{art}_right");
        if vor {
            let Some(b) = w.bild(&doppelt) else {
                continue;
            };
            let ganz = Blatt {
                bild: gewendet(&b, 128, &DOPPELT),
                ganz: 128,
                maske: false,
            };
            for (name, linke) in [(&links, true), (&rechts, false)] {
                let mut halb = Blatt {
                    bild: Bild::leer(b.breite / 2, b.hoehe),
                    ganz: 64,
                    maske: false,
                };
                for (g, k) in DOPPELT.iter().zip(HAELFTE) {
                    let (von, nach) = (g.flaechen(), k.flaechen());
                    for (n, hinten) in GETEILT {
                        let (x, y, b, h) = von[n];
                        let ab = if hinten == linke { b / 2 } else { 0 };
                        halb.setzen(&ganz.holen((x + ab, y, b / 2, h)), nach[n]);
                    }
                    let seite = if linke { 4 } else { 2 };
                    halb.setzen(&ganz.holen(von[seite]), nach[seite]);
                }
                w.zeichnen(name, halb.bild, Spur::Geschnitten);
            }
            w.entfernen(&doppelt);
        } else {
            let (Some(l), Some(r)) = (w.bild(&links), w.bild(&rechts)) else {
                for n in [&links, &rechts] {
                    w.verloren(
                        n,
                        "für die große Kiste der alten Version fehlt die andere Hälfte",
                    );
                }
                continue;
            };
            let breite = l.breite.max(r.breite);
            let mut ganz = Blatt {
                bild: Bild::leer(breite * 2, breite),
                ganz: 128,
                maske: false,
            };
            for (b, linke) in [(l, true), (r, false)] {
                let halb = Blatt {
                    bild: b.skaliert(breite, breite),
                    ganz: 64,
                    maske: false,
                };
                for (g, k) in DOPPELT.iter().zip(HAELFTE) {
                    let (nach, von) = (g.flaechen(), k.flaechen());
                    for (n, hinten) in GETEILT {
                        let (x, y, b, h) = nach[n];
                        let ab = if hinten == linke { b / 2 } else { 0 };
                        ganz.setzen(&halb.holen(von[n]), (x + ab, y, b / 2, h));
                    }
                    let seite = if linke { 4 } else { 2 };
                    ganz.setzen(&halb.holen(von[seite]), nach[seite]);
                }
            }
            w.zeichnen(
                &doppelt,
                gewendet(&ganz.bild, 128, &DOPPELT),
                Spur::Geschnitten,
            );
            w.entfernen(&links);
            w.entfernen(&rechts);
        }
    }
}

// --- 1.20: Schriftzug im Hauptmenü ---

fn titel(w: &mut Wandel, vor: bool) {
    const LOGO: &str = "gui/title/minecraft";
    const ZUSATZ: &str = "gui/title/edition";
    if let Some(b) = w.bild(LOGO) {
        let alt = Blatt {
            bild: (*b).clone(),
            ganz: 256,
            maske: false,
        };
        if vor {
            // Der alte Schriftzug ist 274 Punkte breit und in zwei Zeilen abgelegt.
            let mut zeile = Blatt {
                bild: Bild::leer(alt.px(274), alt.px(44)),
                ganz: 274,
                maske: false,
            };
            zeile.setzen(&alt.holen((0, 0, 155, 44)), (0, 0, 155, 44));
            zeile.setzen(&alt.holen((0, 45, 119, 44)), (155, 0, 119, 44));
            let mut breite = 1024;
            while breite < zeile.bild.breite {
                breite *= 2;
            }
            let hoehe = breite * 44 / 274;
            let mut neu = Bild::leer(breite, breite / 4);
            let oben = (breite * 44 / 256 - hoehe) / 2;
            neu.einsetzen(&zeile.bild.skaliert(breite, hoehe), 0, oben);
            w.zeichnen(LOGO, neu, Spur::Angepasst);
        } else {
            let mut neu = Blatt {
                bild: Bild::leer(b.breite, b.breite),
                ganz: 256,
                maske: false,
            };
            neu.setzen(&alt.holen((0, 0, 146, 44)), (9, 0, 146, 44));
            neu.setzen(&alt.holen((146, 0, 110, 44)), (0, 45, 110, 44));
            w.zeichnen(LOGO, neu.bild, Spur::Angepasst);
        }
    }
    umbauen(w, ZUSATZ, 128, |b| {
        let (von, nach) = if vor { (0, 15) } else { (15, 0) };
        let schrift = b.holen((von, 0, 98, 14));
        b.leeren((0, 0, 128, 16));
        b.setzen(&schrift, (nach, 0, 98, 14));
    });
}

// --- 1.20.2 und 1.21.4: Knöpfe und Kästchen, auf denen das Symbol inzwischen einzeln liegt ---

/// Sprache und Bedienungshilfen: früher fertige Knöpfe, heute ein Symbol auf einem leeren Knopf.
///
/// Der Sprachknopf steckt in demselben Bild wie alle anderen Knöpfe. Hat das Pack kein eigenes
/// Sprachsymbol, kommt darum eine schlichte Weltkugel darauf, sonst fiele das ganze Bild weg.
fn symbolknoepfe(w: &mut Wandel) {
    let knopf = [
        w.bild("gui/sprites/widget/button"),
        w.bild("gui/sprites/widget/button_highlighted"),
    ];
    for (ziel, ganz, oben, name) in [
        ("gui/widgets", (256, 256), 106, "gui/sprites/icon/language"),
        (
            "gui/accessibility",
            (32, 64),
            0,
            "gui/sprites/icon/accessibility",
        ),
    ] {
        let mut symbol = w.bild(name);
        if symbol.is_none() && oben > 0 && knopf.iter().all(Option::is_some) {
            symbol = Some(Rc::new(zeichen::weltkugel()));
        }
        let alles_da = symbol.is_some() && knopf.iter().all(Option::is_some);
        let (unterlage, mut luecke) = match w.frisch(ziel) {
            Some((b, l)) => (b, l),
            None if oben == 0 && alles_da => (Rc::new(Bild::leer(ganz.0, ganz.1)), None),
            None => continue,
        };
        // Feiner aufgelöste Symbole vergrößern das ganze Blatt, damit nichts verloren geht.
        let fein = symbol.as_ref().map_or(1, |s| s.breite.div_ceil(15));
        let grob = (unterlage.breite / ganz.0).max(1);
        let u = if fein > grob {
            fein.next_multiple_of(grob)
        } else {
            grob
        };
        let mut blatt = unterlage.skaliert(ganz.0 * u, ganz.1 * u);
        let mut maske = match &luecke {
            Some(l) => l.maske.skaliert(ganz.0 * u, ganz.1 * u),
            None => Bild::leer(ganz.0 * u, ganz.1 * u),
        };
        for (n, k) in (0..).zip(&knopf) {
            let y = (oben + 20 * n) * u;
            let mut feld = Bild::leer(20 * u, 20 * u);
            match (&symbol, k) {
                (Some(s), Some(k)) if alles_da => {
                    let k = k.skaliert(200 * u, 20 * u);
                    let mut stueck = Bild::leer(20 * u, 20 * u);
                    stueck.einsetzen(&k.ausschnitt(0, 0, 10 * u, 20 * u), 0, 0);
                    stueck.einsetzen(&k.ausschnitt(190 * u, 0, 10 * u, 20 * u), 10 * u, 0);
                    let mut oben = Bild::leer(20 * u, 20 * u);
                    oben.einsetzen(&s.skaliert(15 * u, 15 * u), 3 * u, 3 * u);
                    stueck.darueber(&oben);
                    blatt.einsetzen(&stueck, 0, y);
                }
                _ => feld = feld.umgefaerbt(|_| [0, 0, 0, 255]),
            }
            maske.einsetzen(&feld, 0, y);
        }
        let (mut fehlend, alle) = luecke
            .take()
            .map_or((Vec::new(), 0), |l| (l.fehlend, l.alle));
        if !alles_da {
            fehlend.push(name);
        }
        luecke = maske
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0)
            .then(|| Luecke {
                maske: Rc::new(maske),
                fehlend,
                alle: alle + 1,
            });
        w.zeichnen_mit_luecke(ziel, blatt, Spur::Geschnitten, luecke);
    }
}

/// Pferdefenster: bis 1.21.3 gehörte das Kästchen zum Symbol.
fn pferdefelder(w: &mut Wandel) {
    let kasten = w.bild("gui/sprites/container/slot");
    for (alt, neu) in [
        ("armor_slot", "horse_armor"),
        ("llama_armor_slot", "llama_armor"),
        ("saddle_slot", "saddle"),
    ] {
        let Some(symbol) = w.bild(&format!("gui/sprites/container/slot/{neu}")) else {
            continue;
        };
        let u = symbol.breite.div_ceil(16);
        let u = kasten.as_ref().map_or(u, |k| u.max(k.breite.div_ceil(18)));
        let mut bild = match &kasten {
            Some(k) => k.skaliert(18 * u, 18 * u),
            None => {
                // Das gewöhnliche graue Kästchen: oben links dunkel, unten rechts hell.
                let mut b = Bild::leer(18, 18);
                for (x, y) in (0..18).flat_map(|y| (0..18).map(move |x| (x, y))) {
                    let grau = match (x, y) {
                        (0, 0..17) | (0..17, 0) => 0x37,
                        (17, 1..) | (1.., 17) => 0xFF,
                        _ => 0x8B,
                    };
                    b.setze_punkt(x, y, [grau, grau, grau, 255]);
                }
                b.skaliert(18 * u, 18 * u)
            }
        };
        let mut oben = Bild::leer(18 * u, 18 * u);
        oben.einsetzen(&symbol.skaliert(16 * u, 16 * u), u, u);
        bild.darueber(&oben);
        w.zeichnen(
            &format!("gui/sprites/container/horse/{alt}"),
            bild,
            Spur::Geschnitten,
        );
    }
}

/// 1.21.11: Aus dem breiten und dem kleinen Hintergrund der Effekte wurde ein dehnbarer.
fn effektgrund(w: &mut Wandel, vor: bool) {
    const NEU: &str = "gui/sprites/container/inventory/effect_background";
    const DEHNBAR: &str =
        r#"{"gui":{"scaling":{"type":"nine_slice","width":32,"height":32,"border":4}}}"#;
    if vor {
        // Fehlt der schmale Hintergrund, passen die beiden Enden des breiten zusammen.
        let schmal = w.bild(&format!("{NEU}_small"));
        let b = schmal.or_else(|| {
            let g = w.bild(&format!("{NEU}_large"))?;
            let (halb, breite) = (g.breite * 2 / 15, g.breite);
            let mut b = Bild::leer(halb * 2, g.hoehe);
            b.einsetzen(&g.ausschnitt(0, 0, halb, g.hoehe), 0, 0);
            b.einsetzen(&g.ausschnitt(breite - halb, 0, halb, g.hoehe), halb, 0);
            (halb > 0).then(|| Rc::new(b))
        });
        if let Some(b) = b {
            w.zeichnen(NEU, (*b).clone(), Spur::Angepasst);
            w.meta_schreiben(NEU, DEHNBAR, true);
            let ambiente = format!("{NEU}_ambient");
            w.zeichnen(&ambiente, (*b).clone(), Spur::Gezeichnet);
            w.meta_schreiben(&ambiente, DEHNBAR, true);
        }
        return;
    }
    let Some(b) = w.bild(NEU) else {
        return;
    };
    let meta = w.meta(NEU).or_else(|| serde_json::from_str(DEHNBAR).ok());
    let breit = meta.and_then(|m| schnitt::neunteilig(&b, &m, 120, 32));
    if let Some(breit) = breit {
        w.zeichnen(&format!("{NEU}_large"), breit, Spur::Gezeichnet);
    }
    w.weg.insert(format!("{}.mcmeta", texturpfad(NEU)));
}

/// 1.18 brachte den schmalen Hintergrund für Effekte. Er entsteht aus den Enden des breiten.
fn schmaler_grund(w: &mut Wandel, vor: bool) {
    umbauen(w, INVENTAR, 256, |b| {
        b.leeren((0, 198, 32, 32));
        if vor {
            b.kopieren((0, 166, 16, 32), 0, 198);
            b.kopieren((104, 166, 16, 32), 16, 198);
        }
    });
}

/// 1.9 gab den Bossbalken ein eigenes Bild mit sieben Farben. Vorher gab es nur einen rosa Balken.
fn bossbalken(w: &mut Wandel, vor: bool) {
    const SYMBOLE: &str = "gui/icons";
    const BALKEN: &str = "gui/bars";
    const ALT: Feld = (0, 74, 182, 10);
    const NEU: Feld = (0, 0, 182, 10);
    let blatt = |bild: Bild| Blatt {
        bild,
        ganz: 256,
        maske: false,
    };
    let symbole = w.bild(SYMBOLE);
    if vor {
        let Some(symbole) = symbole.filter(|_| !w.hat(BALKEN)) else {
            return;
        };
        let rosa = blatt((*symbole).clone()).holen(ALT);
        let mut neu = blatt(Bild::leer(symbole.breite, symbole.hoehe));
        neu.setzen(&rosa, NEU);
        // Blau, Rot, Grün, Gelb, Lila und Weiß.
        let farben = [
            [0, 77, 100],
            [100, 23, 0],
            [12, 100, 0],
            [98, 100, 0],
            [52, 0, 100],
            [100, 100, 100],
        ];
        for (n, farbe) in (1..).zip(farben) {
            let balken = rosa.umgefaerbt(|p| getoent(p, farbe));
            neu.setzen(&balken, (0, n * 10, 182, 10));
        }
        w.zeichnen(BALKEN, neu.bild, Spur::Gezeichnet);
        return;
    }
    let balken = w.bild(BALKEN);
    let Some(symbole) = symbole else {
        w.verloren(
            BALKEN,
            "vor 1.9 gehört der Bossbalken zu gui/icons, und dieses Bild fehlt dem Pack",
        );
        return;
    };
    let mut neu = blatt((*symbole).clone());
    let mut luecke = w.luecke(SYMBOLE);
    if let Some(balken) = balken {
        if balken.breite > symbole.breite {
            let breite = balken.breite.next_multiple_of(symbole.breite);
            let hoehe = symbole.hoehe * (breite / symbole.breite);
            neu = blatt(symbole.skaliert(breite, hoehe));
        }
        neu.setzen(&blatt((*balken).clone()).holen(NEU), ALT);
        w.entfernen(BALKEN);
    } else if neu.sichtbar(ALT) {
        return;
    } else {
        neu.setzen(&zeichen::bossbalken(), ALT);
        luecke = Some(ersatz_vermerken(w, SYMBOLE, &neu, luecke, &[ALT]));
    }
    w.zeichnen_mit_luecke(SYMBOLE, neu.bild, Spur::Angepasst, luecke);
}

/// Merkt sich, dass an diesen Stellen selbst Gezeichnetes steht. Liegt eine Spieldatei bei, kommt
/// das Original dorthin.
fn ersatz_vermerken(
    w: &mut Wandel,
    name: &str,
    blatt: &Blatt,
    vorher: Option<Luecke>,
    felder: &[Feld],
) -> Luecke {
    let (breite, hoehe) = (blatt.bild.breite, blatt.bild.hoehe);
    let mut l = vorher.unwrap_or_else(|| Luecke {
        maske: Rc::new(Bild::leer(breite, hoehe)),
        fehlend: Vec::new(),
        alle: 0,
    });
    let mut maske = Blatt {
        bild: l.maske.skaliert(breite, hoehe),
        ganz: blatt.ganz,
        maske: true,
    };
    for f in felder {
        let voll = Bild::leer(1, 1).umgefaerbt(|_| [0, 1, 0, 255]);
        maske.setzen(&voll, *f);
    }
    l.maske = Rc::new(maske.bild);
    w.stand.ersetzt.insert(texturpfad(name));
    l
}

/// Bis 1.11 bestand das Bett aus Blockbildern. Der Zuschnitt hat sie schon zusammengesetzt, es
/// fehlen noch die Unterseite und die Stellen, an denen die alten Beine schmaler waren.
fn bett(w: &mut Wandel) {
    const BETT: &str = "entity/bed/red";
    let Some((bild, mut luecke)) = w.frisch(BETT) else {
        return;
    };
    let mut blatt = Blatt {
        bild: (*bild).clone(),
        ganz: 64,
        maske: false,
    };
    let offen = luecke.as_ref().map(|l| Blatt {
        bild: (*l.maske).clone(),
        ganz: 64,
        maske: true,
    });
    let holz = blatt.holen((25, 28, 3, 3)).gedreht(Dreh::Viertel(1));
    for n in 0..24 {
        // Je Bein zwei Flächen in der oberen und vier in der unteren Reihe.
        let (x, y) = [(3, 0), (6, 0), (0, 3), (3, 3), (6, 3), (9, 3)][n as usize % 6];
        let feld = (50 + x, n / 6 * 6 + y, 3, 3);
        if offen.as_ref().is_some_and(|o| o.sichtbar(feld)) {
            continue;
        }
        let flaeche = blatt.holen(feld);
        if flaeche.sichtbar() {
            blatt.setzen(&flaeche.ohne_loecher(), feld);
        } else {
            blatt.setzen(&holz, feld);
        }
    }
    const UNTEN: [Feld; 2] = [(28, 6, 16, 16), (28, 28, 16, 16)];
    let bretter = w.bild("blocks/planks_oak");
    let unten = match &bretter {
        Some(b) => b.ausschnitt(0, 0, b.breite, b.breite),
        None => zeichen::nebenteil("block/bed_down").unwrap_or(holz),
    };
    for f in UNTEN {
        blatt.setzen(&unten.gedreht(Dreh::Viertel(2)), f);
    }
    if bretter.is_none() {
        luecke = Some(ersatz_vermerken(w, BETT, &blatt, luecke, &UNTEN));
    }
    w.zeichnen_mit_luecke(BETT, blatt.bild, Spur::Geschnitten, luecke);
}

// --- 1.21.5: Sättel, Spawn-Eier, Kühe und Schweine ---

/// Wo der Sattel in den Bildern der Pferde und Kamele liegt.
const PFERDESATTEL: &[Feld] = &[(0, 0, 26, 12), (26, 0, 38, 21)];
const KAMELSATTEL: &[Feld] = &[
    (84, 51, 44, 13),
    (74, 64, 40, 16),
    (92, 114, 36, 14),
    (0, 89, 84, 39),
    (60, 87, 52, 27),
    (21, 64, 28, 21),
    (50, 64, 22, 12),
];

/// Seit 1.21.5 liegt der Sattel von Pferd und Kamel in einem eigenen Bild.
fn saettel(w: &mut Wandel, vor: bool) {
    const PFERDE: &[&str] = &[
        "horse/horse_brown",
        "horse/horse_creamy",
        "horse/horse_chestnut",
        "horse/horse_white",
        "horse/horse_black",
        "horse/horse_gray",
        "horse/horse_darkbrown",
    ];
    for (art, tiere) in [
        ("horse", PFERDE),
        ("donkey", &["horse/donkey"][..]),
        ("mule", &["horse/mule"]),
        ("skeleton_horse", &["horse/horse_skeleton"]),
        ("zombie_horse", &["horse/horse_zombie"]),
        ("camel", &["camel/camel"]),
    ] {
        let (ganz, felder) = if art == "camel" {
            (128, KAMELSATTEL)
        } else {
            (64, PFERDESATTEL)
        };
        let sattel = format!("entity/equipment/{art}_saddle/saddle");
        let blatt = |bild: Bild| Blatt {
            bild,
            ganz,
            maske: false,
        };
        if vor {
            let gesattelt = tiere.iter().find_map(|t| {
                let b = blatt((*w.bild(&format!("entity/{t}"))?).clone());
                felder.iter().any(|f| b.sichtbar(*f)).then_some(b)
            });
            if let Some(b) = gesattelt {
                let mut neu = blatt(Bild::leer(b.bild.breite, b.bild.hoehe));
                for f in felder {
                    neu.setzen(&b.holen(*f), *f);
                }
                w.zeichnen(&sattel, neu.bild, Spur::Geschnitten);
            }
            continue;
        }
        let eigener = w.bild(&sattel).map(|b| blatt((*b).clone()));
        let mut benutzt = false;
        for t in tiere {
            let name = format!("entity/{t}");
            let Some(b) = w.bild(&name) else {
                continue;
            };
            let mut neu = blatt((*b).clone());
            let mut luecke = w.luecke(&name);
            if let Some(s) = &eigener {
                if s.bild.breite > b.breite {
                    let breite = s.bild.breite.next_multiple_of(b.breite);
                    neu = blatt(b.skaliert(breite, b.hoehe * (breite / b.breite)));
                }
                for f in felder {
                    neu.setzen(&s.holen(*f), *f);
                }
                benutzt = true;
            } else if felder.iter().any(|f| neu.sichtbar(*f)) {
                continue;
            } else {
                schlichter_sattel(&mut neu, art == "camel");
                luecke = Some(ersatz_vermerken(w, &name, &neu, luecke, felder));
            }
            w.zeichnen_mit_luecke(&name, neu.bild, Spur::Angepasst, luecke);
        }
        if benutzt {
            w.entfernen(&sattel);
        } else {
            w.verloren(
                &sattel,
                "vor 1.21.5 gehört der Sattel zum Bild des Tieres, und dieses Bild fehlt dem Pack",
            );
        }
    }
}

/// Sitzfläche und Steigbügel, falls ein Pack zum Tier keinen Sattel mitbringt.
fn schlichter_sattel(b: &mut Blatt, kamel: bool) {
    let leder = [122, 74, 38, 255];
    let naht = [88, 51, 24, 255];
    let eisen = [150, 150, 150, 255];
    // Oberseite, dann rundherum ein Rand und an den Seiten je ein Steigbügel.
    let (oben, rand, buegel): (Feld, Feld, [Feld; 2]) = if kamel {
        (
            (85, 64, 9, 11),
            (74, 75, 40, 2),
            [(79, 77, 1, 3), (99, 77, 1, 3)],
        )
    } else {
        (
            (35, 0, 10, 9),
            (26, 9, 38, 3),
            [(30, 12, 1, 5), (49, 12, 1, 5)],
        )
    };
    let voll = |ton: [u8; 4]| Bild::leer(1, 1).umgefaerbt(|_| ton);
    b.setzen(&voll(leder), oben);
    b.setzen(&voll(naht), rand);
    for (x, y, breite, hoehe) in buegel {
        b.setzen(&voll(naht), (x, y, breite, hoehe));
        b.setzen(&voll(eisen), (x - 1, y + hoehe - 1, 3, 1));
    }
}

/// Seit 1.21.11 liegen die Beschläge der Lederrüstung für Pferde ungefärbt in einem zweiten Bild.
fn pferdeleder(w: &mut Wandel, vor: bool) {
    const LEDER: &str = "entity/equipment/horse_body/leather";
    const AUFLAGE: &str = "entity/equipment/horse_body/leather_overlay";
    let (leder, auflage) = (w.bild(LEDER), w.bild(AUFLAGE));
    match (leder, auflage) {
        // Das alte Bild enthält die Beschläge schon. Eine leere Auflage hält die des Spiels fern.
        (Some(b), None) if vor => {
            w.zeichnen(AUFLAGE, Bild::leer(b.breite, b.hoehe), Spur::Gezeichnet);
        }
        (Some(b), Some(a)) if !vor => {
            let breite = b.breite.max(a.breite);
            let hoehe = (u64::from(b.hoehe) * u64::from(breite) / u64::from(b.breite)) as u32;
            let mut neu = b.skaliert(breite, hoehe);
            neu.darueber(&a.skaliert(breite, hoehe));
            w.zeichnen(LEDER, neu, Spur::Angepasst);
            w.entfernen(AUFLAGE);
        }
        _ => {}
    }
}

/// Seit 1.21.2 zeigt das Modell der Pfeile auf der Rückseite ein eigenes, gespiegeltes Feld.
fn pfeile(w: &mut Wandel) {
    for n in ["arrow", "spectral_arrow", "tipped_arrow"] {
        umbauen(w, &format!("entity/projectiles/{n}"), 32, |b| {
            for (f, x) in [((0, 0, 16, 5), 16), ((0, 5, 5, 5), 5)] {
                let hinten = b.holen(f).gedreht(Dreh::Seite);
                b.setzen(&hinten, (x, f.1, f.2, f.3));
            }
        });
    }
}

/// Angaben, die früher fest im Spiel standen und seither neben dem Bild liegen müssen.
const ZUSATZ: &[(usize, &str, &str)] = &[
    (
        18,
        "misc/enchanted_glint_entity misc/enchanted_glint_item",
        r#"{"texture":{"blur":true}}"#,
    ),
    (
        19,
        "gui/sprites/advancements/box_obtained gui/sprites/advancements/box_unobtained",
        r#"{"gui":{"scaling":{"type":"nine_slice","width":200,"height":26,"border":10}}}"#,
    ),
    (
        19,
        "gui/sprites/container/bundle/slot_background",
        r#"{"gui":{"scaling":{"type":"nine_slice","width":24,"height":24,"border":4}}}"#,
    ),
    (
        19,
        "gui/sprites/toast/tutorial",
        r#"{"gui":{"scaling":{"type":"nine_slice","width":160,"height":32,"border":3}}}"#,
    ),
    (
        24,
        "block/allium block/amethyst_cluster block/azure_bluet block/blue_orchid \
         block/brown_mushroom block/cactus_flower block/closed_eyeblossom block/cornflower \
         block/crimson_fungus block/dandelion block/large_amethyst_bud block/lily_of_the_valley \
         block/medium_amethyst_bud block/nether_sprouts block/open_eyeblossom block/orange_tulip \
         block/oxeye_daisy block/pink_tulip block/poppy block/red_mushroom block/red_tulip \
         block/small_amethyst_bud block/sweet_berry_bush_stage0 block/torchflower \
         block/warped_fungus block/white_tulip block/wither_rose",
        r#"{"texture":{"mipmap_strategy":"strict_cutout"}}"#,
    ),
    (
        24,
        "block/acacia_leaves block/azalea_leaves block/birch_leaves block/cherry_leaves \
         block/dark_oak_leaves block/flowering_azalea_leaves block/jungle_leaves \
         block/mangrove_leaves block/mangrove_roots_side block/mangrove_roots_top \
         block/oak_leaves block/pale_oak_leaves block/spruce_leaves",
        r#"{"texture":{"mipmap_strategy":"dark_cutout"}}"#,
    ),
    (
        24,
        "block/glass block/redstone_dust_dot block/redstone_dust_line0 block/redstone_dust_line1 \
         block/redstone_dust_overlay",
        r#"{"texture":{"mipmap_strategy":"mean"}}"#,
    ),
    (
        25,
        "block/cactus_side block/cactus_top block/tripwire",
        r#"{"texture":{"alpha_cutoff_bias":0.1}}"#,
    ),
    (
        28,
        "gui/title/mojangstudios",
        r#"{"texture":{"clamp":true}}"#,
    ),
];

/// Legt fehlende Zusatzdateien an. Was das Pack selbst angibt, bleibt.
fn zusatzdaten(w: &mut Wandel, sprung: usize) {
    let mut neu: Vec<(String, String)> = ZUSATZ
        .iter()
        .filter(|z| z.0 == sprung)
        .flat_map(|z| z.1.split_whitespace().map(|n| (n.to_string(), z.2.into())))
        .collect();
    match sprung {
        // Der Wirbel des Aquisators ist ein Filmstreifen aus 22 Bildern.
        5 => {
            for n in ["entity/conduit/wind", "entity/conduit/wind_vertical"] {
                if let Some(b) = w.bild(n).filter(|b| b.hoehe == 11 * b.breite) {
                    let hoehe = b.breite / 2;
                    let text = format!(r#"{{"animation":{{"frametime":3,"height":{hoehe}}}}}"#);
                    neu.push((n.into(), text));
                }
            }
        }
        19 => {
            const MELDUNG: &str = "gui/sprites/toast/system";
            if let Some(b) = w.bild(MELDUNG) {
                let (h, oben) = if b.hoehe * 5 == b.breite * 2 {
                    (64, 30)
                } else {
                    (32, 27)
                };
                let text = format!(
                    r#"{{"gui":{{"scaling":{{"type":"nine_slice","width":160,"height":{h},"border":{{"left":17,"top":{oben},"right":4,"bottom":4}}}}}}}}"#
                );
                neu.push((MELDUNG.into(), text));
            }
        }
        // Der Hintergrund der Freundesmeldung entsteht erst in diesem Sprung als Kopie.
        26 => {
            let quelle = texturpfad("gui/sprites/toast/advancement");
            if w.alt.contains_key(&quelle) && !w.alt.contains_key(&format!("{quelle}.mcmeta")) {
                w.meta_schreiben(
                    "gui/sprites/friends/toast_background",
                    r#"{"gui":{"scaling":{"type":"nine_slice","width":160,"height":32,"border":4}}}"#,
                    false,
                );
            }
        }
        // Ohne diese Angabe färbt das Spiel die Rüstungsbesätze nicht mehr ein.
        27 => {
            let vorn = texturpfad("trims/entity/humanoid");
            let vorn = vorn.trim_end_matches(".png");
            for pfad in w.alt.keys().filter(|p| p.starts_with(vorn)) {
                if let Some(n) = pfad
                    .strip_prefix("assets/minecraft/textures/")
                    .and_then(|n| n.strip_suffix(".png"))
                {
                    neu.push((
                        n.into(),
                        r#"{"palette":{"base_palette":"trim_base"}}"#.into(),
                    ));
                }
            }
        }
        _ => {}
    }
    for (name, text) in neu {
        let pfad = texturpfad(&name);
        if w.alt.contains_key(&pfad) && !w.alt.contains_key(&format!("{pfad}.mcmeta")) {
            w.meta_schreiben(&name, &text, false);
        }
    }
}

fn eier_vor(w: &mut Wandel) {
    const EI: &str = "item/spawn_egg";
    const FLECKEN: &str = "item/spawn_egg_overlay";
    let (Some(ei), Some(flecken)) = (w.bild(EI), w.bild(FLECKEN)) else {
        for n in [EI, FLECKEN] {
            w.verloren(
                n,
                "zum Einfärben der einzelnen Spawn-Eier fehlt das zweite Bild",
            );
        }
        return;
    };
    let breite = ei.breite.max(flecken.breite);
    let hoehe = ei.hoehe.max(flecken.hoehe);
    let gefaerbt = |b: &Bild, farbe: u32| {
        let f = [farbe >> 16, farbe >> 8, farbe].map(|v| v & 255);
        b.skaliert(breite, hoehe).umgefaerbt(|p| {
            let mal = |n: usize| ((u32::from(p[n]) * f[n] + 127) / 255) as u8;
            [mal(0), mal(1), mal(2), p[3]]
        })
    };
    for (name, json) in &gegenstaende().farbe {
        let ziel = format!("item/{name}");
        if !name.ends_with("_spawn_egg") || !kennt(Sorte::Textur, &ziel, 21) || w.hat(&ziel) {
            continue;
        }
        let farben: Vec<u32> = serde_json::from_str::<Value>(json)
            .ok()
            .and_then(|w| {
                let liste = w.as_array()?;
                Some(
                    liste
                        .iter()
                        .filter_map(|f| f.get("value")?.as_i64())
                        .map(|v| v as u32)
                        .collect(),
                )
            })
            .unwrap_or_default();
        if let [grund, oben] = farben[..] {
            let mut bild = gefaerbt(&ei, grund);
            bild.darueber(&gefaerbt(&flecken, oben));
            w.zeichnen(&ziel, bild, Spur::Gezeichnet);
        }
    }
    w.entfernen(EI);
    w.entfernen(FLECKEN);
}

fn eier_zurueck(w: &mut Wandel) {
    let eigene = |p: &String| {
        p.starts_with("assets/minecraft/textures/item/") && p.ends_with("_spawn_egg.png")
    };
    if w.alt.keys().any(eigene) {
        w.stand.hinweise.insert(
            "Vor 1.21.5 zeichnete das Spiel alle Spawn-Eier aus einem gemeinsamen, eingefärbten \
             Bild. Die einzelnen Spawn-Eier des Packs haben dort keinen Platz."
                .into(),
        );
    }
}

/// Seit 1.21.5 haben Kühe eine Schnauze als eigenen Quader und beide Tiere ein höheres Bild.
fn tiere(w: &mut Wandel, vor: bool) {
    let schnauze: [(Feld, Feld); 6] = [
        ((7, 11, 6, 3), (2, 34, 6, 3)),
        ((7, 11, 6, 1), (2, 33, 6, 1)),
        ((7, 13, 6, 1), (8, 33, 6, 1)),
        ((7, 11, 1, 3), (1, 34, 1, 3)),
        ((12, 11, 1, 3), (8, 34, 1, 3)),
        ((7, 11, 6, 3), (9, 34, 6, 3)),
    ];
    for (alt, neu, kuh) in [
        ("entity/cow/cow", "entity/cow/temperate_cow", true),
        ("entity/cow/red_mooshroom", "entity/cow/red_mooshroom", true),
        (
            "entity/cow/brown_mooshroom",
            "entity/cow/brown_mooshroom",
            true,
        ),
        ("entity/pig/pig", "entity/pig/temperate_pig", false),
        (
            "entity/pig/pig_saddle",
            "entity/equipment/pig_saddle/saddle",
            false,
        ),
    ] {
        let (von, nach) = if vor { (alt, neu) } else { (neu, alt) };
        let Some(b) = w.bild(von) else {
            continue;
        };
        let vorher = Blatt {
            bild: (*b).clone(),
            ganz: 64,
            maske: false,
        };
        let hoehe = if vor { b.breite } else { b.breite / 2 };
        let mut blatt = Blatt {
            bild: b.ausschnitt(0, 0, b.breite, hoehe),
            ganz: 64,
            maske: false,
        };
        if kuh && vor {
            for (quelle, ziel) in schnauze {
                blatt.setzen(&vorher.holen(quelle), ziel);
            }
        } else if kuh && vorher.sichtbar(schnauze[0].1) {
            blatt.setzen(&vorher.holen(schnauze[0].1), schnauze[0].0);
        }
        w.zeichnen(nach, blatt.bild, Spur::Angepasst);
        if von != nach {
            w.entfernen(von);
        }
    }
}

pub fn texturen(w: &mut Wandel, sprung: usize, vor: bool) {
    if vor {
        zusatzdaten(w, sprung);
    }
    match (sprung, vor) {
        (0, true) => {
            zeiger_vor(w, "clock", 64);
            zeiger_vor(w, "compass", 32);
            redstone_vor(w);
            fenster_vor(w);
            bossbalken(w, true);
            w.verloren("entity/zombie/zombie_villager", NEUES_MODELL);
        }
        (0, false) => {
            zeiger_zurueck(w, "clock", 64);
            zeiger_zurueck(w, "compass", 32);
            redstone_zurueck(w);
            fenster_zurueck(w);
            bossbalken(w, false);
            w.verloren("entity/zombie_villager/zombie_villager", NEUES_MODELL);
        }
        (1, _) => pferd(w, vor),
        (2, true) => bett(w),
        (3, _) => {
            wasser(w, vor);
            partikel(w, vor);
            if vor && let Some(l) = w.stand.luecken.get_mut(&texturpfad(KARTE)) {
                (l.fehlend, l.alle) = (kartenzeichen(27), 27);
            }
        }
        (5, _) => kisten(w, vor),
        (8, true) => eisherzen(w),
        (9, _) => schmaler_grund(w, vor),
        (13, _) => titel(w, vor),
        (14, false) => symbolknoepfe(w),
        (18, true) => pfeile(w),
        (19, false) => pferdefelder(w),
        (24, _) => {
            effektgrund(w, vor);
            pferdeleder(w, vor);
        }
        (20, true) => {
            eier_vor(w);
            tiere(w, true);
            saettel(w, true);
        }
        (20, false) => {
            eier_zurueck(w);
            tiere(w, false);
            saettel(w, false);
        }
        _ => {}
    }
    for (bei, namen, grund) in AUFBAU {
        if *bei == sprung {
            for n in *namen {
                w.verloren(n, grund);
            }
        }
    }
}

const NEUES_MODELL: &str = "das Modell im Spiel ist in dieser Version anders aufgebaut";

/// Texturen, deren Modell im Spiel neu gebaut wurde. Eine alte Textur säße dort falsch.
const AUFBAU: &[(usize, &[&str], &str)] = &[
    (0, &["entity/boat"], NEUES_MODELL),
    (
        3,
        &[
            "entity/horse/donkey",
            "entity/horse/mule",
            "entity/horse/horse_black",
            "entity/horse/horse_brown",
            "entity/horse/horse_chestnut",
            "entity/horse/horse_creamy",
            "entity/horse/horse_darkbrown",
            "entity/horse/horse_gray",
            "entity/horse/horse_white",
            "entity/horse/horse_skeleton",
            "entity/horse/horse_zombie",
            "entity/horse/horse_markings_blackdots",
            "entity/horse/horse_markings_white",
            "entity/horse/horse_markings_whitedots",
            "entity/horse/horse_markings_whitefield",
            "entity/horse/armor/horse_armor_diamond",
            "entity/horse/armor/horse_armor_gold",
            "entity/horse/armor/horse_armor_iron",
        ],
        NEUES_MODELL,
    ),
    (
        4,
        &[
            "entity/villager/villager",
            "entity/villager/butcher",
            "entity/villager/farmer",
            "entity/villager/librarian",
            "entity/villager/priest",
            "entity/villager/smith",
            "entity/zombie_villager/zombie_villager",
            "entity/zombie_villager/zombie_butcher",
            "entity/zombie_villager/zombie_farmer",
            "entity/zombie_villager/zombie_librarian",
            "entity/zombie_villager/zombie_priest",
            "entity/zombie_villager/zombie_smith",
            "gui/container/villager",
        ],
        NEUES_MODELL,
    ),
    (
        11,
        &["entity/illager/vex", "entity/illager/vex_charging"],
        NEUES_MODELL,
    ),
    (15, &["entity/bat"], NEUES_MODELL),
    (19, &["entity/slime/magmacube"], NEUES_MODELL),
];

// --- Dateien außerhalb der Texturen ---

fn umbenennen(stand: &mut Stand, von: &str, nach: String) {
    if let Some(i) = stand.dateien.remove(von) {
        let spur = stand.spur.remove(von).unwrap_or(Spur::Umbenannt);
        stand.spur.insert(nach.clone(), spur);
        if let Some(l) = stand.luecken.remove(von) {
            stand.luecken.insert(nach.clone(), l);
        }
        stand.dateien.entry(nach).or_insert(i);
    }
}

/// Seit 1.11 lädt das Spiel nur noch kleingeschriebene Dateinamen.
fn kleinschreiben(stand: &mut Stand) {
    let gross = |t: &str| t.chars().any(|c| c.is_ascii_uppercase());
    let pfade: Vec<String> = stand.dateien.keys().cloned().collect();
    for pfad in pfade {
        match stand.dateien.get(&pfad) {
            Some(Inhalt::Json(d, _)) => {
                let mut wert = d.wert.clone();
                let kaputt = d.schon_kaputt;
                if verweise::besuchen(&mut wert, ordner(&pfad), &mut |_, n| {
                    gross(n).then(|| n.to_ascii_lowercase())
                }) {
                    stand.json_setzen(pfad.clone(), wert, kaputt);
                }
            }
            Some(Inhalt::Roh(daten)) if pfad.ends_with(".properties") => {
                if let Ok(text) = std::str::from_utf8(daten) {
                    let neu: String = text
                        .split_inclusive('\n')
                        .map(|z| match z.split_once('=') {
                            Some((k, w))
                                if ["texture", "source", "model", "matchTiles", "tiles"]
                                    .iter()
                                    .any(|v| k.trim().starts_with(v)) =>
                            {
                                format!("{k}={}", w.to_ascii_lowercase())
                            }
                            _ => z.to_string(),
                        })
                        .collect();
                    if neu != text {
                        let neu = Inhalt::Roh(Rc::new(neu.into_bytes()));
                        stand.dateien.insert(pfad.clone(), neu);
                    }
                }
            }
            _ => {}
        }
        if pfad.starts_with("assets/") && gross(&pfad) {
            umbenennen(stand, &pfad, pfad.to_ascii_lowercase());
        }
    }
}

fn ohne_legacy_unicode(stand: &mut Stand) {
    for (pfad, d) in stand.json_in(verweise::Ordner::Schrift) {
        let mut wert = d.wert.clone();
        if let Some(Value::Array(a)) = wert.get_mut("providers") {
            a.retain(|p| {
                let art = p.get("type").and_then(Value::as_str).unwrap_or("");
                art.trim_start_matches("minecraft:") != "legacy_unicode"
            });
        }
        if wert != d.wert {
            stand.json_setzen(pfad, wert, d.schon_kaputt);
        }
    }
}

/// In diesen Sprüngen blieben die Shader des Spiels gleich.
const SHADER_GLEICH: [usize; 5] = [4, 11, 14, 19, 22];

pub fn dateien(stand: &mut Stand, sprung: usize, vor: bool) {
    if (sprung, vor) == (1, true) {
        kleinschreiben(stand);
    }
    if (sprung, vor) == (13, true) {
        ohne_legacy_unicode(stand);
    }
    let pfade: Vec<String> = stand.dateien.keys().cloned().collect();
    for pfad in pfade {
        let Some((raum, art, rest)) = zerlegen(&pfad) else {
            continue;
        };
        match art {
            "lang" if (sprung, vor) == (1, false) => {
                let name = rest.trim_end_matches(".lang");
                if let Some((a, b)) = name.split_once('_') {
                    let neu = format!("assets/{raum}/lang/{a}_{}.lang", b.to_ascii_uppercase());
                    if neu != pfad {
                        umbenennen(stand, &pfad, neu);
                    }
                }
            }
            "lang" if sprung == 3 => stand.weglassen(
                &pfad,
                "seit 1.13 haben Übersetzungen ein anderes Format und andere Schlüssel",
            ),
            "shaders" | "post_effect"
                if raum == "minecraft" && !SHADER_GLEICH.contains(&sprung) =>
            {
                stand.weglassen(
                    &pfad,
                    "Shader sind fest an ihre Spielversion gebunden und lassen sich nicht umrechnen",
                );
            }
            "equipment" if (sprung, vor) == (19, false) => {
                umbenennen(
                    stand,
                    &pfad,
                    format!("assets/{raum}/models/equipment/{rest}"),
                );
            }
            "models" if rest.starts_with("equipment/") && sprung == 19 && vor => {
                umbenennen(stand, &pfad, format!("assets/{raum}/{rest}"));
            }
            "models" if rest.starts_with("equipment/") && (sprung, vor) == (18, false) => {
                stand.weglassen(
                    &pfad,
                    "vor 1.21.2 ließ sich das Aussehen von Rüstung nicht so festlegen",
                );
            }
            "sounds.json" if sprung == 0 => {
                stand.hinweise.insert(
                    "Viele Geräusche heißen vor und nach 1.9 anders. Die Datei sounds.json ist \
                     unverändert übernommen."
                        .into(),
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muster(breite: u32, hoehe: u32) -> Bild {
        let mut b = Bild::leer(breite, hoehe);
        for y in 0..hoehe {
            for x in 0..breite {
                b.setze_punkt(x, y, [x as u8, y as u8, (x * y) as u8, 255]);
            }
        }
        b
    }

    #[test]
    fn wenden_hebt_sich_auf() {
        for (b, ganz, teile) in [
            (muster(64, 64), 64, &TRUHE),
            (muster(256, 128), 128, &DOPPELT),
        ] {
            let einmal = gewendet(&b, ganz, teile);
            assert_eq!(
                gewendet(&gewendet(&einmal, ganz, teile), ganz, teile).rgba,
                einmal.rgba
            );
        }
    }

    #[test]
    fn blatt_rechnet_in_originalmassen() {
        let mut b = Blatt {
            bild: muster(512, 512),
            ganz: 256,
            maske: false,
        };
        assert_eq!(b.lage((7, 17, 18, 18)), (14, 34, 36, 36));
        b.kopieren((0, 0, 2, 2), 10, 10);
        assert_eq!(b.bild.punkt(21, 21), [1, 1, 1, 255]);
        b.leeren((10, 10, 2, 2));
        assert!(!b.sichtbar((10, 10, 2, 2)));
    }
}
