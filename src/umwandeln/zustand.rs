//! Blockzustände. Beim Sprung auf 1.13 wurden viele Dateien zusammengelegt oder geteilt,
//! und davor mussten alle Zustände einzeln und vollständig dastehen.

use super::tabellen::{Regel, zustandsregeln};
use super::verweise::{Ordner, besuchen, name_aus, pfad_zu};
use super::{Dok, Stand};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

type Eigenschaften = BTreeMap<String, String>;

/// Sonderschlüssel ohne Gleichheitszeichen wie `normal` oder `map` landen als Name mit leerem Wert.
fn lesen(schluessel: &str) -> Eigenschaften {
    schluessel
        .split(',')
        .filter(|t| !t.is_empty() && *t != "normal" && *t != "all")
        .map(|t| t.split_once('=').unwrap_or((t, "")))
        .map(|(k, w)| (k.to_string(), w.to_string()))
        .collect()
}

fn schreiben(e: &Eigenschaften) -> String {
    let teile: Vec<String> = e.iter().map(|(k, w)| format!("{k}={w}")).collect();
    teile.join(",")
}

/// Dreht alle Modelle einer Variante zusätzlich um die Hochachse.
fn gedreht(variante: &Value, grad: i64) -> Value {
    let mut neu = variante.clone();
    if grad % 360 == 0 {
        return neu;
    }
    let eins = |w: &mut Value| {
        if let Value::Object(o) = w {
            let y = o.get("y").and_then(Value::as_i64).unwrap_or(0) + grad;
            match y.rem_euclid(360) {
                0 => o.shift_remove("y"),
                y => o.insert("y".into(), json!(y)),
            };
        }
    };
    match &mut neu {
        Value::Array(a) => a.iter_mut().for_each(eins),
        w => eins(w),
    }
    neu
}

/// Wendet eine Regel auf Eigenschaften an. `None`, wenn die Bedingung nicht passt.
/// Mit `streng` müssen Sonderschlüssel wirklich dastehen.
fn anwenden(e: &Eigenschaften, r: &Regel, alle: &[&Regel], streng: bool) -> Option<Eigenschaften> {
    let mut rest = e.clone();
    let mut stern = None;
    for (k, soll) in &r.alt_bedingung {
        let Some(ist) = rest.remove(*k) else {
            // Sonderschlüssel wie `map` müssen wirklich dastehen.
            if soll.is_empty() && *k != "normal" && streng {
                return None;
            }
            continue;
        };
        if *soll == "*" {
            let vergeben = alle.iter().any(|a| {
                a.alt_bedingung
                    .iter()
                    .any(|(k2, w)| k2 == k && *w != "*" && *w == ist)
            });
            if vergeben {
                return None;
            }
            stern = Some(ist);
        } else if *soll != ist {
            return None;
        }
    }
    if r.alt_bedingung.iter().any(|(k, _)| *k == "normal") && e.contains_key("map") {
        return None;
    }
    for (k, w) in &r.neu_bedingung {
        if *w != "*" {
            rest.insert(k.to_string(), w.to_string());
        } else if let Some(s) = &stern {
            rest.insert(k.to_string(), s.clone());
        }
    }
    Some(rest)
}

fn varianten(dok: &Dok) -> Option<&Map<String, Value>> {
    dok.wert.get("variants").and_then(Value::as_object)
}

fn pfad(name: &str) -> String {
    pfad_zu(name, "blockstates", ".json")
}

const ZUSAMMENGELEGT: &str =
    "die Zustände mehrerer Dateien gehören jetzt zusammen, und das Pack enthält nicht alle davon";
const TEILWEISE: &str = "einige Zustände, die diese Version verlangt, stehen nicht im Pack";
const AUS_TEILEN: &str = "die Datei ist aus Teilen zusammengesetzt, das passt hier nicht";

fn auf_1_13(stand: &mut Stand) {
    let z = zustandsregeln();
    let mut nach_alt: BTreeMap<&str, Vec<&Regel>> = BTreeMap::new();
    let mut quellen: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in &z.regeln {
        nach_alt.entry(r.alt).or_default().push(r);
        let q = quellen.entry(r.neu).or_default();
        if !q.contains(&r.alt) {
            q.push(r.alt);
        }
    }
    let mut neu: BTreeMap<String, (Map<String, Value>, bool)> = BTreeMap::new();
    let mut weg: Vec<(String, &str)> = Vec::new();
    let vorher = stand.json_in(Ordner::Zustand);
    let vorhanden: HashSet<String> = vorher
        .iter()
        .filter_map(|(p, _)| name_aus(p, "blockstates", ".json"))
        .collect();
    for (p, d) in vorher {
        let Some(name) = name_aus(&p, "blockstates", ".json") else {
            continue;
        };
        let regeln = nach_alt.get(name.as_str());
        let Some(v) = varianten(&d) else {
            let bedingt = regeln.is_some_and(|r| {
                r.iter()
                    .any(|r| !r.alt_bedingung.is_empty() || !r.neu_bedingung.is_empty())
            });
            if bedingt {
                weg.push((p, AUS_TEILEN));
            } else if let Some(r) = regeln {
                stand.dateien.remove(&p);
                stand.json_setzen(pfad(r[0].neu), d.wert.clone(), d.schon_kaputt);
            }
            continue;
        };
        stand.dateien.remove(&p);
        let Some(regeln) = regeln else {
            let mut aus = Map::new();
            for (k, w) in v {
                let k = if k == "normal" || k == "all" { "" } else { k };
                if !aus.contains_key(k) {
                    aus.insert(k.to_string(), w.clone());
                }
            }
            let (ziel, kaputt) = neu.entry(name).or_default();
            ziel.extend(aus);
            *kaputt |= d.schon_kaputt;
            continue;
        };
        for r in regeln {
            if quellen[r.neu].iter().any(|a| !vorhanden.contains(*a)) {
                weg.push((p.clone(), ZUSAMMENGELEGT));
                continue;
            }
            let (ziel, kaputt) = neu.entry(r.neu.to_string()).or_default();
            *kaputt |= d.schon_kaputt;
            for (k, w) in v {
                if let Some(e) = anwenden(&lesen(k), r, regeln, true) {
                    let k = schreiben(&e);
                    if !ziel.contains_key(&k) {
                        ziel.insert(k, gedreht(w, r.dreh));
                    }
                }
            }
        }
    }
    for (p, grund) in weg {
        stand.dateien.remove(&p);
        stand.weg.push((p, grund.to_string()));
    }
    for (name, (v, kaputt)) in neu {
        if !v.is_empty() {
            stand.json_setzen(pfad(&name), json!({ "variants": v }), kaputt);
        }
    }
}

/// Sucht die Variante, die zu einem voll ausgeschriebenen Zustand gehört.
fn passende<'a>(v: &'a Map<String, Value>, e: &Eigenschaften) -> Option<&'a Value> {
    let mut beste: Option<(usize, &Value)> = None;
    for (k, w) in v {
        let mut offen = 0;
        let mut passt = true;
        for (k, soll) in &lesen(k) {
            match e.get(k) {
                Some(ist) => passt &= ist == soll,
                // Eigenschaften, die es früher nicht gab, wie `waterlogged`: der Ruhezustand zählt.
                None => offen += usize::from(!["false", "0", "none"].contains(&soll.as_str())),
            }
        }
        if passt && beste.is_none_or(|(b, _)| offen < b) {
            beste = Some((offen, w));
        }
    }
    beste.map(|(_, w)| w)
}

fn auf_1_12(stand: &mut Stand) {
    let z = zustandsregeln();
    let mut nach_alt: BTreeMap<&str, Vec<&Regel>> = BTreeMap::new();
    let mut benutzt: BTreeMap<&str, bool> = BTreeMap::new();
    for r in &z.regeln {
        nach_alt.entry(r.alt).or_default().push(r);
        benutzt.insert(r.neu, true);
    }
    let vorher: BTreeMap<String, Rc<Dok>> = stand.json_in(Ordner::Zustand).into_iter().collect();
    for p in vorher.keys() {
        stand.dateien.remove(p);
    }
    let holen = |name: &str| vorher.get(&pfad(name));
    // Alte Dateien, die nach einer Regel entstehen.
    for (alt, regeln) in &nach_alt {
        if !regeln.iter().any(|r| holen(r.neu).is_some()) {
            continue;
        }
        if regeln
            .iter()
            .any(|r| holen(r.neu).is_some_and(|d| varianten(d).is_none()))
        {
            let einfach = regeln.len() == 1
                && regeln[0].alt_bedingung.is_empty()
                && regeln[0].neu_bedingung.is_empty();
            if einfach && let Some(d) = holen(regeln[0].neu) {
                stand.json_setzen(pfad(alt), d.wert.clone(), d.schon_kaputt);
            } else {
                stand.weg.push((pfad(alt), AUS_TEILEN.into()));
            }
            continue;
        }
        let normal = vec!["normal".to_string()];
        let schluessel = z.schluessel.get(alt).unwrap_or(&normal);
        let mut aus = Map::new();
        let mut vollstaendig = true;
        for k in schluessel {
            let e = lesen(k);
            let treffer = regeln
                .iter()
                .find_map(|r| anwenden(&e, r, regeln, true).map(|e| (*r, e)))
                .or_else(|| {
                    // Zustände ohne eigenes Gegenstück sehen aus wie der erste.
                    let mut ohne = e.clone();
                    for (k, _) in &regeln[0].alt_bedingung {
                        ohne.remove(*k);
                    }
                    anwenden(&ohne, regeln[0], regeln, false).map(|e| (regeln[0], e))
                });
            let wert = treffer.and_then(|(r, e)| {
                let d = holen(r.neu)?;
                Some(gedreht(passende(varianten(d)?, &e)?, -r.dreh))
            });
            match wert {
                Some(w) => {
                    aus.insert(k.clone(), w);
                }
                None => vollstaendig = false,
            }
        }
        if vollstaendig {
            let kaputt = regeln
                .iter()
                .any(|r| holen(r.neu).is_some_and(|d| d.schon_kaputt));
            stand.json_setzen(pfad(alt), json!({ "variants": aus }), kaputt);
        } else {
            stand.weg.push((pfad(alt), TEILWEISE.into()));
        }
    }
    // Der Rest behält seinen Namen, bekommt aber vollständige Schlüssel.
    for (p, d) in &vorher {
        let Some(name) = name_aus(p, "blockstates", ".json") else {
            continue;
        };
        if nach_alt.contains_key(name.as_str()) || benutzt.contains_key(name.as_str()) {
            continue;
        }
        let Some(v) = varianten(d) else {
            stand.json_setzen(p.clone(), d.wert.clone(), d.schon_kaputt);
            continue;
        };
        let mut aus = Map::new();
        if let Some(liste) = z.schluessel.get(name.as_str()) {
            let mut vollstaendig = true;
            for k in liste {
                match passende(v, &lesen(k)) {
                    Some(w) => {
                        aus.insert(k.clone(), w.clone());
                    }
                    None => vollstaendig = false,
                }
            }
            if !vollstaendig {
                stand.weg.push((p.clone(), TEILWEISE.into()));
                continue;
            }
        } else {
            for (k, w) in v {
                let k = if k.is_empty() { "normal" } else { k };
                aus.insert(k.to_string(), w.clone());
            }
        }
        stand.json_setzen(p.clone(), json!({ "variants": aus }), d.schon_kaputt);
    }
}

/// Bis 1.12 mussten Modelle für Blöcke im Ordner `block` liegen. Für andere entsteht dort ein Verweis.
fn modelle_erreichbar_machen(stand: &mut Stand) {
    for (p, d) in stand.json_in(Ordner::Zustand) {
        let mut neue: Vec<(String, String)> = Vec::new();
        let mut wert = d.wert.clone();
        let anders = besuchen(&mut wert, Ordner::Zustand, &mut |_, name| {
            let (raum, kurz) = name.split_once(':').unwrap_or(("minecraft", name));
            if kurz.starts_with("block/") {
                return None;
            }
            let neu = match raum {
                "minecraft" => format!("block/{kurz}"),
                r => format!("{r}:block/{kurz}"),
            };
            neue.push((neu.clone(), name.to_string()));
            Some(neu)
        });
        if anders {
            stand.json_setzen(p, wert, d.schon_kaputt);
        }
        for (neu, alt) in neue {
            let ziel = pfad_zu(&neu, "models", ".json");
            if !stand.dateien.contains_key(&ziel) {
                stand.json_setzen(ziel, json!({ "parent": alt }), false);
            }
        }
    }
}

/// Mauern hatten bis 1.15 nur „Seite ja oder nein“, danach drei Höhen.
fn mauern(stand: &mut Stand, vor: bool) {
    for (p, d) in stand.json_in(Ordner::Zustand) {
        let mauer = name_aus(&p, "blockstates", ".json").is_some_and(|n| n.ends_with("_wall"));
        if !mauer || d.wert.get("multipart").is_none() {
            continue;
        }
        let mut wert = d.wert.clone();
        let Some(Value::Array(teile)) = wert.get_mut("multipart") else {
            continue;
        };
        teile.retain_mut(|teil| {
            let Some(Value::Object(wenn)) = teil.get_mut("when") else {
                return true;
            };
            let mut nur_hoch = false;
            for seite in ["north", "east", "south", "west"] {
                let Some(w) = wenn.get_mut(seite) else {
                    continue;
                };
                let text = match &*w {
                    Value::String(s) => s.clone(),
                    w => w.to_string(),
                };
                let neu = match (vor, text.as_str()) {
                    (true, "true") => "low|tall",
                    (true, "false") => "none",
                    (false, "none") => "false",
                    (false, "tall") => {
                        nur_hoch = true;
                        "true"
                    }
                    (false, t) if t.contains("low") => "true",
                    _ => continue,
                };
                *w = json!(neu);
            }
            !nur_hoch
        });
        if wert != d.wert {
            stand.json_setzen(p, wert, d.schon_kaputt);
        }
    }
}

pub fn anpassen(stand: &mut Stand, sprung: usize, vor: bool) {
    match (sprung, vor) {
        (3, true) => auf_1_13(stand),
        (3, false) => auf_1_12(stand),
        (6, _) => mauern(stand, vor),
        (0, false) => {
            for (p, d) in stand.json_in(Ordner::Zustand) {
                if varianten(&d).is_none() {
                    stand.weglassen(&p, AUS_TEILEN);
                }
            }
        }
        _ => {}
    }
}

/// Rückwärts, muss vor dem Umschreiben der Verweise laufen.
pub fn vorbereiten(stand: &mut Stand, sprung: usize) {
    if sprung == 3 {
        modelle_erreichbar_machen(stand);
    }
}
