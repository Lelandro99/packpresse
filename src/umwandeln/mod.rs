//! Bringt ein Pack in eine andere Spielversion.
//!
//! Zwischen je zwei benachbarten Stufen liegt ein „Sprung“. Eine Umwandlung geht alle Sprünge
//! nacheinander, vorwärts oder rückwärts. Jeder Sprung liest nur aus dem Zustand davor,
//! deshalb können sich vertauschte Namen nicht gegenseitig überschreiben.

pub mod flaeche;
pub mod modelle;
pub mod optifine;
pub mod schnitt;
pub mod sonder;
pub mod tabellen;
pub mod verweise;
pub mod zeichen;
pub mod zustand;

use crate::bild::{self, Bild, Gelesen};
use crate::versionen::{VERSIONEN, label};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use tabellen::{Sorte, kennt, stufen};
use verweise::{Art, Ordner, name_aus, ordner, pfad_zu, zerlegen};

/// Eine JSON-Datei samt ihren Verweisen.
pub struct Dok {
    pub wert: Value,
    pub verweise: Vec<(Art, String)>,
    /// Schon im gelieferten Pack zeigte ein Verweis ins Leere.
    pub schon_kaputt: bool,
}

#[derive(Clone)]
pub enum Inhalt {
    Roh(Rc<Vec<u8>>),
    Bild(Rc<Bild>),
    /// Die Rohdaten gelten, solange sich nichts geändert hat.
    Json(Rc<Dok>, Option<Rc<Vec<u8>>>),
}

pub type Dateien = BTreeMap<String, Inhalt>;

/// Ein weggelassenes Sammelbild: Name, die fehlenden Teile und die Zahl aller Teile.
type Fehlt = (String, Vec<&'static str>, usize);

/// Was mit einer Datei geschehen ist. Der größere Wert zählt.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Spur {
    Umbenannt,
    Angepasst,
    Geschnitten,
    Gezeichnet,
}

#[derive(Clone, Default, Debug)]
pub struct Umbau {
    pub umbenannt: usize,
    pub angepasst: usize,
    pub geschnitten: usize,
    pub gezeichnet: usize,
    /// Dateien, für die es in der Zielversion nichts Passendes gibt.
    pub ohne_gegenstueck: usize,
    /// Weggelassen, mit Grund.
    pub weg: Vec<(String, String)>,
    pub hinweise: Vec<String>,
    /// Sammelbilder, denen ohne Original-Spieldatei Teile fehlen.
    pub luecken: Vec<Fehlt>,
    /// So viele Bilder wurden mit Teilen aus der Original-Spieldatei ergänzt.
    pub ergaenzt: usize,
}

#[derive(Clone)]
pub struct Luecke {
    /// Gleich groß wie das Bild. Deckende Punkte fehlen, Rot nennt die Stufe, ab der sie gebraucht
    /// werden, Grün heißt: Dort steht schon ein schlichter Ersatz.
    pub maske: Rc<Bild>,
    pub fehlend: Vec<&'static str>,
    pub alle: usize,
}

#[derive(Clone)]
pub struct Stand {
    pub dateien: Dateien,
    pub ursprung: usize,
    pub stufe: usize,
    pub spur: HashMap<String, Spur>,
    pub luecken: HashMap<String, Luecke>,
    pub weg: Vec<(String, String)>,
    /// Die Stufe, in der ein Eintrag aus `weg` wegfiel.
    weg_stufe: Vec<usize>,
    /// Gegenstände, deren Bedingungen sich vor 1.21.4 nur zum Teil ausdrücken lassen.
    pub vereinfacht: BTreeSet<String>,
    /// Sammelbilder, in denen ein schlichter Ersatz für Nebensymbole steckt.
    pub ersetzt: BTreeSet<String>,
    pub hinweise: BTreeSet<String>,
}

pub fn texturpfad(name: &str) -> String {
    pfad_zu(name, "textures", ".png")
}

pub fn bild_lesen(inhalt: &Inhalt) -> Option<Rc<Bild>> {
    match inhalt {
        Inhalt::Bild(b) => Some(b.clone()),
        Inhalt::Roh(daten) => match bild::lesen(daten) {
            Ok(Gelesen::Bild(b)) => Some(Rc::new(b)),
            _ => None,
        },
        Inhalt::Json(..) => None,
    }
}

fn meta_lesen(inhalt: &Inhalt) -> Option<Value> {
    match inhalt {
        Inhalt::Roh(d) => serde_json::from_slice(d).ok(),
        _ => None,
    }
}

/// Ein Sprung bei der Arbeit: liest aus `alt`, merkt sich Änderungen und führt sie am Ende aus.
pub struct Wandel<'a> {
    pub alt: &'a Dateien,
    pub stand: &'a mut Stand,
    /// Die Stufe vor und nach dem Sprung.
    pub von: usize,
    pub nach: usize,
    weg: BTreeSet<String>,
    neu: Vec<Neu>,
}

struct Neu {
    pfad: String,
    inhalt: Inhalt,
    spur: Spur,
    luecke: Option<Luecke>,
    ersetzen: bool,
}

impl Wandel<'_> {
    pub fn hat(&self, name: &str) -> bool {
        self.alt.contains_key(&texturpfad(name))
    }

    /// Liest eine Textur aus dem Zustand vor dem Sprung.
    pub fn bild(&mut self, name: &str) -> Option<Rc<Bild>> {
        let pfad = texturpfad(name);
        let b = bild_lesen(self.alt.get(&pfad)?);
        if b.is_none() {
            self.verloren(name, "das Bild ist beschädigt oder in einem fremden Format");
        }
        b
    }

    pub fn meta(&self, name: &str) -> Option<Value> {
        meta_lesen(self.alt.get(&format!("{}.mcmeta", texturpfad(name)))?)
    }

    pub fn luecke(&self, name: &str) -> Option<Luecke> {
        self.stand.luecken.get(&texturpfad(name)).cloned()
    }

    /// Eine Textur, die in diesem Sprung schon gezeichnet wurde.
    pub fn frisch(&self, name: &str) -> Option<(Rc<Bild>, Option<Luecke>)> {
        let pfad = texturpfad(name);
        self.neu.iter().rev().find_map(|n| match &n.inhalt {
            Inhalt::Bild(b) if n.pfad == pfad => Some((b.clone(), n.luecke.clone())),
            _ => None,
        })
    }

    /// Nimmt eine Textur samt Zusatzdatei aus dem Pack.
    pub fn entfernen(&mut self, name: &str) {
        let pfad = texturpfad(name);
        self.weg.insert(format!("{pfad}.mcmeta"));
        self.weg.insert(pfad);
    }

    pub fn verloren(&mut self, name: &str, grund: &str) {
        let pfad = texturpfad(name);
        if self.alt.contains_key(&pfad) {
            self.stand.weg.push((pfad, grund.to_string()));
            self.entfernen(name);
        }
    }

    pub fn legen(&mut self, pfad: String, inhalt: Inhalt, spur: Spur, ersetzen: bool) {
        self.neu.push(Neu {
            pfad,
            inhalt,
            spur,
            luecke: None,
            ersetzen,
        });
    }

    /// Schreibt eine neue Textur und ersetzt dabei eine gleichnamige.
    pub fn zeichnen(&mut self, name: &str, b: Bild, spur: Spur) {
        self.zeichnen_mit_luecke(name, b, spur, None);
    }

    pub fn zeichnen_mit_luecke(&mut self, name: &str, b: Bild, spur: Spur, luecke: Option<Luecke>) {
        self.neu.push(Neu {
            pfad: texturpfad(name),
            inhalt: Inhalt::Bild(Rc::new(b)),
            spur,
            luecke,
            ersetzen: true,
        });
    }

    pub fn meta_schreiben(&mut self, name: &str, text: &str, ersetzen: bool) {
        self.legen(
            format!("{}.mcmeta", texturpfad(name)),
            Inhalt::Roh(Rc::new(text.as_bytes().to_vec())),
            Spur::Umbenannt,
            ersetzen,
        );
    }

    /// Übernimmt eine Textur unverändert unter anderem Namen. Mit `behalten` bleibt auch die alte.
    pub fn umziehen(&mut self, von: &str, nach: &str, behalten: bool) {
        let (a, b) = (texturpfad(von), texturpfad(nach));
        if !self.alt.contains_key(&a) {
            return;
        }
        for endung in ["", ".mcmeta"] {
            let quelle = format!("{a}{endung}");
            if let Some(inhalt) = self.alt.get(&quelle) {
                let spur = self.stand.spur.get(&quelle).copied();
                self.neu.push(Neu {
                    pfad: format!("{b}{endung}"),
                    inhalt: inhalt.clone(),
                    spur: spur.unwrap_or(Spur::Umbenannt).max(Spur::Umbenannt),
                    luecke: self.stand.luecken.get(&quelle).cloned(),
                    ersetzen: false,
                });
            }
        }
        if !behalten {
            self.entfernen(von);
        }
    }

    fn ausfuehren(self) {
        for pfad in &self.weg {
            self.stand.dateien.remove(pfad);
            self.stand.spur.remove(pfad);
            self.stand.luecken.remove(pfad);
        }
        for n in self.neu {
            if !n.ersetzen && self.stand.dateien.contains_key(&n.pfad) {
                continue;
            }
            match n.luecke {
                Some(l) => {
                    self.stand.luecken.insert(n.pfad.clone(), l);
                }
                None => {
                    self.stand.luecken.remove(&n.pfad);
                }
            }
            self.stand.spur.insert(n.pfad.clone(), n.spur);
            self.stand.dateien.insert(n.pfad, n.inhalt);
        }
    }
}

/// Neue Namen für Verweise in einem Sprung.
struct Karte {
    texturen: HashMap<&'static str, &'static str>,
    modelle: HashMap<&'static str, &'static str>,
    zustaende: Vec<(&'static str, &'static str)>,
    gegenstaende: Vec<(&'static str, &'static str)>,
    unvertraeglich: Vec<&'static str>,
    /// Nur wenn das Pack die Textur nicht selbst mitbringt.
    ersatz: HashMap<&'static str, &'static str>,
}

fn karte(sprung: usize, vor: bool) -> Karte {
    let seite = |(a, b): (&'static str, &'static str)| if vor { (a, b) } else { (b, a) };
    let mut k = Karte {
        texturen: HashMap::new(),
        modelle: HashMap::new(),
        zustaende: Vec::new(),
        gegenstaende: Vec::new(),
        unvertraeglich: Vec::new(),
        ersatz: HashMap::new(),
    };
    let t = tabellen::texturen(sprung);
    for &p in &t.umbenennen {
        let (a, b) = seite(p);
        k.texturen.entry(a).or_insert(b);
    }
    if !vor {
        for &(a, b) in &t.kopieren {
            k.ersatz.entry(b).or_insert(a);
        }
    }
    for s in tabellen::zuschnitt(sprung) {
        if s.nur_verschoben() && s.teile.len() == 1 {
            let (a, b) = seite((s.name, s.teile[0].name));
            k.texturen.entry(a).or_insert(b);
        }
    }
    for &(a, b) in &tabellen::modelle(sprung).umbenennen {
        if b == "-" {
            k.unvertraeglich.push(a.trim_start_matches("S:"));
        } else if let (Some(a), Some(b)) = (a.strip_prefix("S:"), b.strip_prefix("S:")) {
            k.zustaende.push(seite((a, b)));
        } else if let (Some(a), Some(b)) = (a.strip_prefix("J:"), b.strip_prefix("J:")) {
            k.gegenstaende.push(seite((a, b)));
        } else {
            let (a, b) = seite((a, b));
            k.modelle.entry(a).or_insert(b);
        }
    }
    k
}

/// Vor 1.13 hießen die Ordner `blocks` und `items`.
fn ordnername(name: &str, vor: bool) -> Option<String> {
    let paare = [("blocks/", "block/"), ("items/", "item/")];
    for (a, b) in paare {
        let (a, b) = if vor { (a, b) } else { (b, a) };
        if let Some(rest) = name.strip_prefix(a) {
            return Some(format!("{b}{rest}"));
        }
    }
    None
}

fn texturen_umbenennen(w: &mut Wandel, sprung: usize, vor: bool) {
    let t = tabellen::texturen(sprung);
    if vor {
        for &(a, b) in &t.umbenennen {
            w.umziehen(a, b, false);
        }
        for &(a, b) in &t.kopieren {
            w.umziehen(a, b, true);
        }
    } else {
        for &(a, b) in &t.umbenennen {
            w.umziehen(b, a, false);
        }
    }
    if sprung != 3 {
        return;
    }
    let namen: Vec<String> = w
        .alt
        .keys()
        .filter_map(|p| name_aus(p, "textures", ".png"))
        .filter(|n| !n.contains(':'))
        .collect();
    for name in namen {
        if w.weg.contains(&texturpfad(&name)) {
            continue;
        }
        if let Some(neu) = ordnername(&name, vor) {
            w.umziehen(&name, &neu, false);
        }
    }
}

/// Benennt Dateien um, deren Inhalt gleich bleibt: Modelle, Zustände, Gegenstände.
fn dateien_umbenennen(stand: &mut Stand, paare: &[(String, String)]) {
    let mut geholt = Vec::new();
    for (a, b) in paare {
        if let Some(inhalt) = stand.dateien.get(a) {
            geholt.push((b.clone(), inhalt.clone(), stand.spur.get(a).copied()));
        }
    }
    for (a, _) in paare {
        stand.dateien.remove(a);
        stand.spur.remove(a);
    }
    for (b, inhalt, spur) in geholt {
        if !stand.dateien.contains_key(&b) {
            let spur = spur.unwrap_or(Spur::Umbenannt).max(Spur::Umbenannt);
            stand.spur.insert(b.clone(), spur);
            stand.dateien.insert(b, inhalt);
        }
    }
}

/// Ob Zustandsdateien in dieser Stufe den Ordner `block/` weglassen.
fn ohne_ordner(stufe: usize) -> bool {
    stufe <= 3
}

fn json_anpassen(stand: &mut Stand, sprung: usize, vor: bool) {
    let k = karte(sprung, vor);
    for name in &k.unvertraeglich {
        let pfad = pfad_zu(name, "blockstates", ".json");
        if stand.dateien.remove(&pfad).is_some() {
            stand.weg.push((
                pfad,
                "der Block hat in der Zielversion andere Zustände".into(),
            ));
        }
    }
    let mut paare = Vec::new();
    for (a, b) in &k.modelle {
        paare.push((pfad_zu(a, "models", ".json"), pfad_zu(b, "models", ".json")));
    }
    paare.sort();
    if sprung != 3 {
        for (a, b) in &k.zustaende {
            paare.push((
                pfad_zu(a, "blockstates", ".json"),
                pfad_zu(b, "blockstates", ".json"),
            ));
        }
    }
    for (a, b) in &k.gegenstaende {
        paare.push((pfad_zu(a, "items", ".json"), pfad_zu(b, "items", ".json")));
    }
    dateien_umbenennen(stand, &paare);

    let modell = |n: &str| k.modelle.get(n).map(|s| s.to_string());
    let (kurz_vorher, kurz_nachher) = {
        let (a, b) = if vor {
            (sprung, sprung + 1)
        } else {
            (sprung + 1, sprung)
        };
        (ohne_ordner(a), ohne_ordner(b))
    };
    let mut geaendert = Vec::new();
    for (pfad, inhalt) in &stand.dateien {
        let Inhalt::Json(dok, _) = inhalt else {
            continue;
        };
        let umschreiben = |art: Art, name: &str| -> Option<String> {
            match art {
                Art::Textur => {
                    if let Some(neu) = k.texturen.get(name) {
                        return Some(neu.to_string());
                    }
                    if let Some(neu) = k.ersatz.get(name)
                        && !stand.dateien.contains_key(&texturpfad(name))
                    {
                        return Some(neu.to_string());
                    }
                    if sprung == 3 && !name.contains(':') {
                        return ordnername(name, vor);
                    }
                    None
                }
                Art::Modell => modell(name),
                Art::Zustandsmodell => {
                    let mut ganz = name.to_string();
                    if kurz_vorher {
                        ganz = match name.split_once(':') {
                            Some((r, n)) => format!("{r}:block/{n}"),
                            None => format!("block/{name}"),
                        };
                    }
                    let mut neu = modell(&ganz).unwrap_or(ganz);
                    if kurz_nachher {
                        neu = match neu.split_once(':') {
                            Some((r, n)) => {
                                format!("{r}:{}", n.strip_prefix("block/").unwrap_or(n))
                            }
                            None => neu.strip_prefix("block/").unwrap_or(&neu).to_string(),
                        };
                    }
                    Some(neu)
                }
            }
        };
        if !dok
            .verweise
            .iter()
            .any(|(art, n)| umschreiben(*art, n).is_some_and(|neu| neu != *n))
        {
            continue;
        }
        let mut wert = dok.wert.clone();
        if verweise::besuchen(&mut wert, ordner(pfad), &mut |a, n| umschreiben(a, n)) {
            geaendert.push((pfad.clone(), wert, dok.schon_kaputt));
        }
    }
    for (pfad, wert, kaputt) in geaendert {
        stand.json_setzen(pfad, wert, kaputt);
    }
}

impl Stand {
    pub fn json_setzen(&mut self, pfad: String, wert: Value, schon_kaputt: bool) {
        let dok = Dok {
            verweise: verweise::sammeln(&wert, ordner(&pfad)),
            wert,
            schon_kaputt,
        };
        let spur = self.spur.entry(pfad.clone()).or_insert(Spur::Angepasst);
        *spur = (*spur).max(Spur::Angepasst);
        self.dateien.insert(pfad, Inhalt::Json(Rc::new(dok), None));
    }

    pub fn weglassen(&mut self, pfad: &str, grund: &str) {
        if self.dateien.remove(pfad).is_some() {
            self.weg.push((pfad.to_string(), grund.to_string()));
        }
        self.spur.remove(pfad);
        self.luecken.remove(pfad);
    }

    /// Alle JSON-Dateien einer Art mit Pfad und Inhalt.
    pub fn json_in(&self, wo: Ordner) -> Vec<(String, Rc<Dok>)> {
        let mut aus = Vec::new();
        for (p, i) in &self.dateien {
            if let Inhalt::Json(d, _) = i
                && ordner(p) == wo
            {
                aus.push((p.clone(), d.clone()));
            }
        }
        aus
    }

    fn sprung(&mut self, sprung: usize, vor: bool) {
        let alt = self.dateien.clone();
        let (von, nach) = if vor {
            (sprung, sprung + 1)
        } else {
            (sprung + 1, sprung)
        };
        let mut w = Wandel {
            alt: &alt,
            stand: self,
            von,
            nach,
            weg: BTreeSet::new(),
            neu: Vec::new(),
        };
        // Neuere Versionen zerlegen Sammelbilder. Nur 1.12 fasste umgekehrt die Bettbilder zusammen.
        if vor != (sprung == 2) {
            schnitt::zerschneiden(&mut w, sprung);
        } else {
            schnitt::zusammensetzen(&mut w, sprung);
        }
        sonder::texturen(&mut w, sprung, vor);
        texturen_umbenennen(&mut w, sprung, vor);
        w.ausfuehren();
        optifine::anpassen(self, sprung, vor);
        if vor {
            zustand::anpassen(self, sprung, vor);
            json_anpassen(self, sprung, vor);
            modelle::anpassen(self, sprung, vor);
        } else {
            modelle::anpassen(self, sprung, vor);
            zustand::vorbereiten(self, sprung);
            json_anpassen(self, sprung, vor);
            zustand::anpassen(self, sprung, vor);
        }
        sonder::dateien(self, sprung, vor);
        self.weg_stufe.resize(self.weg.len(), von);
        self.stufe = nach;
    }
}

/// Löst einen Zustandsverweis zu einem vollen Modellnamen auf.
fn voller_name(art: Art, name: &str, stufe: usize) -> String {
    if art != Art::Zustandsmodell || !ohne_ordner(stufe) {
        return name.to_string();
    }
    match name.split_once(':') {
        Some((r, n)) => format!("{r}:block/{n}"),
        None => format!("block/{name}"),
    }
}

fn verweis_gueltig(dateien: &Dateien, art: Art, name: &str, stufe: usize) -> bool {
    let name = voller_name(art, name, stufe);
    if art == Art::Textur {
        return dateien.contains_key(&texturpfad(&name))
            || kennt(Sorte::Textur, &name, stufe)
            // Palettenbilder entstehen erst im Spiel, zum Beispiel für Rüstungsbesätze.
            || name.starts_with("trims/") || name.starts_with("trim/")
            || name == "missingno";
    }
    name.starts_with("builtin/")
        || dateien.contains_key(&pfad_zu(&name, "models", ".json"))
        || kennt(Sorte::Modell, &name, stufe)
}

fn hat_toten_verweis(dateien: &Dateien, dok: &Dok, stufe: usize) -> bool {
    dok.verweise
        .iter()
        .any(|(art, n)| !verweis_gueltig(dateien, *art, n, stufe))
}

/// Entfernt Einträge unter `overrides`, deren Modell im Ziel fehlt.
fn ohne_tote_zusatzmodelle(dateien: &Dateien, dok: &Dok, stufe: usize) -> Option<Value> {
    let mut wert = dok.wert.clone();
    let liste = wert.get_mut("overrides")?.as_array_mut()?;
    let vorher = liste.len();
    liste.retain(|e| {
        let name = e.get("model").and_then(Value::as_str);
        name.is_none_or(|n| {
            let n = n.trim_start_matches("minecraft:");
            verweis_gueltig(dateien, Art::Modell, n, stufe)
        })
    });
    if liste.len() == vorher {
        return None;
    }
    if liste.is_empty() {
        wert.as_object_mut()?.shift_remove("overrides");
    }
    Some(wert)
}

/// Lässt JSON-Dateien weg, die im Ziel auf etwas zeigen, das es dort nicht gibt.
fn verweise_pruefen(stand: &mut Stand) {
    loop {
        let mut tot = Vec::new();
        for (pfad, inhalt) in &stand.dateien {
            if let Inhalt::Json(dok, _) = inhalt
                && !dok.schon_kaputt
                && ordner(pfad) != Ordner::Atlas
                && hat_toten_verweis(&stand.dateien, dok, stand.stufe)
            {
                let rest = ohne_tote_zusatzmodelle(&stand.dateien, dok, stand.stufe);
                tot.push((pfad.clone(), rest));
            }
        }
        if tot.is_empty() {
            return;
        }
        for (pfad, rest) in tot {
            if let Some(wert) = rest {
                stand.json_setzen(pfad, wert, false);
                stand.hinweise.insert(
                    "Bei einigen Gegenständen entfallen Zusatzmodelle, die es in der Zielversion \
                     nicht gibt."
                        .into(),
                );
                continue;
            }
            stand.weglassen(
                &pfad,
                "zeigt auf Dateien, die es in der Zielversion nicht gibt",
            );
        }
    }
}

/// Ob andere Versionen diese Datei mitbringen, die Stufe `t` aber nicht.
fn fremd(sorte: Sorte, name: &str, t: usize) -> bool {
    let mut s = stufen(sorte, name);
    if s == 0 && sorte == Sorte::Textur {
        // Der Ordner heißt je nach Version anders, die Datei gab es dort trotzdem nie.
        let anders = ordnername(name, true).or_else(|| ordnername(name, false));
        s = anders.map_or(0, |n| stufen(sorte, &n));
    }
    if s == 0
        && sorte == Sorte::Modell
        && let Some(gegenstand) = name.strip_prefix("item/")
    {
        s = stufen(Sorte::Gegenstand, gegenstand);
    }
    s != 0 && s & (1 << t) == 0
}

/// Verfolgt eine JSON-Datei von der Stufe, in der sie wegfiel, bis ins Ziel und sagt, ob sie
/// dort einem Block oder Gegenstand entspricht. Eigene Dateien des Packs zählen immer.
fn gibt_es_im_ziel(pfad: &str, von: usize, ziel: usize) -> bool {
    let (sorte, name) = if let Some(n) = name_aus(pfad, "blockstates", ".json") {
        (Sorte::Zustand, n)
    } else if let Some(n) = name_aus(pfad, "models", ".json") {
        (Sorte::Modell, n)
    } else {
        return true;
    };
    if stufen(sorte, &name) == 0 && !fremd(sorte, &name, ziel) {
        return true;
    }
    let mut name = name;
    let mut stufe = von;
    while stufe != ziel {
        let vor = stufe < ziel;
        let nach = if vor { stufe + 1 } else { stufe - 1 };
        let k = karte(stufe.min(nach), vor);
        let neu = if sorte == Sorte::Modell {
            k.modelle.get(name.as_str()).copied()
        } else {
            let paar = k.zustaende.iter().find(|(a, _)| *a == name);
            paar.map(|(_, b)| *b)
        };
        if let Some(neu) = neu {
            name = neu.to_string();
        }
        stufe = nach;
    }
    kennt(sorte, &name, ziel)
}

/// Ob eine Beschreibungsdatei in der Stufe `t` ohne Wirkung ist.
fn wirkungslos(pfad: &str, inhalt: &Inhalt, t: usize) -> bool {
    let Some((_, art, _)) = verweise::zerlegen(pfad) else {
        return false;
    };
    let ab = match art {
        "font" if pfad.ends_with(".json") => 4,
        "particles" => 5,
        "atlases" => 12,
        "post_effect" => 19,
        "items" | "equipment" => 20,
        "waypoint_style" => 22,
        _ => 0,
    };
    if t < ab {
        return true;
    }
    // Partikel, deren Bilder alle aus anderen Versionen stammen, kennt das Ziel nicht.
    match inhalt {
        Inhalt::Json(dok, _) if art == "particles" => {
            !dok.verweise.is_empty() && dok.verweise.iter().all(|(_, n)| fremd(Sorte::Textur, n, t))
        }
        _ => false,
    }
}

/// Nimmt Dateien heraus, die nur andere Versionen kennen und die im Pack niemand benutzt.
fn unbekanntes_entfernen(stand: &mut Stand) -> usize {
    let t = stand.stufe;
    let mut anzahl = 0;
    loop {
        let mut benutzt: HashSet<String> = HashSet::new();
        for (pfad, inhalt) in &stand.dateien {
            if let Inhalt::Json(dok, _) = inhalt {
                for (art, n) in &dok.verweise {
                    let ziel = if *art == Art::Textur {
                        texturpfad(n)
                    } else {
                        pfad_zu(&voller_name(*art, n, t), "models", ".json")
                    };
                    if ziel != *pfad {
                        benutzt.insert(ziel);
                    }
                }
            }
        }
        let mut raus = Vec::new();
        for pfad in stand.dateien.keys() {
            if benutzt.contains(pfad) {
                continue;
            }
            let unnuetz = if let Some(n) = name_aus(pfad, "textures", ".png") {
                fremd(Sorte::Textur, &n, t)
            } else if let Some(n) = name_aus(pfad, "models", ".json") {
                fremd(Sorte::Modell, &n, t)
            } else if let Some(n) = name_aus(pfad, "blockstates", ".json") {
                fremd(Sorte::Zustand, &n, t)
            } else if let Some(n) = name_aus(pfad, "items", ".json") {
                fremd(Sorte::Gegenstand, &n, t)
            } else {
                false
            };
            if unnuetz {
                raus.push(pfad.clone());
            }
        }
        if raus.is_empty() {
            return anzahl;
        }
        anzahl += raus.len();
        for pfad in raus {
            stand.dateien.remove(&format!("{pfad}.mcmeta"));
            stand.luecken.remove(&pfad);
            stand.dateien.remove(&pfad);
        }
    }
}

/// Nennt höchstens drei Namen und zählt den Rest.
pub fn kurzliste(namen: &[&str]) -> String {
    let rest = match namen.len() {
        0..=3 => String::new(),
        n => format!(" und {} weitere", n - 3),
    };
    format!("{}{rest}", namen[..namen.len().min(3)].join(", "))
}

impl Umbau {
    /// Die weggelassenen Sammelbilder in Worten, ähnliche aus einem Ordner zusammengefasst.
    pub fn luecken_text(&self) -> Vec<String> {
        let ordner = |n: &str| {
            n.rsplit_once('/')
                .map_or(String::new(), |(o, _)| o.to_string())
        };
        let mut gruppen: BTreeMap<String, Vec<&Fehlt>> = BTreeMap::new();
        for l in &self.luecken {
            gruppen.entry(ordner(&l.0)).or_default().push(l);
        }
        let mut aus = Vec::new();
        for (ordner, bilder) in gruppen {
            if bilder.len() > 4 {
                let namen: Vec<&str> = bilder.iter().map(|l| teilname(&l.0)).collect();
                aus.push(format!(
                    "{} Bilder in {ordner} ({}): Dem Pack fehlen jeweils Teile davon",
                    namen.len(),
                    kurzliste(&namen)
                ));
                continue;
            }
            for (bild, fehlend, alle) in bilder {
                let namen: Vec<&str> = fehlend.iter().map(|n| teilname(n)).collect();
                let wort = if namen.len() == 1 { "fehlt" } else { "fehlen" };
                aus.push(format!(
                    "{bild}: Dem Pack {wort} {} von {alle} Teilen ({})",
                    namen.len(),
                    kurzliste(&namen)
                ));
            }
        }
        aus
    }
}

/// Der letzte Teil eines Bildnamens.
fn teilname(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Ergänzt Sammelbilder aus der Original-Spieldatei oder lässt sie weg, wenn Teile fehlen.
fn luecken_fuellen(stand: &mut Stand, original: Option<&Dateien>, umbau: &mut Umbau) {
    let mut offen: Vec<(String, Luecke)> = stand.luecken.drain().collect();
    offen.sort_by(|a, b| a.0.cmp(&b.0));
    let mut mit_ersatz = Vec::new();
    for (pfad, l) in offen {
        let gebraucht = l
            .maske
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0 && p[1] == 0 && usize::from(p[0]) <= stand.stufe);
        let Some(b) = stand.dateien.get(&pfad).and_then(bild_lesen) else {
            continue;
        };
        // Was die Zielversion gar nicht kennt, räumt `unbekanntes_entfernen` weg.
        // Eine Spieldatei könnte dort nichts ergänzen.
        if name_aus(&pfad, "textures", ".png")
            .is_some_and(|n| fremd(Sorte::Textur, &n, stand.stufe))
        {
            continue;
        }
        let ersetzt = stand.ersetzt.contains(&pfad);
        if !gebraucht && !ersetzt {
            continue;
        }
        let vorlage = original.and_then(|o| o.get(&pfad)).and_then(bild_lesen);
        if vorlage.is_none() && !gebraucht {
            mit_ersatz.push(
                pfad.trim_start_matches("assets/minecraft/textures/")
                    .to_string(),
            );
            continue;
        }
        let Some(vorlage) = vorlage else {
            let name = pfad.trim_start_matches("assets/minecraft/textures/");
            umbau.luecken.push((name.to_string(), l.fehlend, l.alle));
            stand.dateien.remove(&pfad);
            stand.dateien.remove(&format!("{pfad}.mcmeta"));
            continue;
        };
        let breite = b.breite.max(vorlage.breite);
        let hoehe = b.hoehe.max(vorlage.hoehe);
        let mut neu = b.skaliert(breite, hoehe);
        let maske = l.maske.skaliert(breite, hoehe);
        let vorlage = vorlage.skaliert(breite, hoehe);
        for ((z, m), v) in neu
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(maske.rgba.as_chunks::<4>().0.iter())
            .zip(vorlage.rgba.as_chunks::<4>().0.iter())
        {
            if m[3] > 0 {
                z.copy_from_slice(v);
            }
        }
        umbau.ergaenzt += 1;
        stand.dateien.insert(pfad, Inhalt::Bild(Rc::new(neu)));
    }
    if !mit_ersatz.is_empty() {
        let namen: Vec<&str> = mit_ersatz.iter().map(String::as_str).collect();
        stand.hinweise.insert(format!(
            "Dem Pack fehlten Nebensachen wie die Verbindungsanzeige, der Sattel oder die Unterseite \
             des Betts. Dort steht jetzt ein schlichter, selbst gezeichneter Ersatz: {}.",
            kurzliste(&namen)
        ));
    }
}

/// Das Modell, das bis 1.21.3 zu diesem Gegenstand gehörte.
fn modell_des_gegenstands(name: &str) -> String {
    let (raum, kurz) = name.split_once(':').unwrap_or(("minecraft", name));
    format!("assets/{raum}/models/item/{kurz}.json")
}

fn abschliessen(
    mut stand: Stand,
    original: Option<&Dateien>,
    aufraeumen: bool,
) -> (Dateien, Umbau) {
    let mut umbau = Umbau::default();
    luecken_fuellen(&mut stand, original, &mut umbau);
    if aufraeumen {
        let (t, vorher) = (stand.stufe, stand.dateien.len());
        stand.dateien.retain(|p, i| !wirkungslos(p, i, t));
        umbau.ohne_gegenstueck = vorher - stand.dateien.len();
    }
    verweise_pruefen(&mut stand);
    if aufraeumen {
        umbau.ohne_gegenstueck += unbekanntes_entfernen(&mut stand);
    }
    modelle::atlas_ergaenzen(&mut stand);
    for (pfad, spur) in &stand.spur {
        if !stand.dateien.contains_key(pfad) || pfad.ends_with(".mcmeta") {
            continue;
        }
        match spur {
            Spur::Umbenannt => umbau.umbenannt += 1,
            Spur::Angepasst => umbau.angepasst += 1,
            Spur::Geschnitten => umbau.geschnitten += 1,
            Spur::Gezeichnet => umbau.gezeichnet += 1,
        }
    }
    stand.weg_stufe.resize(stand.weg.len(), stand.stufe);
    for ((pfad, grund), von) in stand.weg.into_iter().zip(stand.weg_stufe) {
        if gibt_es_im_ziel(&pfad, von, stand.stufe) {
            umbau.weg.push((pfad, grund));
        } else {
            umbau.ohne_gegenstueck += 1;
        }
    }
    umbau.weg.sort();
    umbau.weg.dedup();
    let vereinfacht: Vec<&str> = stand
        .vereinfacht
        .iter()
        .filter(|n| gibt_es_im_ziel(&modell_des_gegenstands(n), 19, stand.stufe))
        .map(|n| n.trim_start_matches("minecraft:"))
        .collect();
    if !vereinfacht.is_empty() {
        stand.hinweise.insert(format!(
            "Manche Gegenstände wechseln ihr Aussehen nach Bedingungen, die es vor 1.21.4 nicht \
             gab. Übernommen ist, was dort möglich war: {}.",
            kurzliste(&vereinfacht)
        ));
    }
    umbau.hinweise = stand.hinweise.into_iter().collect();
    (stand.dateien, umbau)
}

/// Liest Dateien ein und wertet die JSON-Dateien aus, die Verweise enthalten.
pub fn einlesen(dateien: impl IntoIterator<Item = (String, Rc<Vec<u8>>)>, stufe: usize) -> Dateien {
    let mut aus = Dateien::new();
    for (pfad, daten) in dateien {
        let wo = ordner(&pfad);
        if wo != Ordner::Sonst
            && pfad.ends_with(".json")
            && let Ok(wert) = serde_json::from_slice::<Value>(&daten)
        {
            let dok = Dok {
                verweise: verweise::sammeln(&wert, wo),
                wert,
                schon_kaputt: false,
            };
            aus.insert(pfad, Inhalt::Json(Rc::new(dok), Some(daten)));
        } else {
            aus.insert(pfad, Inhalt::Roh(daten));
        }
    }
    let kaputt: Vec<String> = aus
        .iter()
        .filter(|(_, i)| matches!(i, Inhalt::Json(d, _) if hat_toten_verweis(&aus, d, stufe)))
        .map(|(p, _)| p.clone())
        .collect();
    for pfad in kaputt {
        if let Some(Inhalt::Json(d, _)) = aus.get_mut(&pfad)
            && let Some(d) = Rc::get_mut(d)
        {
            d.schon_kaputt = true;
        }
    }
    aus
}

/// Zählt, wie viele Dateien des Packs jede Stufe kennt.
fn zaehlen<'a>(pfade: impl Iterator<Item = &'a str>) -> ([usize; 32], usize) {
    let mut treffer = [0usize; 32];
    let mut alle = 0;
    for pfad in pfade {
        let maske = if let Some(n) = name_aus(pfad, "textures", ".png") {
            stufen(Sorte::Textur, &n)
        } else if let Some(n) = name_aus(pfad, "models", ".json") {
            stufen(Sorte::Modell, &n)
        } else if let Some(n) = name_aus(pfad, "blockstates", ".json") {
            stufen(Sorte::Zustand, &n)
        } else if let Some(n) = name_aus(pfad, "items", ".json") {
            stufen(Sorte::Gegenstand, &n)
        } else {
            continue;
        };
        if maske == 0 {
            continue;
        }
        alle += 1;
        for (n, t) in treffer.iter_mut().enumerate() {
            *t += usize::from(maske & (1 << n) != 0);
        }
    }
    (treffer, alle)
}

/// Findet heraus, für welche Stufe ein Pack wirklich gebaut ist.
///
/// Zuerst zählt die Angabe in der pack.mcmeta. Passt der Inhalt deutlich besser zu einer
/// anderen Version, gewinnt der Inhalt. Der zweite Wert sagt, ob das geschehen ist.
pub fn stufe_erkennen<'a>(
    pfade: impl Iterator<Item = &'a str>,
    angegeben: &[usize],
) -> Option<(usize, bool)> {
    let (treffer, alle) = zaehlen(pfade);
    let beste = |auswahl: &mut dyn Iterator<Item = usize>| auswahl.max_by_key(|&s| (treffer[s], s));
    let frei = beste(&mut (0..VERSIONEN.len()))?;
    let Some(laut_angabe) = beste(&mut angegeben.iter().copied()) else {
        return (alle > 0).then_some((frei, false));
    };
    if treffer[frei] * 100 > treffer[laut_angabe] * 115 + 300 {
        return Some((frei, true));
    }
    Some((laut_angabe, false))
}

/// Kennt eine Version, die das Pack selbst nennt, alles, was die Quelle kennt?
pub fn passt_schon(dateien: &Dateien, von: usize, ziel: usize) -> bool {
    let (treffer, _) = zaehlen(dateien.keys().map(String::as_str));
    treffer[ziel] == treffer[von]
}

/// Wandelt ein Pack in alle gewünschten Stufen um. Die Quelle selbst darf auch dabei sein.
pub fn umwandeln(
    quelle: Dateien,
    von: usize,
    ziele: &[usize],
    originale: &HashMap<usize, Dateien>,
    aufraeumen: bool,
) -> Vec<(usize, Dateien, Umbau)> {
    let anfang = Stand {
        dateien: quelle,
        ursprung: von,
        stufe: von,
        spur: HashMap::new(),
        luecken: HashMap::new(),
        weg: Vec::new(),
        weg_stufe: Vec::new(),
        vereinfacht: BTreeSet::new(),
        ersetzt: BTreeSet::new(),
        hinweise: BTreeSet::new(),
    };
    let mut fertig = Vec::new();
    if ziele.contains(&von) {
        fertig.push((von, anfang.dateien.clone(), Umbau::default()));
    }
    for vor in [true, false] {
        let mut stand = anfang.clone();
        loop {
            let offen = ziele.iter().any(|&z| {
                if vor {
                    z > stand.stufe
                } else {
                    z < stand.stufe
                }
            });
            if !offen {
                break;
            }
            let sprung = if vor { stand.stufe } else { stand.stufe - 1 };
            stand.sprung(sprung, vor);
            if ziele.contains(&stand.stufe) {
                let t = stand.stufe;
                let (dateien, umbau) = abschliessen(stand.clone(), originale.get(&t), aufraeumen);
                fertig.push((t, dateien, umbau));
            }
        }
    }
    fertig.sort_by_key(|(t, ..)| *t);
    fertig
}

/// Liest aus einer Spieldatei nur, was zum Ergänzen gebraucht wird, und erkennt ihre Version.
pub fn original_lesen(
    dateien: impl IntoIterator<Item = (String, Rc<Vec<u8>>)>,
) -> Result<(usize, Dateien), String> {
    let mut aus = Dateien::new();
    let mut version = None;
    for (pfad, daten) in dateien {
        if pfad == "version.json" {
            let w: Value = serde_json::from_slice(&daten).unwrap_or_default();
            version = w
                .get("id")
                .and_then(Value::as_str)
                .and_then(crate::versionen::stufe_zu);
        } else if pfad.starts_with("assets/minecraft/textures/") && pfad.ends_with(".png") {
            aus.insert(pfad, Inhalt::Roh(daten));
        }
    }
    if aus.len() < 200 {
        return Err("Das ist keine Spieldatei von Minecraft Java.".into());
    }
    let stufe = match version {
        Some(s) => s,
        None => {
            stufe_erkennen(aus.keys().map(String::as_str), &[])
                .ok_or("Die Version der Spieldatei ist unbekannt.")?
                .0
        }
    };
    Ok((stufe, aus))
}

/// Kurzer Name eines Namensraum-Pfads für Meldungen.
pub fn kurz(pfad: &str) -> String {
    match zerlegen(pfad) {
        Some(("minecraft", o, rest)) => format!("{o}/{rest}"),
        _ => pfad.to_string(),
    }
}

/// Beschreibung einer Stufe für Meldungen, zum Beispiel „1.21.4“.
pub fn stufenname(stufe: usize) -> String {
    label(stufe)
}
