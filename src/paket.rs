//! Liest ein Resource Pack, verkleinert und prüft es und schreibt es neu.

use crate::bild;
use crate::pruefung::{self, Befund, Inhalt, Schwere, befund};
use crate::versionen;
use flate2::{Compression, write::DeflateEncoder};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read, Write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Schutz vor ZIP-Dateien, die sich beim Entpacken riesig aufblähen.
const GRENZE_GESAMT: u64 = 1024 * 1024 * 1024;
const GRENZE_DATEI: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Optionen {
    /// Packformate, für die je eine Datei entsteht. Leer: Version bleibt wie sie ist.
    pub ziele: Vec<u32>,
    /// Langsamer, dafür noch etwas kleiner.
    pub gruendlich: bool,
    /// Systemdateien und Arbeitsdateien weglassen.
    pub aufraeumen: bool,
}

impl Default for Optionen {
    fn default() -> Self {
        Optionen {
            ziele: Vec::new(),
            gruendlich: false,
            aufraeumen: true,
        }
    }
}

pub struct Ausgabe {
    pub format: Option<u32>,
    pub zip: Vec<u8>,
}

#[derive(Default)]
pub struct Bericht {
    pub eingabe: usize,
    pub quelle: Option<u32>,
    pub dateien: usize,
    pub bilder: usize,
    pub bilder_kleiner: usize,
    pub bilder_vorher: usize,
    pub bilder_nachher: usize,
    pub belassen: BTreeMap<&'static str, usize>,
    pub entfernt: Vec<String>,
    pub befunde: Vec<Befund>,
}

pub struct Ergebnis {
    pub ausgaben: Vec<Ausgabe>,
    pub bericht: Bericht,
}

impl Ergebnis {
    pub fn als_json(&self) -> Value {
        let b = &self.bericht;
        json!({
            "eingabe": b.eingabe,
            "quelle": b.quelle.map(|f| json!({"format": f, "label": versionen::label(f)})),
            "dateien": b.dateien,
            "bilder": {
                "anzahl": b.bilder,
                "kleiner": b.bilder_kleiner,
                "vorher": b.bilder_vorher,
                "nachher": b.bilder_nachher,
                "belassen": b.belassen,
            },
            "entfernt": b.entfernt,
            "befunde": b.befunde.iter().map(|f| json!({
                "schwere": f.schwere.name(), "datei": f.datei, "text": f.text,
            })).collect::<Vec<_>>(),
            "ausgaben": self.ausgaben.iter().map(|a| json!({
                "format": a.format,
                "label": a.format.map(versionen::label),
                "bytes": a.zip.len(),
            })).collect::<Vec<_>>(),
        })
    }
}

struct Datei {
    name: String,
    daten: Vec<u8>,
}

/// Dateien, die Betriebssysteme und Malprogramme hinterlassen.
fn ist_muell(name: &str) -> bool {
    let klein = name.to_lowercase();
    let datei = klein.rsplit('/').next().unwrap_or("");
    klein
        .split('/')
        .any(|t| ["__macosx", ".git", ".vscode", ".idea"].contains(&t))
        || [
            "thumbs.db",
            "desktop.ini",
            ".ds_store",
            ".gitignore",
            ".gitattributes",
        ]
        .contains(&datei)
        || datei.starts_with("._")
        || [
            ".psd",
            ".xcf",
            ".pdn",
            ".kra",
            ".aseprite",
            ".bbmodel",
            ".bak",
            ".tmp",
            "~",
        ]
        .iter()
        .any(|e| datei.ends_with(e))
}

fn auspacken(zip: &[u8], befunde: &mut Vec<Befund>) -> Result<Vec<Datei>, String> {
    let mut archiv = ZipArchive::new(Cursor::new(zip))
        .map_err(|_| "Das ist keine lesbare ZIP-Datei.".to_string())?;
    let mut dateien: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut gesamt = 0u64;
    for n in 0..archiv.len() {
        let mut e = archiv.by_index(n).map_err(|f| match f {
            zip::result::ZipError::UnsupportedArchive(_) => {
                "Die ZIP-Datei ist verschlüsselt oder nutzt ein Verfahren, das Minecraft nicht lesen kann.".to_string()
            }
            f => format!("Eintrag {} ist nicht lesbar: {f}", n + 1),
        })?;
        if e.is_dir() {
            continue;
        }
        let name = e
            .name()
            .replace('\\', "/")
            .trim_start_matches("./")
            .trim_start_matches('/')
            .to_string();
        let mut daten = Vec::new();
        match e.by_ref().take(GRENZE_DATEI + 1).read_to_end(&mut daten) {
            Ok(_) => {}
            Err(f) => {
                befunde.push(befund(
                    Schwere::Fehler,
                    &name,
                    format!("Im ZIP beschädigt und deshalb weggelassen ({f})"),
                ));
                continue;
            }
        }
        gesamt += daten.len() as u64;
        if daten.len() as u64 > GRENZE_DATEI || gesamt > GRENZE_GESAMT {
            return Err(
                "Das Pack ist entpackt größer als 1 GB, das ist zu viel für dieses Werkzeug."
                    .into(),
            );
        }
        if dateien.insert(name.clone(), daten).is_some() {
            befunde.push(befund(
                Schwere::Warnung,
                &name,
                "Doppelt im ZIP, nur die letzte Fassung bleibt",
            ));
        }
    }
    Ok(dateien
        .into_iter()
        .map(|(name, daten)| Datei { name, daten })
        .collect())
}

/// Liegt das Pack in einem Unterordner, erkennt Minecraft es nicht.
fn unterordner(dateien: &[Datei]) -> Option<String> {
    if dateien.iter().any(|d| d.name == "pack.mcmeta") {
        return None;
    }
    dateien
        .iter()
        .filter_map(|d| d.name.strip_suffix("/pack.mcmeta"))
        .filter(|p| !p.to_lowercase().contains("__macosx"))
        .min_by_key(|p| (p.matches('/').count(), p.len()))
        .map(|p| format!("{p}/"))
}

/// Entfernt Leerraum außerhalb von Texten. Zahlen und Reihenfolge bleiben, wie sie sind.
fn json_kompakt(text: &str) -> String {
    let mut aus = String::with_capacity(text.len());
    let (mut im_text, mut maskiert) = (false, false);
    for z in text.chars() {
        if im_text {
            aus.push(z);
            match (maskiert, z) {
                (true, _) => maskiert = false,
                (false, '\\') => maskiert = true,
                (false, '"') => im_text = false,
                _ => {}
            }
        } else if !matches!(z, ' ' | '\t' | '\r' | '\n') {
            aus.push(z);
            im_text = z == '"';
        }
    }
    aus
}

fn ist_json(name: &str) -> bool {
    name.ends_with(".json") || name.ends_with(".mcmeta")
}

fn json_pruefen(d: &mut Datei, befunde: &mut Vec<Befund>) -> Option<Value> {
    let ohne_marke = d
        .daten
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(&d.daten);
    let Ok(text) = std::str::from_utf8(ohne_marke) else {
        befunde.push(befund(Schwere::Fehler, &d.name, "Kein gültiger UTF-8-Text"));
        return None;
    };
    match serde_json::from_str::<Value>(text) {
        Ok(wert) => {
            let kurz = json_kompakt(text).into_bytes();
            if kurz.len() < d.daten.len() {
                d.daten = kurz;
            }
            Some(wert)
        }
        Err(f) => {
            // Manche Dateien liest das Spiel großzügiger, zum Beispiel mit Kommentaren.
            befunde.push(befund(
                Schwere::Warnung,
                &d.name,
                format!(
                    "Kein sauberes JSON (Zeile {}, Spalte {}), bleibt unverändert",
                    f.line(),
                    f.column()
                ),
            ));
            None
        }
    }
}

fn zip_schreiben(dateien: &[Datei], mcmeta: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let fehler = |f: zip::result::ZipError| format!("ZIP konnte nicht geschrieben werden: {f}");
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let mut reihe: Vec<&Datei> = dateien.iter().collect();
    reihe.sort_by_key(|d| (d.name != "pack.mcmeta", d.name != "pack.png", &d.name));
    for d in reihe {
        let daten = match mcmeta {
            Some(m) if d.name == "pack.mcmeta" => m,
            _ => &d.daten,
        };
        // Fertig gepackte Bilder noch einmal zu packen, macht sie oft größer.
        let mut probe = DeflateEncoder::new(Vec::new(), Compression::best());
        let gepackt = probe
            .write_all(daten)
            .and_then(|()| probe.finish())
            .map_err(|f| f.to_string())?;
        let art = if gepackt.len() < daten.len() {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        let mut wie = SimpleFileOptions::default()
            .compression_method(art)
            .unix_permissions(0o644);
        if art == CompressionMethod::Deflated {
            wie = wie.compression_level(Some(9));
        }
        z.start_file(d.name.as_str(), wie).map_err(fehler)?;
        z.write_all(daten).map_err(|f| f.to_string())?;
    }
    Ok(z.finish().map_err(fehler)?.into_inner())
}

fn anzahl_dateien(n: usize) -> String {
    if n == 1 {
        "1 Datei".into()
    } else {
        format!("{n} Dateien")
    }
}

fn umbrueche(dateien: &[Datei], quelle: u32, ziele: &[u32], befunde: &mut Vec<Befund>) {
    for u in versionen::UMBRUECHE {
        let betroffen: Vec<String> = ziele
            .iter()
            .filter(|&&z| (quelle < u.ab) != (z < u.ab))
            .map(|&z| versionen::label(z))
            .collect();
        let anzahl = dateien.iter().filter(|d| (u.betrifft)(&d.name)).count();
        if !betroffen.is_empty() && anzahl > 0 {
            befunde.push(befund(
                Schwere::Warnung,
                "",
                format!(
                    "Fassung für {}: {} Betroffen: {}.",
                    betroffen.join(", "),
                    u.text,
                    anzahl_dateien(anzahl)
                ),
            ));
        }
    }
}

/// `fortschritt` bekommt die Zahl der erledigten und aller Dateien.
pub fn pressen(
    zip: &[u8],
    opt: &Optionen,
    mut fortschritt: impl FnMut(usize, usize),
) -> Result<Ergebnis, String> {
    let mut b = Bericht {
        eingabe: zip.len(),
        ..Default::default()
    };
    let mut dateien = auspacken(zip, &mut b.befunde)?;

    if let Some(vorne) = unterordner(&dateien) {
        let davor = dateien.len();
        dateien.retain_mut(|d| match d.name.strip_prefix(vorne.as_str()) {
            Some(rest) => {
                d.name = rest.to_string();
                true
            }
            None => false,
        });
        let mut text = format!(
            "Das Pack lag im Unterordner „{}“, Minecraft hätte es nicht erkannt. Ist behoben",
            vorne.trim_end_matches('/')
        );
        if davor > dateien.len() {
            text += &format!(
                ". Weggelassen, weil außerhalb davon: {}",
                anzahl_dateien(davor - dateien.len())
            );
        }
        b.befunde.push(befund(Schwere::Warnung, "", text));
    }
    if opt.aufraeumen {
        let weg = &mut b.entfernt;
        dateien.retain(|d| {
            let muell = ist_muell(&d.name);
            if muell {
                weg.push(d.name.clone());
            }
            !muell
        });
    }
    if !dateien
        .iter()
        .any(|d| d.name.starts_with("assets/") || d.name == "pack.mcmeta")
    {
        return Err("In der ZIP-Datei steckt kein Resource Pack: Es fehlen pack.mcmeta und der Ordner assets.".into());
    }

    // Zuerst alle JSON-Dateien, denn die Version entscheidet über die Bilder.
    let mut werte: HashMap<String, Value> = HashMap::new();
    for d in dateien.iter_mut().filter(|d| ist_json(&d.name)) {
        if let Some(w) = json_pruefen(d, &mut b.befunde) {
            werte.insert(d.name.clone(), w);
        }
    }
    if !dateien.iter().any(|d| d.name == "pack.mcmeta") {
        let text = if opt.ziele.is_empty() {
            "Fehlt. Ohne diese Datei erkennt Minecraft das Pack nicht. Wähle eine Zielversion, dann wird sie angelegt"
        } else {
            "Hat gefehlt und wurde neu angelegt"
        };
        b.befunde.push(befund(Schwere::Fehler, "pack.mcmeta", text));
        if !opt.ziele.is_empty() {
            dateien.push(Datei {
                name: "pack.mcmeta".into(),
                daten: Vec::new(),
            });
        }
    }
    let mcmeta = werte.get("pack.mcmeta").cloned();
    b.quelle = mcmeta.as_ref().and_then(versionen::quellformat);
    if mcmeta.is_some() && b.quelle.is_none() {
        b.befunde.push(befund(
            Schwere::Fehler,
            "pack.mcmeta",
            "Die Angabe des Packformats fehlt oder ist keine Zahl",
        ));
    }

    let aeltestes = opt.ziele.iter().copied().min().or(b.quelle);
    let graustufen_ok = aeltestes.is_some_and(|f| f >= 4);
    let mut masse: HashMap<String, (u32, u32)> = HashMap::new();
    let gesamt = dateien.len();
    for (n, d) in dateien.iter_mut().enumerate() {
        fortschritt(n, gesamt);
        if !d.name.to_lowercase().ends_with(".png") {
            continue;
        }
        b.bilder += 1;
        b.bilder_vorher += d.daten.len();
        if let Some(art) = bild::fremdes_format(&d.daten) {
            let text = match art {
                "unbekannt" => "Beschädigt: Das ist kein Bild".to_string(),
                art => format!("Heißt .png, ist aber ein {art}-Bild. Minecraft zeigt es nicht an"),
            };
            b.befunde.push(befund(Schwere::Fehler, &d.name, text));
        } else {
            match bild::verkleinern(&d.daten, opt.gruendlich, graustufen_ok) {
                Ok(e) => {
                    masse.insert(d.name.clone(), (e.breite, e.hoehe));
                    if let Some(grund) = e.belassen {
                        *b.belassen.entry(grund).or_default() += 1;
                    }
                    if let Some(neu) = e.neu {
                        b.bilder_kleiner += 1;
                        d.daten = neu;
                    }
                }
                Err(f) => b.befunde.push(befund(
                    Schwere::Fehler,
                    &d.name,
                    format!("Beschädigtes Bild: {f}"),
                )),
            }
        }
        b.bilder_nachher += d.daten.len();
    }
    fortschritt(gesamt, gesamt);

    b.dateien = dateien.len();
    let inhalt = Inhalt {
        pfade: dateien
            .iter()
            .map(|d| d.name.as_str())
            .collect::<BTreeSet<_>>(),
        json: werte.iter().map(|(k, w)| (k.as_str(), w.clone())).collect(),
        masse: masse.iter().map(|(k, m)| (k.as_str(), *m)).collect(),
        format: b.quelle,
    };
    b.befunde.extend(pruefung::alles(&inhalt));

    let mut ziele = opt.ziele.clone();
    ziele.sort_unstable();
    ziele.dedup();
    let mut ausgaben = Vec::new();
    if ziele.is_empty() {
        ausgaben.push(Ausgabe {
            format: b.quelle,
            zip: zip_schreiben(&dateien, None)?,
        });
    } else {
        if let Some(q) = b.quelle {
            umbrueche(&dateien, q, &ziele, &mut b.befunde);
        }
        if mcmeta.as_ref().is_some_and(|m| m.get("overlays").is_some()) {
            b.befunde.push(befund(
                Schwere::Hinweis,
                "pack.mcmeta",
                "Das Pack enthält Zusatzordner für bestimmte Versionen (overlays). Sie bleiben unverändert, prüfe sie im Spiel",
            ));
        }
        for format in ziele {
            let meta =
                versionen::auf_format(mcmeta.as_ref().unwrap_or(&json!({})), format).to_string();
            ausgaben.push(Ausgabe {
                format: Some(format),
                zip: zip_schreiben(&dateien, Some(meta.as_bytes()))?,
            });
        }
    }
    b.befunde
        .sort_by(|x, y| (x.schwere, &x.datei, &x.text).cmp(&(y.schwere, &y.datei, &y.text)));
    Ok(Ergebnis {
        ausgaben,
        bericht: b,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bild::tests::png_aus;

    fn zip_aus(dateien: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, daten) in dateien {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(daten).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn lesen(zip: &[u8]) -> BTreeMap<String, Vec<u8>> {
        let mut b = Vec::new();
        let d = auspacken(zip, &mut b).unwrap();
        assert!(b.is_empty());
        d.into_iter().map(|d| (d.name, d.daten)).collect()
    }

    const META: &[u8] =
        b"{\n  \"pack\": {\n    \"pack_format\": 46,\n    \"description\": \"Mein  Pack\"\n  }\n}";

    #[test]
    fn ganzer_durchlauf_mit_mehreren_zielen() {
        let png = png_aus(16, 16, |x, y| {
            [(x / 4) as u8 * 60, (y / 4) as u8 * 60, 9, 255]
        });
        let zip = zip_aus(&[
            ("pack.mcmeta", META),
            ("assets/minecraft/textures/block/stone.png", &png),
            ("assets/minecraft/textures/block/Thumbs.db", b"x"),
            (
                "assets/minecraft/lang/de_de.json",
                b"{ \"a b\" : \"c  \\\" d\" }",
            ),
        ]);
        let mut schritte = Vec::new();
        let opt = Optionen {
            ziele: vec![104, 64, 104],
            ..Default::default()
        };
        let e = pressen(&zip, &opt, |n, g| schritte.push((n, g))).unwrap();
        assert_eq!(e.ausgaben.len(), 2);
        assert_eq!(schritte.last(), Some(&(3, 3)));
        assert_eq!(
            e.bericht.entfernt,
            ["assets/minecraft/textures/block/Thumbs.db"]
        );
        assert_eq!(e.bericht.bilder_kleiner, 1);
        let alt = lesen(&e.ausgaben[0].zip);
        let neu = lesen(&e.ausgaben[1].zip);
        assert_eq!(
            alt["assets/minecraft/lang/de_de.json"],
            b"{\"a b\":\"c  \\\" d\"}"
        );
        let m: Value = serde_json::from_slice(&alt["pack.mcmeta"]).unwrap();
        assert_eq!(
            m,
            json!({"pack": {"pack_format": 64, "description": "Mein  Pack"}})
        );
        let m: Value = serde_json::from_slice(&neu["pack.mcmeta"]).unwrap();
        assert_eq!(
            m,
            json!({"pack": {"min_format": 104, "max_format": 104, "description": "Mein  Pack"}})
        );
        assert!(e.bericht.befunde.is_empty(), "{:?}", e.bericht.befunde);
    }

    #[test]
    fn unterordner_wird_aufgeloest() {
        let zip = zip_aus(&[
            ("Mein Pack/pack.mcmeta", META),
            ("Mein Pack/assets/minecraft/x.txt", b"x"),
            ("liesmich.txt", b"y"),
        ]);
        let e = pressen(&zip, &Optionen::default(), |_, _| {}).unwrap();
        let d = lesen(&e.ausgaben[0].zip);
        assert_eq!(
            d.keys().collect::<Vec<_>>(),
            ["assets/minecraft/x.txt", "pack.mcmeta"]
        );
        assert!(
            e.bericht.befunde[0]
                .text
                .contains("außerhalb davon: 1 Datei")
        );
    }

    #[test]
    fn kaputtes_wird_gemeldet_und_bleibt_drin() {
        let zip = zip_aus(&[
            ("pack.mcmeta", META),
            ("assets/minecraft/textures/item/a.png", b"kein Bild"),
            (
                "assets/minecraft/textures/item/b.png",
                &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0],
            ),
            ("assets/minecraft/models/item/c.json", b"{ // Kommentar\n}"),
        ]);
        let e = pressen(&zip, &Optionen::default(), |_, _| {}).unwrap();
        assert_eq!(e.bericht.befunde.len(), 3);
        let d = lesen(&e.ausgaben[0].zip);
        assert_eq!(d["assets/minecraft/textures/item/a.png"], b"kein Bild");
        assert_eq!(
            d["assets/minecraft/models/item/c.json"],
            b"{ // Kommentar\n}"
        );
    }

    #[test]
    fn fremde_dateien_werden_abgelehnt() {
        assert!(pressen(b"kein zip", &Optionen::default(), |_, _| {}).is_err());
        assert!(
            pressen(
                &zip_aus(&[("foto.txt", b"x")]),
                &Optionen::default(),
                |_, _| {}
            )
            .is_err()
        );
    }

    #[test]
    fn fehlende_mcmeta_wird_mit_ziel_angelegt() {
        let zip = zip_aus(&[("assets/minecraft/x.txt", b"x")]);
        let e = pressen(
            &zip,
            &Optionen {
                ziele: vec![1],
                ..Default::default()
            },
            |_, _| {},
        )
        .unwrap();
        let m: Value = serde_json::from_slice(&lesen(&e.ausgaben[0].zip)["pack.mcmeta"]).unwrap();
        assert_eq!(m["pack"]["pack_format"], 1);
    }

    #[test]
    fn warnt_bei_umbruechen_zwischen_versionen() {
        let zip = zip_aus(&[
            ("pack.mcmeta", META),
            ("assets/minecraft/textures/block/a.txt", b"x"),
        ]);
        let e = pressen(
            &zip,
            &Optionen {
                ziele: vec![1, 55],
                ..Default::default()
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(e.bericht.befunde.len(), 1);
        assert!(e.bericht.befunde[0].text.contains("1.6.1 – 1.8.9"));
        assert!(!e.bericht.befunde[0].text.contains("1.21.5"));
    }

    #[test]
    fn zweiter_durchlauf_aendert_nichts_mehr() {
        let png = png_aus(32, 32, |x, y| [(x * y) as u8, x as u8, y as u8, 255]);
        let zip = zip_aus(&[
            ("pack.mcmeta", META),
            ("assets/minecraft/textures/item/a.png", &png),
        ]);
        let eins = pressen(&zip, &Optionen::default(), |_, _| {})
            .unwrap()
            .ausgaben
            .remove(0)
            .zip;
        let zwei = pressen(&eins, &Optionen::default(), |_, _| {})
            .unwrap()
            .ausgaben
            .remove(0)
            .zip;
        assert_eq!(eins, zwei);
    }
}
