//! Findet in JSON-Dateien alle Verweise auf Texturen und Modelle und schreibt sie um.

use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Art {
    Textur,
    Modell,
    /// Modell in einer Blockzustandsdatei. Vor 1.13 fehlte dort der Ordner `block/`.
    Zustandsmodell,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ordner {
    Modell,
    Zustand,
    Gegenstand,
    Atlas,
    Partikel,
    Schrift,
    Sonst,
}

/// Zerlegt `assets/<Namensraum>/<Ordner>/<Rest>`.
pub fn zerlegen(pfad: &str) -> Option<(&str, &str, &str)> {
    let rest = pfad.strip_prefix("assets/")?;
    let (raum, rest) = rest.split_once('/')?;
    let (ordner, rest) = rest.split_once('/')?;
    Some((raum, ordner, rest))
}

pub fn ordner(pfad: &str) -> Ordner {
    match zerlegen(pfad).map(|(_, o, _)| o) {
        Some("models") if !pfad.contains("/models/equipment/") => Ordner::Modell,
        Some("blockstates") => Ordner::Zustand,
        Some("items") => Ordner::Gegenstand,
        Some("atlases") => Ordner::Atlas,
        Some("particles") => Ordner::Partikel,
        Some("font") => Ordner::Schrift,
        _ => Ordner::Sonst,
    }
}

/// Bekommt jeden Verweis ohne `minecraft:` und liefert den neuen Namen, falls er sich ändert.
pub type Umschreiber<'a> = dyn FnMut(Art, &str) -> Option<String> + 'a;

fn ersetzen(w: &mut Value, art: Art, vorn: &str, hinten: &str, f: &mut Umschreiber) -> bool {
    let Value::String(text) = w else {
        return false;
    };
    if text.starts_with('#') {
        return false;
    }
    let (raum, name) = match text.strip_prefix("minecraft:") {
        Some(n) => ("minecraft:", n),
        None => ("", text.as_str()),
    };
    let Some(name) = name.strip_suffix(hinten) else {
        return false;
    };
    let ganz = match name.split_once(':') {
        Some((r, n)) => format!("{r}:{vorn}{n}"),
        None => format!("{vorn}{name}"),
    };
    let Some(neu) = f(art, &ganz) else {
        return false;
    };
    let Some(kurz) = neu.strip_prefix(vorn) else {
        return false;
    };
    let neu = format!("{raum}{kurz}{hinten}");
    let anders = *text != neu;
    *text = neu;
    anders
}

/// Geht alle Verweise einer Datei durch. Liefert, ob sich etwas geändert hat.
pub fn besuchen(wert: &mut Value, wo: Ordner, f: &mut Umschreiber) -> bool {
    let mut anders = false;
    match wo {
        Ordner::Sonst => {}
        Ordner::Modell => {
            if let Some(p) = wert.get_mut("parent") {
                anders |= ersetzen(p, Art::Modell, "", "", f);
            }
            if let Some(Value::Object(t)) = wert.get_mut("textures") {
                for (_, w) in t.iter_mut() {
                    let ziel = if w.is_object() {
                        w.get_mut("sprite")
                    } else {
                        Some(w)
                    };
                    if let Some(w) = ziel {
                        anders |= ersetzen(w, Art::Textur, "", "", f);
                    }
                }
            }
            if let Some(Value::Array(a)) = wert.get_mut("overrides") {
                for w in a.iter_mut().filter_map(|o| o.get_mut("model")) {
                    anders |= ersetzen(w, Art::Modell, "", "", f);
                }
            }
        }
        Ordner::Zustand | Ordner::Gegenstand => {
            let art = if wo == Ordner::Zustand {
                Art::Zustandsmodell
            } else {
                Art::Modell
            };
            let mut offen = vec![wert];
            while let Some(w) = offen.pop() {
                match w {
                    Value::Array(a) => offen.extend(a.iter_mut()),
                    Value::Object(o) => {
                        for (k, w) in o.iter_mut() {
                            if w.is_string() {
                                if k == "model" || (k == "base" && wo == Ordner::Gegenstand) {
                                    anders |= ersetzen(w, art, "", "", f);
                                }
                            } else {
                                offen.push(w);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ordner::Atlas => {
            let Some(Value::Array(quellen)) = wert.get_mut("sources") else {
                return false;
            };
            for q in quellen {
                for k in ["resource", "sprite", "palette_key"] {
                    if let Some(w) = q.get_mut(k) {
                        anders |= ersetzen(w, Art::Textur, "", "", f);
                    }
                }
                if let Some(Value::Array(a)) = q.get_mut("textures") {
                    for w in a {
                        anders |= ersetzen(w, Art::Textur, "", "", f);
                    }
                }
                if let Some(Value::Object(o)) = q.get_mut("permutations") {
                    for (_, w) in o.iter_mut() {
                        anders |= ersetzen(w, Art::Textur, "", "", f);
                    }
                }
            }
        }
        Ordner::Partikel => {
            if let Some(Value::Array(a)) = wert.get_mut("textures") {
                for w in a {
                    anders |= ersetzen(w, Art::Textur, "particle/", "", f);
                }
            }
        }
        Ordner::Schrift => {
            if let Some(Value::Array(a)) = wert.get_mut("providers") {
                for w in a.iter_mut().filter_map(|p| p.get_mut("file")) {
                    anders |= ersetzen(w, Art::Textur, "", ".png", f);
                }
            }
        }
    }
    anders
}

/// Alle Verweise einer Datei als Liste.
pub fn sammeln(wert: &Value, wo: Ordner) -> Vec<(Art, String)> {
    let mut aus = Vec::new();
    if wo != Ordner::Sonst {
        besuchen(&mut wert.clone(), wo, &mut |art, name| {
            aus.push((art, name.to_string()));
            None
        });
    }
    aus
}

/// `mypack:block/x` → `assets/mypack/<ordner>/block/x<endung>`.
pub fn pfad_zu(name: &str, ordner: &str, endung: &str) -> String {
    let (raum, name) = name.split_once(':').unwrap_or(("minecraft", name));
    format!("assets/{raum}/{ordner}/{name}{endung}")
}

/// Gegenstück zu `pfad_zu`. Den Namensraum `minecraft` lässt es weg.
pub fn name_aus(pfad: &str, ordner: &str, endung: &str) -> Option<String> {
    let (raum, o, rest) = zerlegen(pfad)?;
    let rest = rest.strip_suffix(endung)?;
    if o != ordner {
        return None;
    }
    Some(if raum == "minecraft" {
        rest.to_string()
    } else {
        format!("{raum}:{rest}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn verweise_werden_gefunden_und_umgeschrieben() {
        let mut m = json!({"parent": "minecraft:item/generated",
            "textures": {"layer0": "items/a", "layer1": "#layer0", "b": {"sprite": "minecraft:items/a", "force_translucent": true}},
            "overrides": [{"predicate": {"custom_model_data": 1}, "model": "item/b"}]});
        assert_eq!(sammeln(&m, Ordner::Modell).len(), 4);
        let anders = besuchen(&mut m, Ordner::Modell, &mut |_, n| {
            (n == "items/a").then(|| "item/z".to_string())
        });
        assert!(anders);
        assert_eq!(m["textures"]["layer0"], "item/z");
        assert_eq!(m["textures"]["b"]["sprite"], "minecraft:item/z");
        let mut p = json!({"textures": ["minecraft:flame", "x:flame"]});
        assert_eq!(sammeln(&p, Ordner::Partikel)[1].1, "x:particle/flame");
        besuchen(&mut p, Ordner::Partikel, &mut |_, n| {
            (n == "particle/flame").then(|| "particle/feuer".to_string())
        });
        assert_eq!(p["textures"][0], "minecraft:feuer");
    }

    #[test]
    fn pfade_und_namen_passen_zusammen() {
        let p = pfad_zu("x:gui/a", "textures", ".png");
        assert_eq!(p, "assets/x/textures/gui/a.png");
        assert_eq!(name_aus(&p, "textures", ".png").unwrap(), "x:gui/a");
        assert_eq!(
            name_aus("assets/minecraft/textures/a/b.png", "textures", ".png").unwrap(),
            "a/b"
        );
        assert_eq!(name_aus(&p, "models", ".json"), None);
    }
}
