//! Sucht Fehler, die man sonst erst im Spiel bemerkt.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Schwere {
    Fehler,
    Warnung,
    Hinweis,
}

impl Schwere {
    pub fn name(self) -> &'static str {
        match self {
            Schwere::Fehler => "fehler",
            Schwere::Warnung => "warnung",
            Schwere::Hinweis => "hinweis",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Befund {
    pub schwere: Schwere,
    pub datei: String,
    pub text: String,
}

pub fn befund(schwere: Schwere, datei: &str, text: impl Into<String>) -> Befund {
    Befund {
        schwere,
        datei: datei.to_string(),
        text: text.into(),
    }
}

/// Was die Prüfung über das fertige Pack wissen muss.
pub struct Inhalt<'a> {
    pub pfade: BTreeSet<&'a str>,
    /// Lesbare JSON-Dateien, dazu die .mcmeta-Dateien.
    pub json: BTreeMap<&'a str, Value>,
    /// Breite und Höhe aller lesbaren Bilder.
    pub masse: HashMap<&'a str, (u32, u32)>,
    pub format: Option<u32>,
}

/// Zerlegt `assets/<namensraum>/<art>/<rest>`.
fn zerlegen(pfad: &str) -> Option<(&str, &str, &str)> {
    let rest = pfad.strip_prefix("assets/")?;
    let (raum, rest) = rest.split_once('/')?;
    let (art, rest) = rest.split_once('/')?;
    Some((raum, art, rest))
}

fn kennung(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

/// Sammelt alle Texte, die irgendwo unter dem Schlüssel `schluessel` stehen.
fn texte_unter<'v>(wurzel: &'v Value, schluessel: &str) -> Vec<&'v str> {
    let mut offen = vec![wurzel];
    let mut gefunden = Vec::new();
    while let Some(w) = offen.pop() {
        match w {
            Value::Object(o) => {
                for (k, w) in o {
                    match w {
                        Value::String(s) if k == schluessel => gefunden.push(s.as_str()),
                        _ => offen.push(w),
                    }
                }
            }
            Value::Array(a) => offen.extend(a),
            _ => {}
        }
    }
    gefunden
}

fn verweise(i: &Inhalt, befunde: &mut Vec<Befund>) {
    // Nur eigene Namensräume lassen sich sicher prüfen: Was unter "minecraft"
    // fehlt, liefert in der Regel das Spiel selbst.
    let eigene: BTreeSet<&str> = i
        .pfade
        .iter()
        .filter_map(|p| zerlegen(p))
        .filter(|(raum, art, _)| {
            ["models", "textures", "items"].contains(art) && !["minecraft", "realms"].contains(raum)
        })
        .map(|(raum, ..)| raum)
        .collect();
    let mut fehlt = |datei: &str, was: &str, id: &str, ordner: &str, endung: &str| {
        let (raum, name) = kennung(id);
        if !eigene.contains(raum) || name.starts_with("builtin/") {
            return;
        }
        let ziel = format!("assets/{raum}/{ordner}/{name}{endung}");
        if !i.pfade.contains(ziel.as_str()) {
            befunde.push(befund(
                Schwere::Fehler,
                datei,
                format!("{was} fehlt: {ziel}"),
            ));
        }
    };
    for (&pfad, wert) in &i.json {
        let Some((_, art, _)) = zerlegen(pfad) else {
            continue;
        };
        if !pfad.ends_with(".json") {
            continue;
        }
        match art {
            "models" => {
                if let Some(Value::Object(t)) = wert.get("textures") {
                    for w in t.values() {
                        let id = w
                            .as_str()
                            .or_else(|| w.get("sprite").and_then(Value::as_str));
                        if let Some(id) = id.filter(|id| !id.starts_with('#')) {
                            fehlt(pfad, "Textur", id, "textures", ".png");
                        }
                    }
                }
                if let Some(id) = wert.get("parent").and_then(Value::as_str) {
                    fehlt(pfad, "Modell", id, "models", ".json");
                }
                if let Some(o) = wert.get("overrides") {
                    for id in texte_unter(o, "model") {
                        fehlt(pfad, "Modell", id, "models", ".json");
                    }
                }
            }
            "items" | "blockstates" => {
                let einmalig: BTreeSet<&str> = texte_unter(wert, "model").into_iter().collect();
                for id in einmalig {
                    fehlt(pfad, "Modell", id, "models", ".json");
                }
            }
            "font" => {
                for id in texte_unter(wert, "file")
                    .into_iter()
                    .filter(|id| id.ends_with(".png"))
                {
                    fehlt(pfad, "Schriftbild", id, "textures", "");
                }
            }
            _ => {}
        }
    }
}

fn animationen(i: &Inhalt, befunde: &mut Vec<Befund>) {
    for (&pfad, &(breite, hoehe)) in &i.masse {
        let Some((_, "textures", rest)) = zerlegen(pfad) else {
            continue;
        };
        let ordner = rest.split('/').next().unwrap_or("");
        if !["block", "blocks", "item", "items"].contains(&ordner) {
            continue;
        }
        let meta_pfad = format!("{pfad}.mcmeta");
        let vorhanden = i.pfade.contains(meta_pfad.as_str());
        let animation = i
            .json
            .get(meta_pfad.as_str())
            .and_then(|m| m.get("animation"));
        let Some(a) = animation else {
            if breite != hoehe && !vorhanden {
                let text = if hoehe > breite && hoehe % breite == 0 {
                    format!(
                        "{breite}×{hoehe} sieht nach einer Animation aus, aber die Datei {} fehlt",
                        meta_pfad.rsplit('/').next().unwrap_or("")
                    )
                } else {
                    format!(
                        "{breite}×{hoehe} ist nicht quadratisch, viele Spielversionen zeigen das als fehlende Textur"
                    )
                };
                befunde.push(befund(Schwere::Warnung, pfad, text));
            }
            continue;
        };
        let mass = |k: &str| {
            a.get(k)
                .and_then(Value::as_u64)
                .and_then(|z| u32::try_from(z).ok())
                .filter(|&z| z > 0)
        };
        let (bb, bh) = match (mass("width"), mass("height")) {
            (Some(b), Some(h)) => (b, h),
            (Some(b), None) => (b, hoehe),
            (None, Some(h)) => (breite, h),
            (None, None) => (breite.min(hoehe), breite.min(hoehe)),
        };
        if breite % bb != 0 || hoehe % bh != 0 {
            befunde.push(befund(
                Schwere::Fehler,
                pfad,
                format!("{breite}×{hoehe} lässt sich nicht in ganze Animationsbilder von {bb}×{bh} teilen"),
            ));
            continue;
        }
        let anzahl = (breite / bb) as u64 * (hoehe / bh) as u64;
        if let Some(Value::Array(bilder)) = a.get("frames") {
            let hoechstes = bilder
                .iter()
                .filter_map(|b| {
                    b.as_u64()
                        .or_else(|| b.get("index").and_then(Value::as_u64))
                })
                .max();
            if let Some(h) = hoechstes.filter(|&h| h >= anzahl) {
                befunde.push(befund(
                    Schwere::Fehler,
                    &meta_pfad,
                    format!(
                        "Animation verlangt Bild {h}, vorhanden sind nur 0 bis {}",
                        anzahl - 1
                    ),
                ));
            }
        }
    }
}

fn namen(i: &Inhalt, befunde: &mut Vec<Befund>) {
    // Bis 1.10 waren Großbuchstaben erlaubt.
    if i.format.is_some_and(|f| f < 3) {
        return;
    }
    for &pfad in &i.pfade {
        if zerlegen(pfad).is_none() {
            continue;
        }
        let falsch: BTreeSet<char> = pfad
            .chars()
            .filter(|c| !matches!(c, 'a'..='z' | '0'..='9' | '/' | '.' | '_' | '-'))
            .collect();
        if !falsch.is_empty() {
            let liste: Vec<String> = falsch.iter().take(6).map(|c| format!("„{c}“")).collect();
            befunde.push(befund(
                Schwere::Warnung,
                pfad,
                format!(
                    "Unerlaubte Zeichen im Namen: {}. Ab 1.11 überspringt das Spiel solche Dateien",
                    liste.join(" ")
                ),
            ));
        }
    }
}

pub fn alles(i: &Inhalt) -> Vec<Befund> {
    let mut befunde = Vec::new();
    verweise(i, &mut befunde);
    animationen(i, &mut befunde);
    namen(i, &mut befunde);
    befunde
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn inhalt<'a>(
        json: Vec<(&'a str, Value)>,
        bilder: Vec<(&'a str, u32, u32)>,
        format: u32,
    ) -> Inhalt<'a> {
        let mut pfade: BTreeSet<&str> = json.iter().map(|(p, _)| *p).collect();
        pfade.extend(bilder.iter().map(|(p, ..)| *p));
        Inhalt {
            pfade,
            json: json.into_iter().collect(),
            masse: bilder.into_iter().map(|(p, b, h)| (p, (b, h))).collect(),
            format: Some(format),
        }
    }

    #[test]
    fn fehlende_textur_im_eigenen_namensraum() {
        let i = inhalt(
            vec![
                (
                    "assets/neu/models/item/a.json",
                    json!({"parent": "item/generated", "textures": {"0": "neu:item/da", "1": "neu:item/weg", "2": "#0", "3": {"sprite": "neu:item/auch_weg"}}}),
                ),
                (
                    "assets/minecraft/models/item/b.json",
                    json!({"textures": {"0": "item/gibt_es_im_spiel"}}),
                ),
            ],
            vec![("assets/neu/textures/item/da.png", 16, 16)],
            46,
        );
        let b = alles(&i);
        assert_eq!(b.len(), 2, "{b:?}");
        assert!(b.iter().all(|b| b.schwere == Schwere::Fehler));
        assert!(
            b.iter()
                .any(|b| b.text.ends_with("assets/neu/textures/item/weg.png"))
        );
    }

    #[test]
    fn modelle_in_gegenstandsdateien() {
        let i = inhalt(
            vec![
                (
                    "assets/minecraft/items/x.json",
                    json!({"model": {"type": "minecraft:condition", "on_true": {"type": "minecraft:model", "model": "neu:item/weg"}, "on_false": {"type": "minecraft:model", "model": "neu:item/da"}}}),
                ),
                ("assets/neu/models/item/da.json", json!({})),
            ],
            vec![],
            75,
        );
        let b = alles(&i);
        assert_eq!(b.len(), 1, "{b:?}");
        assert!(b[0].text.contains("assets/neu/models/item/weg.json"));
    }

    #[test]
    fn animationen_werden_nachgerechnet() {
        let i = inhalt(
            vec![
                (
                    "assets/minecraft/textures/block/gut.png.mcmeta",
                    json!({"animation": {"frames": [0, 1, {"index": 3, "time": 2}]}}),
                ),
                (
                    "assets/minecraft/textures/block/zu_hoch.png.mcmeta",
                    json!({"animation": {"frames": [0, 4]}}),
                ),
                (
                    "assets/minecraft/textures/block/krumm.png.mcmeta",
                    json!({"animation": {}}),
                ),
            ],
            vec![
                ("assets/minecraft/textures/block/gut.png", 16, 64),
                ("assets/minecraft/textures/block/zu_hoch.png", 16, 64),
                ("assets/minecraft/textures/block/krumm.png", 16, 40),
                ("assets/minecraft/textures/block/ohne.png", 16, 48),
                ("assets/minecraft/textures/gui/breit.png", 256, 64),
            ],
            46,
        );
        let mut b = alles(&i);
        b.sort_by(|a, b| a.datei.cmp(&b.datei));
        let dateien: Vec<&str> = b
            .iter()
            .map(|b| b.datei.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(dateien, ["krumm.png", "ohne.png", "zu_hoch.png.mcmeta"]);
    }

    #[test]
    fn grossbuchstaben_nur_in_neuen_versionen() {
        let bilder = || vec![("assets/minecraft/textures/block/Stein neu.png", 16, 16)];
        assert_eq!(alles(&inhalt(vec![], bilder(), 46)).len(), 1);
        assert!(alles(&inhalt(vec![], bilder(), 1)).is_empty());
    }
}
