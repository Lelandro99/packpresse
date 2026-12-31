//! Zusatzdateien für OptiFine und Mods, die dasselbe Format lesen.

use super::tabellen;
use super::verweise::{Art, Ordner, besuchen};
use super::{Inhalt, Spur, Stand};
use std::collections::HashMap;
use std::rc::Rc;

const ALT: &str = "assets/minecraft/mcpatcher/";
const NEU: &str = "assets/minecraft/optifine/";

struct Namen {
    karte: HashMap<&'static str, &'static str>,
    sprung: usize,
    vor: bool,
}

impl Namen {
    fn neu(sprung: usize, vor: bool) -> Namen {
        let paare = tabellen::texturen(sprung).umbenennen.iter();
        Namen {
            karte: paare
                .map(|&(a, b)| if vor { (a, b) } else { (b, a) })
                .collect(),
            sprung,
            vor,
        }
    }

    /// Der Ordner der Blocktexturen vor dem Sprung.
    fn blockordner(&self) -> &'static str {
        let alt = if self.vor {
            self.sprung <= 3
        } else {
            self.sprung < 3
        };
        if alt { "blocks/" } else { "block/" }
    }

    fn textur(&self, name: &str) -> Option<String> {
        if let Some(n) = self.karte.get(name) {
            return Some(n.to_string());
        }
        if self.sprung != 3 {
            return None;
        }
        [("blocks/", "block/"), ("items/", "item/")]
            .iter()
            .map(|&(a, b)| if self.vor { (a, b) } else { (b, a) })
            .find_map(|(a, b)| Some(format!("{b}{}", name.strip_prefix(a)?)))
    }

    /// Ein Wort aus einer Einstellung: `stone`, `stone.png`, `blocks/stone` oder mit `textures/`.
    fn wort(&self, wort: &str, kacheln: bool) -> Option<String> {
        let (rest, raum) = match wort.strip_prefix("minecraft:") {
            Some(r) => (r, "minecraft:"),
            None => (wort, ""),
        };
        let (rest, vorn) = match rest.strip_prefix("textures/") {
            Some(r) => (r, "textures/"),
            None => (rest, ""),
        };
        let (name, hinten) = match rest.strip_suffix(".png") {
            Some(r) => (r, ".png"),
            None => (rest, ""),
        };
        if name.contains('/') {
            return Some(format!("{raum}{vorn}{}{hinten}", self.textur(name)?));
        }
        if !kacheln {
            return None;
        }
        let neu = self.textur(&format!("{}{name}", self.blockordner()))?;
        let neu = neu
            .strip_prefix("blocks/")
            .or(neu.strip_prefix("block/"))
            .unwrap_or(&neu);
        (neu != name).then(|| format!("{raum}{vorn}{neu}{hinten}"))
    }
}

fn eigenschaften(pfad: &str, text: &str, namen: &Namen) -> String {
    let mut aus = String::with_capacity(text.len());
    let mut nennt_ziel = false;
    for zeile in text.split_inclusive('\n') {
        let Some((k, wert)) = zeile.split_once('=') else {
            aus.push_str(zeile);
            continue;
        };
        let name = k.trim();
        nennt_ziel |= name.starts_with("match");
        let kacheln = matches!(name, "matchTiles" | "connectTiles");
        let pfade = name == "tiles" || name == "source" || name.starts_with("texture");
        if !kacheln && !pfade {
            aus.push_str(zeile);
            continue;
        }
        aus.push_str(k);
        aus.push('=');
        for stueck in wert.split_inclusive(char::is_whitespace) {
            let wort = stueck.trim_end();
            match namen.wort(wort, kacheln) {
                Some(neu) => {
                    aus.push_str(&neu);
                    aus.push_str(&stueck[wort.len()..]);
                }
                None => aus.push_str(stueck),
            }
        }
    }
    // Ohne eigene Angabe zählt der Dateiname als Name der Textur.
    let datei = pfad.rsplit('/').next().unwrap_or("");
    if pfad.contains("/ctm/")
        && !nennt_ziel
        && let Some(neu) = datei
            .strip_suffix(".properties")
            .and_then(|n| namen.wort(n, true))
    {
        if !aus.ends_with('\n') {
            aus.push('\n');
        }
        aus.push_str(&format!("matchTiles={neu}\n"));
    }
    aus
}

fn nummern(text: &str) -> bool {
    text.lines()
        .filter_map(|z| z.split_once('='))
        .any(|(k, w)| {
            matches!(k.trim(), "matchBlocks" | "items" | "matchItems")
                && w.split_whitespace()
                    .any(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        })
}

pub fn anpassen(stand: &mut Stand, sprung: usize, vor: bool) {
    let pfade: Vec<String> = stand
        .dateien
        .keys()
        .filter(|p| p.starts_with(ALT) || p.starts_with(NEU))
        .cloned()
        .collect();
    if pfade.is_empty() {
        return;
    }
    let namen = Namen::neu(sprung, vor);
    let (a, b) = if vor { (ALT, NEU) } else { (NEU, ALT) };
    let (kurz_a, kurz_b) = if vor {
        ("mcpatcher/", "optifine/")
    } else {
        ("optifine/", "mcpatcher/")
    };
    for pfad in pfade {
        let mut ziel = pfad.clone();
        if sprung == 3
            && let Some(rest) = pfad.strip_prefix(a)
        {
            ziel = format!("{b}{rest}");
        }
        let endung = pfad.rsplit('.').next().unwrap_or("");
        let mut neu = None;
        if matches!(endung, "properties" | "json" | "jem" | "jpm")
            && let Some(Inhalt::Roh(daten)) = stand.dateien.get(&pfad)
            && let Ok(text) = std::str::from_utf8(daten)
        {
            let mut t = text.to_string();
            if sprung == 3 {
                t = t.replace(kurz_a, kurz_b);
                if vor && nummern(&t) {
                    stand.hinweise.insert(
                        "Einige OptiFine-Regeln nennen Blöcke oder Gegenstände mit Nummern. Seit \
                         1.13 gibt es nur noch Namen, diese Regeln bleiben wirkungslos."
                            .into(),
                    );
                }
            }
            if endung == "properties" {
                t = eigenschaften(&pfad, &t, &namen);
            } else if endung == "json"
                && let Ok(mut wert) = serde_json::from_str(&t)
                && besuchen(&mut wert, Ordner::Modell, &mut |art, n| {
                    (art == Art::Textur).then(|| namen.textur(n)).flatten()
                })
            {
                t = wert.to_string();
            }
            if t != text {
                neu = Some(t);
            }
        }
        if neu.is_none() && ziel == pfad {
            continue;
        }
        let Some(alt) = stand.dateien.remove(&pfad) else {
            continue;
        };
        let spur = stand.spur.remove(&pfad).unwrap_or(Spur::Umbenannt);
        let (inhalt, spur) = match neu {
            Some(t) => (
                Inhalt::Roh(Rc::new(t.into_bytes())),
                spur.max(Spur::Angepasst),
            ),
            None => (alt, spur),
        };
        stand.spur.insert(ziel.clone(), spur);
        stand.dateien.entry(ziel).or_insert(inhalt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kachelnamen_wandern_mit() {
        let n = Namen::neu(3, true);
        let t = eigenschaften(
            "assets/minecraft/optifine/ctm/gras/a.properties",
            "matchTiles=grass_top stone\ntiles=0-3 textures/blocks/grass_top.png\nmethod=random",
            &n,
        );
        assert_eq!(
            t,
            "matchTiles=grass_block_top stone\ntiles=0-3 textures/block/grass_block_top.png\nmethod=random"
        );
        let t = eigenschaften(
            "assets/minecraft/optifine/ctm/grass_top.properties",
            "method=ctm",
            &n,
        );
        assert_eq!(t, "method=ctm\nmatchTiles=grass_block_top\n");
    }

    #[test]
    fn eigene_dateien_behalten_ihren_namen() {
        let n = Namen::neu(3, true);
        let text = "type=item\nitems=diamond_sword\ntexture=stone\n";
        assert_eq!(
            eigenschaften("assets/minecraft/optifine/cit/a.properties", text, &n),
            text
        );
    }
}
