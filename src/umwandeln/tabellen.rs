//! Die Umwandlungstabellen. Erzeugt von `werkzeug/tabellen.py`.
//!
//! Ein Sprung `i` führt von der Stufe `i` zur Stufe `i + 1`, siehe `versionen::VERSIONEN`.

use super::flaeche::Dreh;
use crate::versionen::VERSIONEN;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const TEXTUREN: &str = include_str!("../tabellen/texturen.txt");
const ZUSCHNITT: &str = include_str!("../tabellen/zuschnitt.txt");
const NAMEN: &str = include_str!("../tabellen/namen.txt");
const MODELLE: &str = include_str!("../tabellen/modelle.txt");
const ZUSTAND: &str = include_str!("../tabellen/zustand.txt");
const BEDINGUNGEN: &str = include_str!("../tabellen/bedingungen.txt");
const GEGENSTAENDE: &str = include_str!("../tabellen/gegenstaende.txt");

/// Umbenennungen eines Sprungs, Pfade ohne Endung.
#[derive(Default)]
pub struct Paare {
    pub umbenennen: Vec<(&'static str, &'static str)>,
    /// Neue Dateien, die mit dem Inhalt einer anderen begonnen haben.
    pub kopieren: Vec<(&'static str, &'static str)>,
}

fn abschnitte(text: &'static str) -> Vec<(usize, Vec<&'static str>)> {
    let mut aus: Vec<(usize, Vec<&'static str>)> = Vec::new();
    for zeile in text.lines().filter(|z| !z.is_empty()) {
        if let Some(nummer) = zeile.strip_prefix('@') {
            aus.push((nummer.parse().unwrap_or(usize::MAX), Vec::new()));
        } else if let Some((_, z)) = aus.last_mut() {
            z.push(zeile);
        }
    }
    aus
}

fn paare_aus(text: &'static str) -> Vec<Paare> {
    let mut aus: Vec<Paare> = Vec::new();
    aus.resize_with(VERSIONEN.len(), Paare::default);
    for (i, zeilen) in abschnitte(text) {
        for z in zeilen {
            let (kopie, z) = match z.strip_prefix("+ ") {
                Some(z) => (true, z),
                None => (false, z),
            };
            if let Some(p) = z.split_once(' ') {
                if kopie {
                    aus[i].kopieren.push(p);
                } else {
                    aus[i].umbenennen.push(p);
                }
            }
        }
    }
    aus
}

pub fn texturen(sprung: usize) -> &'static Paare {
    static T: OnceLock<Vec<Paare>> = OnceLock::new();
    &T.get_or_init(|| paare_aus(TEXTUREN))[sprung]
}

/// Umbenennungen von Modellen (`block/…`, `item/…`), Zuständen (`S:…`) und Gegenständen (`J:…`).
/// Steht als neuer Name nur ein Strich, passen die Zustände nicht zusammen.
pub fn modelle(sprung: usize) -> &'static Paare {
    static T: OnceLock<Vec<Paare>> = OnceLock::new();
    &T.get_or_init(|| paare_aus(MODELLE))[sprung]
}

type Eigenschaften = Vec<(&'static str, &'static str)>;

/// Wie sich eine Zustandsdatei beim Sprung auf 1.13 verändert hat.
pub struct Regel {
    pub alt: &'static str,
    pub alt_bedingung: Eigenschaften,
    pub neu: &'static str,
    pub neu_bedingung: Eigenschaften,
    /// Zusätzliche Drehung um die Hochachse in Grad.
    pub dreh: i64,
}

#[derive(Default)]
pub struct Zustandsregeln {
    pub regeln: Vec<Regel>,
    /// Alle Schlüssel, die eine Datei bis 1.12 vollständig enthalten muss.
    pub schluessel: HashMap<&'static str, Vec<String>>,
}

fn mit_bedingung(text: &'static str) -> (&'static str, Eigenschaften) {
    let Some((name, rest)) = text.split_once('[') else {
        return (text, Vec::new());
    };
    let teile = rest.trim_end_matches(']').split(',');
    let paare = teile.map(|t| t.split_once('=').unwrap_or((t, "")));
    (name, paare.collect())
}

pub fn zustandsregeln() -> &'static Zustandsregeln {
    static T: OnceLock<Zustandsregeln> = OnceLock::new();
    T.get_or_init(|| {
        let mut aus = Zustandsregeln::default();
        for zeile in ZUSTAND.lines().filter(|z| !z.is_empty()) {
            let mut t = zeile.split(' ');
            let erstes = t.next().unwrap_or("");
            let zweites = t.next().unwrap_or("");
            if erstes == "*" || erstes == "=" {
                let mut liste: Vec<String> = Vec::new();
                if erstes == "=" {
                    liste.extend(zweites.split('|').map(str::to_string));
                } else {
                    liste.push(String::new());
                    for (k, werte) in zweites.split(',').filter_map(|e| e.split_once('=')) {
                        let mut neu = Vec::new();
                        for davor in &liste {
                            for w in werte.split('/') {
                                let komma = if davor.is_empty() { "" } else { "," };
                                neu.push(format!("{davor}{komma}{k}={w}"));
                            }
                        }
                        liste = neu;
                    }
                }
                for name in t {
                    aus.schluessel.insert(name, liste.clone());
                }
                continue;
            }
            let (alt, alt_bedingung) = mit_bedingung(erstes);
            let (neu, neu_bedingung) = mit_bedingung(zweites);
            aus.regeln.push(Regel {
                alt,
                alt_bedingung,
                neu,
                neu_bedingung,
                dreh: t.next().and_then(|d| d.parse().ok()).unwrap_or(0),
            });
        }
        aus
    })
}

/// Je Gegenstand die Modelle, die bis 1.21.3 unter einer Bedingung galten.
pub type Bedingungen = Vec<(&'static str, Vec<(Eigenschaftswerte, &'static str)>)>;
type Eigenschaftswerte = Vec<(&'static str, f64)>;

pub fn bedingungen() -> &'static Bedingungen {
    static T: OnceLock<Bedingungen> = OnceLock::new();
    T.get_or_init(|| {
        let mut aus = Bedingungen::new();
        for zeile in BEDINGUNGEN.lines() {
            let mut t = zeile.split(' ');
            let name = t.next().unwrap_or("");
            let faelle = t.filter_map(|f| f.split_once('=')).map(|(wenn, modell)| {
                let paare = wenn.split(',').filter_map(|p| p.split_once(':'));
                let werte = paare.filter_map(|(k, w)| Some((k, w.parse().ok()?)));
                (werte.collect(), modell)
            });
            aus.push((name, faelle.collect()));
        }
        aus
    })
}

/// Was das Spiel ab 1.21.4 über die Darstellung von Gegenständen weiß.
#[derive(Default)]
pub struct Gegenstaende {
    /// Gegenstände, die nicht das gleichnamige Modell aus `item/` benutzen.
    pub fremd: HashSet<&'static str>,
    /// Werden wie ein Werkzeug gehalten.
    pub werkzeug: HashSet<&'static str>,
    /// Einfärbung als JSON-Text.
    pub farbe: HashMap<&'static str, &'static str>,
}

pub fn gegenstaende() -> &'static Gegenstaende {
    static T: OnceLock<Gegenstaende> = OnceLock::new();
    T.get_or_init(|| {
        let mut aus = Gegenstaende::default();
        for zeile in GEGENSTAENDE.lines() {
            let mut t = zeile.split(' ');
            match t.next() {
                Some("fremd") => aus.fremd.extend(t),
                Some("werkzeug") => aus.werkzeug.extend(t),
                Some("farbe") => {
                    let farbe = t.next().unwrap_or("[]");
                    aus.farbe.extend(t.map(|n| (n, farbe)));
                }
                _ => {}
            }
        }
        aus
    })
}

/// Ein Rechteck im Sammelbild. Alle Maße gelten für die Größe `ganz`, das Bild selbst darf feiner sein.
#[derive(Clone, Debug)]
pub struct Kasten {
    pub x: u32,
    pub y: u32,
    pub b: u32,
    pub h: u32,
    pub ganz: (u32, u32),
    /// Wohin der Ausschnitt im Einzelbild kommt.
    pub nach: (u32, u32),
    pub dreh: Vec<Dreh>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Art {
    Schlicht,
    /// Das Einzelbild behält die Größe des Sammelbilds, nur der Kasten ist gefüllt.
    Freigestellt,
    /// Mittig auf ein Quadrat aufgefüllt.
    Quadrat,
    /// Aus Bildern nebeneinander werden Bilder untereinander.
    Streifen(u32),
    /// In eine größere Fläche gesetzt: Maße vorher, Versatz, Maße nachher.
    Rand([u32; 6]),
}

#[derive(Debug)]
pub struct Teil {
    pub name: &'static str,
    pub b: u32,
    pub h: u32,
    pub kaesten: Vec<Kasten>,
    pub art: Art,
    pub meta: Option<&'static str>,
    /// Erst ab dieser Stufe war das Teil im Sammelbild.
    pub ab: usize,
}

#[derive(Debug)]
pub struct Sammelbild {
    pub name: &'static str,
    pub teile: Vec<Teil>,
}

impl Sammelbild {
    /// Nur umbenannt, nicht zerschnitten.
    pub fn nur_verschoben(&self) -> bool {
        self.teile.iter().all(|t| {
            t.art == Art::Schlicht
                && t.kaesten.len() == 1
                && t.kaesten[0].ganz == (t.kaesten[0].b, t.kaesten[0].h)
                && t.kaesten[0].dreh.is_empty()
        })
    }
}

fn zahlen(teile: &[&str]) -> Vec<u32> {
    teile.iter().filter_map(|t| t.parse().ok()).collect()
}

fn zuschnitt_lesen() -> Vec<Vec<Sammelbild>> {
    let mut aus: Vec<Vec<Sammelbild>> = Vec::new();
    aus.resize_with(VERSIONEN.len(), Vec::new);
    for (i, zeilen) in abschnitte(ZUSCHNITT) {
        let liste = &mut aus[i];
        for z in zeilen {
            if let Some(name) = z.strip_prefix('<') {
                // Derselbe Name darf mehrmals vorkommen, das letzte Element nimmt neue Teile auf.
                if let Some(n) = liste.iter().position(|s| s.name == name) {
                    let s = liste.remove(n);
                    liste.push(s);
                } else {
                    liste.push(Sammelbild {
                        name,
                        teile: Vec::new(),
                    });
                }
                continue;
            }
            let Some(sammel) = liste.last_mut() else {
                continue;
            };
            if let Some(z) = z.strip_prefix('|') {
                let t: Vec<&str> = z.split(' ').collect();
                let n = zahlen(&t[..8]);
                let dreh = t[8].chars().filter_map(|c| match c {
                    'v' => Some(Dreh::Kopf),
                    'h' => Some(Dreh::Seite),
                    '1' => Some(Dreh::Viertel(1)),
                    '2' => Some(Dreh::Viertel(2)),
                    '3' => Some(Dreh::Viertel(3)),
                    _ => None,
                });
                if let Some(teil) = sammel.teile.last_mut() {
                    teil.kaesten.push(Kasten {
                        x: n[0],
                        y: n[1],
                        b: n[2],
                        h: n[3],
                        ganz: (n[4], n[5]),
                        nach: (n[6], n[7]),
                        dreh: dreh.collect(),
                    });
                }
                continue;
            }
            let (mehrteilig, z) = match z.strip_prefix('>') {
                Some(z) => (true, z),
                None => (false, z),
            };
            let t: Vec<&str> = z.split(' ').collect();
            let anzahl = if mehrteilig { 2 } else { 6 };
            let n = zahlen(&t[1..=anzahl]);
            let mut teil = Teil {
                name: t[0],
                b: n[0],
                h: n[1],
                kaesten: Vec::new(),
                art: Art::Schlicht,
                meta: None,
                ab: 0,
            };
            if !mehrteilig {
                (teil.b, teil.h) = (n[2], n[3]);
                teil.kaesten.push(Kasten {
                    x: n[0],
                    y: n[1],
                    b: n[2],
                    h: n[3],
                    ganz: (n[4], n[5]),
                    nach: (0, 0),
                    dreh: Vec::new(),
                });
            }
            for zusatz in &t[anzahl + 1..] {
                match zusatz.split_once('=') {
                    Some(("meta", m)) => teil.meta = Some(m),
                    Some(("ab", n)) => teil.ab = n.parse().unwrap_or(0),
                    Some(("streifen", n)) => teil.art = Art::Streifen(n.parse().unwrap_or(1)),
                    Some(("rand", n)) => {
                        let n = zahlen(&n.split(',').collect::<Vec<_>>());
                        if let Ok(n) = n.try_into() {
                            teil.art = Art::Rand(n);
                        }
                    }
                    _ if *zusatz == "clip" => teil.art = Art::Freigestellt,
                    _ if *zusatz == "quad" => teil.art = Art::Quadrat,
                    _ => {}
                }
            }
            sammel.teile.push(teil);
        }
    }
    aus
}

pub fn zuschnitt(sprung: usize) -> &'static [Sammelbild] {
    static T: OnceLock<Vec<Vec<Sammelbild>>> = OnceLock::new();
    &T.get_or_init(zuschnitt_lesen)[sprung]
}

/// Welche Dateien das Spiel in welcher Stufe selbst mitbringt.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sorte {
    Textur,
    /// Modelle, mit `block/` oder `item/` davor.
    Modell,
    Zustand,
    /// Gegenstandsbeschreibungen im Ordner `items`, seit 1.21.4.
    Gegenstand,
}

type Verzeichnis = HashMap<(Sorte, String), u32>;

fn verzeichnis() -> &'static Verzeichnis {
    static T: OnceLock<Verzeichnis> = OnceLock::new();
    T.get_or_init(|| {
        let mut aus = HashMap::new();
        for zeile in NAMEN.lines() {
            let mut t = zeile.split(' ');
            let (Some(art), Some(ordner), Some(bereiche)) = (t.next(), t.next(), t.next()) else {
                continue;
            };
            let mut maske = 0u32;
            for b in bereiche.split(',') {
                if let Some((von, bis)) = b.split_once('-')
                    && let (Ok(von), Ok(bis)) = (von.parse::<u32>(), bis.parse::<u32>())
                {
                    for n in von..=bis {
                        maske |= 1 << n;
                    }
                }
            }
            let (sorte, vorn) = match art {
                "T" => (Sorte::Textur, ""),
                "B" => (Sorte::Modell, "block/"),
                "I" => (Sorte::Modell, "item/"),
                "S" => (Sorte::Zustand, ""),
                _ => (Sorte::Gegenstand, ""),
            };
            let vorn = if ordner == "." {
                vorn.to_string()
            } else {
                format!("{vorn}{ordner}/")
            };
            for name in t {
                *aus.entry((sorte, format!("{vorn}{name}"))).or_default() |= maske;
            }
        }
        aus
    })
}

/// Bit `n` ist gesetzt, wenn die Stufe `n` diese Datei kennt.
pub fn stufen(sorte: Sorte, name: &str) -> u32 {
    verzeichnis()
        .get(&(sorte, name.to_string()))
        .copied()
        .unwrap_or(0)
}

pub fn kennt(sorte: Sorte, name: &str, stufe: usize) -> bool {
    stufen(sorte, name) >> stufe & 1 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabellen_sind_vollstaendig_lesbar() {
        let mut teile = 0;
        for i in 0..VERSIONEN.len() - 1 {
            for s in zuschnitt(i) {
                assert!(!s.teile.is_empty(), "{} hat keine Teile", s.name);
                for t in &s.teile {
                    teile += 1;
                    assert!(!t.kaesten.is_empty(), "{} ist leer", t.name);
                    for k in &t.kaesten {
                        assert!(k.b > 0 && k.h > 0 && k.ganz.0 >= k.b, "{}", t.name);
                    }
                    if let Some(m) = t.meta {
                        serde_json::from_str::<serde_json::Value>(m).unwrap();
                    }
                }
            }
        }
        // Ausgezählt: Zeilen der Tabelle, die ein Teil beschreiben.
        assert_eq!(teile, 872);
        assert!(texturen(3).umbenennen.len() > 800);
    }

    #[test]
    fn regeln_und_gegenstaende_sind_lesbar() {
        let r = zustandsregeln();
        assert!(r.regeln.len() > 200);
        assert_eq!(r.schluessel["acacia_door"].len(), 32);
        assert_eq!(r.schluessel["item_frame"], ["map", "normal"]);
        assert!(r.regeln.iter().any(|r| r.dreh == 270));
        for (name, farbe) in &gegenstaende().farbe {
            serde_json::from_str::<serde_json::Value>(farbe).unwrap();
            assert!(kennt(Sorte::Gegenstand, name, 20), "{name}");
        }
        assert!(gegenstaende().werkzeug.contains("diamond_sword"));
    }

    #[test]
    fn jede_umbenennung_passt_zu_den_dateilisten() {
        for i in 0..VERSIONEN.len() - 1 {
            let p = texturen(i);
            for (alt, neu) in p.umbenennen.iter().chain(&p.kopieren) {
                assert!(kennt(Sorte::Textur, alt, i), "{alt} fehlt in Stufe {i}");
                assert!(
                    kennt(Sorte::Textur, neu, i + 1),
                    "{neu} fehlt nach Sprung {i}"
                );
            }
            for s in zuschnitt(i).iter().filter(|s| !s.name.contains(':')) {
                // Das Bett ist das einzige Sammelbild, das neuer ist als seine Einzelbilder.
                let da = if i == 2 { i + 1 } else { i };
                assert!(
                    kennt(Sorte::Textur, s.name, da),
                    "{} fehlt in Stufe {da}",
                    s.name
                );
            }
        }
    }
}
