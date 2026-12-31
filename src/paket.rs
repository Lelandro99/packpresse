//! Liest ein Resource Pack, bringt es in andere Spielversionen, verkleinert und prüft es.

use crate::bild::{self, Bild, Gelesen};
use crate::pruefung::{self, Befund, Schwere, befund};
use crate::umwandeln::{self, Dateien, Inhalt, Umbau};
use crate::versionen::{self, VERSIONEN};
use flate2::{Compression, write::DeflateEncoder};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read, Write};
use std::rc::Rc;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Schutz vor ZIP-Dateien, die sich beim Entpacken riesig aufblähen.
const GRENZE_GESAMT: u64 = 1024 * 1024 * 1024;
const GRENZE_DATEI: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Optionen {
    /// Stufen, für die je eine Datei entsteht. Leer: Version bleibt wie sie ist.
    pub ziele: Vec<usize>,
    /// Für welche Stufe das Pack gebaut ist. `None`: selbst herausfinden.
    pub quelle: Option<usize>,
    /// Langsamer, dafür noch etwas kleiner.
    pub gruendlich: bool,
    /// Systemdateien und Arbeitsdateien weglassen.
    pub aufraeumen: bool,
}

impl Default for Optionen {
    fn default() -> Self {
        Optionen {
            ziele: Vec::new(),
            quelle: None,
            gruendlich: false,
            aufraeumen: true,
        }
    }
}

pub struct Ausgabe {
    pub stufe: Option<usize>,
    pub zip: Vec<u8>,
    /// `None`, wenn das Pack schon zu dieser Version passte.
    pub umbau: Option<Umbau>,
}

#[derive(Default)]
pub struct Bericht {
    pub eingabe: usize,
    pub quelle: Option<usize>,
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

fn umbau_json(u: &Umbau) -> Value {
    let mut weg: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (datei, grund) in &u.weg {
        weg.entry(grund).or_default().push(datei);
    }
    json!({
        "umbenannt": u.umbenannt,
        "angepasst": u.angepasst,
        "geschnitten": u.geschnitten,
        "gezeichnet": u.gezeichnet,
        "ergaenzt": u.ergaenzt,
        "ohne_gegenstueck": u.ohne_gegenstueck,
        "weg": weg.iter().map(|(g, d)| json!({"grund": g, "dateien": d})).collect::<Vec<_>>(),
        "luecken": u.luecken_text(),
        "hinweise": u.hinweise,
    })
}

impl Ergebnis {
    pub fn als_json(&self) -> Value {
        let b = &self.bericht;
        json!({
            "eingabe": b.eingabe,
            "quelle": b.quelle.map(|s| json!({"stufe": s, "label": versionen::label(s)})),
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
                "stufe": a.stufe,
                "label": a.stufe.map(versionen::label),
                "bytes": a.zip.len(),
                "umbau": a.umbau.as_ref().map(umbau_json),
            })).collect::<Vec<_>>(),
        })
    }
}

#[derive(Clone)]
struct Datei {
    name: String,
    daten: Rc<Vec<u8>>,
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
        .map(|(name, daten)| Datei {
            name,
            daten: Rc::new(daten),
        })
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
        .unwrap_or(d.daten.as_slice());
    let Ok(text) = std::str::from_utf8(ohne_marke) else {
        befunde.push(befund(Schwere::Fehler, &d.name, "Kein gültiger UTF-8-Text"));
        return None;
    };
    match serde_json::from_str::<Value>(text) {
        Ok(wert) => {
            let kurz = json_kompakt(text).into_bytes();
            if kurz.len() < d.daten.len() {
                d.daten = Rc::new(kurz);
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

/// Merkt sich je Datei, ob sich Packen lohnt. Bei vielen Zielversionen spart das viel Zeit.
type Lohnt = HashMap<*const Vec<u8>, bool>;

fn zip_schreiben(
    dateien: &[Datei],
    mcmeta: Option<&[u8]>,
    lohnt: &mut Lohnt,
) -> Result<Vec<u8>, String> {
    let fehler = |f: zip::result::ZipError| format!("ZIP konnte nicht geschrieben werden: {f}");
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let mut reihe: Vec<&Datei> = dateien.iter().collect();
    reihe.sort_by_key(|d| (d.name != "pack.mcmeta", d.name != "pack.png", &d.name));
    for d in reihe {
        let eigene = mcmeta.filter(|_| d.name == "pack.mcmeta");
        let daten = eigene.unwrap_or(&d.daten);
        // Fertig gepackte Bilder noch einmal zu packen, macht sie oft größer.
        let bekannt = lohnt.get(&Rc::as_ptr(&d.daten)).copied();
        let packen = match bekannt.filter(|_| eigene.is_none()) {
            Some(p) => p,
            None => {
                let mut probe = DeflateEncoder::new(Vec::new(), Compression::best());
                let gepackt = probe
                    .write_all(daten)
                    .and_then(|()| probe.finish())
                    .map_err(|f| f.to_string())?;
                gepackt.len() < daten.len()
            }
        };
        if eigene.is_none() {
            lohnt.insert(Rc::as_ptr(&d.daten), packen);
        }
        let mut wie = SimpleFileOptions::default()
            .compression_method(if packen {
                CompressionMethod::Deflated
            } else {
                CompressionMethod::Stored
            })
            .unix_permissions(0o644);
        if packen {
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

/// Liest aus einer Original-Spieldatei die Texturen, mit denen sich Sammelbilder ergänzen lassen.
pub fn original_lesen(jar: &[u8]) -> Result<(usize, Dateien), String> {
    let mut archiv = ZipArchive::new(Cursor::new(jar))
        .map_err(|_| "Die Spieldatei ist nicht lesbar.".to_string())?;
    let mut dateien = Vec::new();
    for n in 0..archiv.len() {
        let mut e = archiv.by_index(n).map_err(|f| f.to_string())?;
        let name = e.name().to_string();
        let bild = name.starts_with("assets/minecraft/textures/") && name.ends_with(".png");
        if !bild && name != "version.json" {
            continue;
        }
        let mut daten = Vec::new();
        e.by_ref()
            .take(GRENZE_DATEI)
            .read_to_end(&mut daten)
            .map_err(|f| f.to_string())?;
        dateien.push((name, Rc::new(daten)));
    }
    umwandeln::original_lesen(dateien)
}

/// Ein Zusatzordner aus der pack.mcmeta samt den Formaten, für die er gilt.
struct Zusatz {
    ordner: String,
    von: u32,
    bis: u32,
}

fn zusatzordner(mcmeta: Option<&Value>) -> Vec<Zusatz> {
    let eintraege = mcmeta
        .and_then(|m| m.get("overlays")?.get("entries")?.as_array())
        .map(Vec::as_slice)
        .unwrap_or_default();
    eintraege
        .iter()
        .filter_map(|e| {
            let (von, bis) = versionen::bereich(e)?;
            Some(Zusatz {
                ordner: format!("{}/", e.get("directory")?.as_str()?.trim_matches('/')),
                von,
                bis,
            })
        })
        .collect()
}

/// Legt die Zusatzordner, die für ein Format gelten, über das Grundpack. Spätere gewinnen.
fn einebnen(dateien: &[Datei], zusatz: &[Zusatz], format: u32) -> Vec<Datei> {
    let mut aus: BTreeMap<&str, &Datei> = dateien
        .iter()
        .filter(|d| !zusatz.iter().any(|z| d.name.starts_with(&z.ordner)))
        .map(|d| (d.name.as_str(), d))
        .collect();
    for z in zusatz.iter().filter(|z| (z.von..=z.bis).contains(&format)) {
        for d in dateien {
            if let Some(rest) = d.name.strip_prefix(&z.ordner) {
                aus.insert(rest, d);
            }
        }
    }
    aus.into_iter()
        .map(|(name, d)| Datei {
            name: name.to_string(),
            daten: d.daten.clone(),
        })
        .collect()
}

/// Bis 1.12 stellte das Spiel Graustufen-PNGs heller dar als andere Bilder.
/// Diese Umrechnung hält das Aussehen fest.
fn wie_im_alten_spiel(b: &mut Bild) {
    for p in b.rgba.as_chunks_mut::<4>().0.iter_mut() {
        let l = f64::from(p[0]) / 255.0;
        let s = if l <= 0.003_130_8 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        };
        let s = (s * 255.0).round() as u8;
        p[..3].copy_from_slice(&[s, s, s]);
    }
    b.graustufen = false;
}

fn ist_png(name: &str) -> bool {
    name.to_lowercase().ends_with(".png")
}

fn grau_gelesen(daten: &[u8]) -> Option<Bild> {
    // Der Farbtyp steht immer an derselben Stelle im Kopf der Datei.
    if !matches!(daten.get(25), Some(0 | 4)) {
        return None;
    }
    match bild::lesen(daten) {
        Ok(Gelesen::Bild(b)) if b.graustufen => Some(b),
        _ => None,
    }
}

/// Alle Zielfassungen, noch mit ungepackten Bildern.
fn fassungen(
    dateien: &[Datei],
    zusatz: &[Zusatz],
    angegeben: &[usize],
    quelle: usize,
    opt: &Optionen,
    originale: &HashMap<usize, Dateien>,
) -> Vec<(usize, Dateien, Option<Umbau>)> {
    let mut gruppen: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &z in &opt.ziele {
        let von = match (zusatz.is_empty(), angegeben) {
            (false, [erste, .., letzte]) => z.clamp(*erste, *letzte),
            _ => quelle,
        };
        gruppen.entry(von).or_default().push(z);
    }
    let mut fertig = Vec::new();
    for (von, ziele) in gruppen {
        let eben;
        let quelle = if zusatz.is_empty() {
            dateien
        } else {
            eben = einebnen(dateien, zusatz, VERSIONEN[von].format);
            &eben
        };
        let roh = quelle.iter().map(|d| (d.name.clone(), d.daten.clone()));
        let mut eingelesen = umwandeln::einlesen(roh, von);
        if von < 4 && ziele.iter().any(|&z| z >= 4) {
            for (name, inhalt) in &mut eingelesen {
                if let Inhalt::Roh(daten) = inhalt
                    && ist_png(name)
                    && let Some(mut b) = grau_gelesen(daten)
                {
                    wie_im_alten_spiel(&mut b);
                    *inhalt = Inhalt::Bild(Rc::new(b));
                }
            }
        }
        let (gleich, anders): (Vec<usize>, Vec<usize>) = ziele.into_iter().partition(|&z| {
            z == von || (angegeben.contains(&z) && umwandeln::passt_schon(&eingelesen, von, z))
        });
        for z in gleich {
            fertig.push((z, eingelesen.clone(), None));
        }
        let neu = umwandeln::umwandeln(eingelesen, von, &anders, originale, opt.aufraeumen);
        fertig.extend(neu.into_iter().map(|(z, d, u)| (z, d, Some(u))));
    }
    fertig.sort_by_key(|(z, ..)| *z);
    fertig
}

/// Verkleinerte Bilder, damit gleiche Bilder mehrerer Fassungen nur einmal Arbeit machen.
#[derive(Default)]
struct Fertig {
    roh: HashMap<*const Vec<u8>, Rc<Vec<u8>>>,
    ohne_grau: HashMap<*const Vec<u8>, Rc<Vec<u8>>>,
    bilder: HashMap<*const Bild, Rc<Vec<u8>>>,
}

impl Fertig {
    fn bild(&mut self, b: &Rc<Bild>, opt: &Optionen) -> Result<Rc<Vec<u8>>, String> {
        if let Some(d) = self.bilder.get(&Rc::as_ptr(b)) {
            return Ok(d.clone());
        }
        let d = Rc::new(bild::packen(b, opt.gruendlich)?);
        self.bilder.insert(Rc::as_ptr(b), d.clone());
        Ok(d)
    }

    fn png(&mut self, daten: &Rc<Vec<u8>>, grau_ok: bool, opt: &Optionen) -> Rc<Vec<u8>> {
        let ptr = Rc::as_ptr(daten);
        if !grau_ok {
            if let Some(d) = self.ohne_grau.get(&ptr) {
                return d.clone();
            }
            if let Some(mut b) = grau_gelesen(daten) {
                b.graustufen = false;
                if let Ok(d) = bild::packen(&b, opt.gruendlich) {
                    let d = Rc::new(d);
                    self.ohne_grau.insert(ptr, d.clone());
                    return d;
                }
            }
        }
        self.roh.get(&ptr).unwrap_or(daten).clone()
    }
}

/// `originale` sind Spieldateien aus `original_lesen`, geordnet nach ihrer Stufe.
/// `fortschritt` bekommt die Zahl der erledigten und aller Arbeitsschritte.
/// Ein ausgepacktes Pack mit allem, was sich vor der Umwandlung darüber sagen lässt.
struct Eingelesen {
    dateien: Vec<Datei>,
    werte: HashMap<String, Value>,
    zusatz: Vec<Zusatz>,
    /// Die Stufen, die das Pack selbst nennt.
    angegeben: Vec<usize>,
}

fn einlesen(zip: &[u8], opt: &Optionen, b: &mut Bericht) -> Result<Eingelesen, String> {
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
        let uralt = ["terrain.png", "textures/blocks/", "gui/items.png"];
        if dateien
            .iter()
            .any(|d| uralt.iter().any(|u| d.name.contains(u)))
        {
            return Err("Das ist ein Texture Pack für Minecraft 1.5 oder älter. Diese Packs sind noch ganz anders aufgebaut, umwandeln lassen sich Packs ab 1.6.1.".into());
        }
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
                daten: Rc::default(),
            });
        }
    }
    let mcmeta = werte.get("pack.mcmeta").cloned();
    let formate = mcmeta.as_ref().and_then(versionen::quellformat);
    if mcmeta.is_some() && formate.is_none() {
        b.befunde.push(befund(
            Schwere::Fehler,
            "pack.mcmeta",
            "Die Angabe des Packformats fehlt oder ist keine Zahl",
        ));
    }

    let zusatz = zusatzordner(mcmeta.as_ref());
    let mut angegeben = formate.map_or(Vec::new(), |(von, bis)| versionen::stufen_zu(von, bis));
    // Eigene Modelle über „overrides“ wirken nur bis 1.21.3, auch wenn das Pack mehr verspricht.
    let alte_modelle = zusatz.is_empty()
        && !werte.keys().any(|p| p.contains("/items/"))
        && werte
            .iter()
            .any(|(p, w)| p.contains("/models/item/") && w.get("overrides").is_some());
    if alte_modelle && angegeben.first().is_some_and(|&s| s < 20) {
        angegeben.retain(|&s| s < 20);
    }
    let pfade = dateien.iter().map(|d| d.name.as_str());
    let erkannt = umwandeln::stufe_erkennen(pfade, &angegeben);
    b.quelle = opt.quelle.or(erkannt.map(|e| e.0));
    if let (None, Some((s, true)), Some((f, _))) = (opt.quelle, erkannt, formate) {
        b.befunde.push(befund(
            Schwere::Warnung,
            "pack.mcmeta",
            format!(
                "Nennt Packformat {f}, die Dateinamen passen aber zu {}. Danach richtet sich die Umwandlung",
                versionen::label(s)
            ),
        ));
    }
    let neuestes = VERSIONEN[VERSIONEN.len() - 1].format;
    if let Some((von, _)) = formate.filter(|f| f.0 > neuestes) {
        b.befunde.push(befund(
            Schwere::Warnung,
            "pack.mcmeta",
            format!(
                "Packformat {von} ist neuer als alles, was der Texturepack Transformer kennt. Er behandelt das Pack wie eines für {}",
                versionen::label(VERSIONEN.len() - 1)
            ),
        ));
    }

    Ok(Eingelesen {
        dateien,
        werte,
        zusatz,
        angegeben,
    })
}

/// Bilder, an denen man ein Pack erkennt, mit altem und neuem Namen.
const VORSCHAU: [&[&str]; 10] = [
    &["items/diamond_sword", "item/diamond_sword"],
    &["items/diamond_pickaxe", "item/diamond_pickaxe"],
    &["items/bow_standby", "item/bow"],
    &["items/apple_golden", "item/golden_apple"],
    &["items/ender_pearl", "item/ender_pearl"],
    &["items/diamond_chestplate", "item/diamond_chestplate"],
    &["blocks/diamond_ore", "block/diamond_ore"],
    &["blocks/tnt_side", "block/tnt_side"],
    &["blocks/bookshelf", "block/bookshelf"],
    &["blocks/obsidian", "block/obsidian"],
];

/// Was ein Pack ist, ohne es zu verarbeiten: die erkannte Stufe und ein paar Bilder daraus.
pub fn ansehen(zip: &[u8]) -> Result<(Option<usize>, Vec<Vec<u8>>), String> {
    let mut b = Bericht::default();
    let e = einlesen(zip, &Optionen::default(), &mut b)?;
    let bild = |name: &str| {
        let ende = format!("assets/minecraft/textures/{name}.png");
        let d = e.dateien.iter().find(|d| d.name.ends_with(&ende))?;
        matches!(bild::lesen(&d.daten), Ok(Gelesen::Bild(_))).then(|| d.daten.to_vec())
    };
    let bilder = VORSCHAU
        .iter()
        .filter_map(|namen| namen.iter().find_map(|n| bild(n)))
        .collect();
    Ok((b.quelle, bilder))
}

pub fn pressen(
    zip: &[u8],
    opt: &Optionen,
    originale: &HashMap<usize, Dateien>,
    mut fortschritt: impl FnMut(usize, usize),
) -> Result<Ergebnis, String> {
    let mut opt = opt.clone();
    opt.ziele.retain(|&z| z < VERSIONEN.len());
    opt.ziele.sort_unstable();
    opt.ziele.dedup();
    let mut b = Bericht {
        eingabe: zip.len(),
        ..Default::default()
    };
    let Eingelesen {
        mut dateien,
        werte,
        zusatz,
        angegeben,
    } = einlesen(zip, &opt, &mut b)?;

    let mut rohe = Vec::new();
    if !opt.ziele.is_empty() {
        // Ohne jeden Anhaltspunkt ist es gleich, wo die Umwandlung beginnt.
        let quelle = b.quelle.unwrap_or(opt.ziele[0]);
        rohe = fassungen(&dateien, &zusatz, &angegeben, quelle, &opt, originale);
        if !zusatz.is_empty() {
            b.befunde.push(befund(
                Schwere::Hinweis,
                "pack.mcmeta",
                "Das Pack enthält Zusatzordner für bestimmte Versionen (overlays). Jede Fassung enthält davon nur, was zu ihr gehört",
            ));
        }
    }

    let mut neue: HashMap<*const Bild, Rc<Bild>> = HashMap::new();
    for (_, d, _) in &rohe {
        for i in d.values() {
            if let Inhalt::Bild(x) = i {
                neue.insert(Rc::as_ptr(x), x.clone());
            }
        }
    }
    let gesamt = dateien.len() + neue.len() + rohe.len().max(1);
    let mut erledigt = 0;
    let mut weiter = || {
        fortschritt(erledigt, gesamt);
        erledigt += 1;
    };

    let grau_ok = b.quelle.is_some_and(|q| q >= 4) || opt.ziele.first().is_some_and(|&z| z >= 4);
    let mut fertig = Fertig::default();
    let mut masse: HashMap<String, (u32, u32)> = HashMap::new();
    for d in &dateien {
        weiter();
        if !ist_png(&d.name) {
            continue;
        }
        b.bilder += 1;
        b.bilder_vorher += d.daten.len();
        let mut groesse = d.daten.len();
        if let Some(art) = bild::fremdes_format(&d.daten) {
            let text = match art {
                "unbekannt" => "Beschädigt: Das ist kein Bild".to_string(),
                art => format!("Heißt .png, ist aber ein {art}-Bild. Minecraft zeigt es nicht an"),
            };
            b.befunde.push(befund(Schwere::Fehler, &d.name, text));
        } else {
            match bild::verkleinern(&d.daten, opt.gruendlich, grau_ok) {
                Ok(e) => {
                    masse.insert(d.name.clone(), (e.breite, e.hoehe));
                    if let Some(grund) = e.belassen {
                        *b.belassen.entry(grund).or_default() += 1;
                    }
                    if let Some(neu) = e.neu {
                        b.bilder_kleiner += 1;
                        groesse = neu.len();
                        fertig.roh.insert(Rc::as_ptr(&d.daten), Rc::new(neu));
                    }
                }
                Err(f) => b.befunde.push(befund(
                    Schwere::Fehler,
                    &d.name,
                    format!("Beschädigtes Bild: {f}"),
                )),
            }
        }
        b.bilder_nachher += groesse;
    }

    b.dateien = dateien.len();
    let inhalt = pruefung::Inhalt {
        pfade: dateien
            .iter()
            .map(|d| d.name.as_str())
            .collect::<BTreeSet<_>>(),
        json: werte.iter().map(|(k, w)| (k.as_str(), w.clone())).collect(),
        masse: masse.iter().map(|(k, m)| (k.as_str(), *m)).collect(),
        format: b.quelle.map(|s| VERSIONEN[s].format),
    };
    b.befunde.extend(pruefung::alles(&inhalt));

    for x in neue.values() {
        weiter();
        fertig.bild(x, &opt)?;
    }
    let mut lohnt = Lohnt::new();
    let mut ausgaben = Vec::new();
    if rohe.is_empty() {
        weiter();
        for d in &mut dateien {
            if ist_png(&d.name) {
                d.daten = fertig.png(&d.daten, true, &opt);
            }
        }
        ausgaben.push(Ausgabe {
            stufe: b.quelle,
            zip: zip_schreiben(&dateien, None, &mut lohnt)?,
            umbau: None,
        });
    }
    // Die Adressen dienen als Schlüssel, deshalb bleiben alle Fassungen bis zum Ende liegen.
    let mut behalten = Vec::new();
    for (stufe, dateien, umbau) in &mut rohe {
        weiter();
        let mut reihe = Vec::with_capacity(dateien.len());
        for (name, inhalt) in dateien.iter() {
            let daten = match inhalt {
                Inhalt::Roh(d) if ist_png(name) => {
                    let grau_ok = *stufe >= 4 || b.quelle.is_some_and(|q| q < 4);
                    fertig.png(d, grau_ok, &opt)
                }
                Inhalt::Roh(d) | Inhalt::Json(_, Some(d)) => d.clone(),
                Inhalt::Json(dok, None) => Rc::new(dok.wert.to_string().into_bytes()),
                Inhalt::Bild(x) => fertig.bild(x, &opt)?,
            };
            reihe.push(Datei {
                name: name.clone(),
                daten,
            });
        }
        let format = VERSIONEN[*stufe].format;
        let meta = versionen::auf_format(werte.get("pack.mcmeta").unwrap_or(&json!({})), format)
            .to_string();
        ausgaben.push(Ausgabe {
            stufe: Some(*stufe),
            zip: zip_schreiben(&reihe, Some(meta.as_bytes()), &mut lohnt)?,
            umbau: umbau.take(),
        });
        behalten.push(reihe);
    }
    fortschritt(gesamt, gesamt);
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

    fn pressen(
        zip: &[u8],
        opt: &Optionen,
        fortschritt: impl FnMut(usize, usize),
    ) -> Result<Ergebnis, String> {
        super::pressen(zip, opt, &HashMap::new(), fortschritt)
    }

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
        d.into_iter().map(|d| (d.name, d.daten.to_vec())).collect()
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
            ziele: vec![29, 23, 29],
            ..Default::default()
        };
        let e = pressen(&zip, &opt, |n, g| schritte.push((n, g))).unwrap();
        assert_eq!(e.ausgaben.len(), 2);
        assert_eq!(schritte.last(), Some(&(5, 5)));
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
                ziele: vec![0],
                ..Default::default()
            },
            |_, _| {},
        )
        .unwrap();
        let m: Value = serde_json::from_slice(&lesen(&e.ausgaben[0].zip)["pack.mcmeta"]).unwrap();
        assert_eq!(m["pack"]["pack_format"], 1);
    }

    #[test]
    fn umwandlung_benennt_um_und_passt_verweise_an() {
        let png = png_aus(16, 16, |x, y| [x as u8, y as u8, 9, 255]);
        let zip = zip_aus(&[
            ("pack.mcmeta", b"{\"pack\":{\"pack_format\":1,\"description\":\"x\"}}"),
            ("assets/minecraft/textures/blocks/grass_top.png", &png),
            ("assets/minecraft/textures/items/diamond_sword.png", &png),
            (
                "assets/minecraft/models/item/diamond_sword.json",
                b"{\"parent\":\"builtin/generated\",\"textures\":{\"layer0\":\"items/diamond_sword\"}}",
            ),
        ]);
        let opt = Optionen {
            ziele: vec![0, 29],
            ..Default::default()
        };
        let e = pressen(&zip, &opt, |_, _| {}).unwrap();
        assert!(e.ausgaben[0].umbau.is_none());
        assert_eq!(e.ausgaben[1].umbau.as_ref().unwrap().umbenannt, 2);
        let neu = lesen(&e.ausgaben[1].zip);
        assert!(neu.contains_key("assets/minecraft/textures/block/grass_block_top.png"));
        assert!(neu.contains_key("assets/minecraft/textures/item/diamond_sword.png"));
        let m: Value =
            serde_json::from_slice(&neu["assets/minecraft/models/item/diamond_sword.json"])
                .unwrap();
        let bild = m["textures"]["layer0"].as_str().unwrap();
        assert_eq!(bild.trim_start_matches("minecraft:"), "item/diamond_sword");
    }

    fn umgewandelt(von: u32, ziel: usize, bilder: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
        let meta = format!("{{\"pack\":{{\"pack_format\":{von},\"description\":\"x\"}}}}");
        let mut dateien = vec![("pack.mcmeta", meta.as_bytes())];
        dateien.extend(bilder);
        let opt = Optionen {
            ziele: vec![ziel],
            ..Default::default()
        };
        lesen(
            &pressen(&zip_aus(&dateien), &opt, |_, _| {})
                .unwrap()
                .ausgaben[0]
                .zip,
        )
    }

    fn bild_aus(dateien: &BTreeMap<String, Vec<u8>>, name: &str) -> Bild {
        match bild::lesen(&dateien[&format!("assets/minecraft/textures/{name}.png")]) {
            Ok(Gelesen::Bild(b)) => b,
            _ => panic!("{name}"),
        }
    }

    #[test]
    fn ansehen_erkennt_version_und_bilder() {
        let png = png_aus(16, 16, |x, y| [x as u8, y as u8, 9, 255]);
        let zip = zip_aus(&[
            (
                "pack.mcmeta",
                b"{\"pack\":{\"pack_format\":1,\"description\":\"x\"}}",
            ),
            ("assets/minecraft/textures/items/diamond_sword.png", &png),
            ("assets/minecraft/textures/blocks/tnt_side.png", b"kaputt"),
        ]);
        let (stufe, bilder) = ansehen(&zip).unwrap();
        assert_eq!((stufe, bilder), (Some(0), vec![png]));
        assert!(ansehen(b"kein zip").is_err());
    }

    #[test]
    fn inventar_bekommt_das_feld_fuer_die_zweite_hand() {
        const INVENTAR: &str = "assets/minecraft/textures/gui/container/inventory.png";
        let png = png_aus(256, 256, |x, y| [x as u8, y as u8, 9, 255]);
        let neu = bild_aus(
            &umgewandelt(1, 1, &[(INVENTAR, &png)]),
            "gui/container/inventory",
        );
        // Das Feld stammt aus dem ersten Rüstungsfeld, der Rahmen aus den Ecken des großen.
        assert_eq!(neu.punkt(76, 61), [7, 7, 9, 255]);
        assert_eq!(neu.punkt(141, 166), [0, 166, 9, 255]);
        assert_eq!(neu.punkt(188, 189), [119, 197, 9, 255]);
        // Das Handwerksfeld ist nach rechts oben gerückt.
        assert_eq!(neu.punkt(97, 17), [87, 25, 9, 255]);
    }

    #[test]
    fn bett_aus_bloecken_und_zurueck() {
        let teile = ["top", "end", "side"];
        let namen: Vec<String> = ["head", "feet"]
            .iter()
            .flat_map(|h| teile.map(|t| format!("blocks/bed_{h}_{t}")))
            .collect();
        let pfad = |n: &str| format!("assets/minecraft/textures/{n}.png");
        let pfade: Vec<String> = namen.iter().map(|n| pfad(n)).collect();
        let bilder: Vec<Vec<u8>> = (0..6)
            .map(|n| {
                // Vor 1.12 waren die Beine zwei Punkte breit, daneben war das Bild durchsichtig.
                let loch = move |x, y| n % 3 != 0 && (y < 7 || y > 12 && (2..14).contains(&x));
                png_aus(16, 16, move |x, y| {
                    let a = if loch(x, y) { 0 } else { 255 };
                    [x as u8, y as u8, n, a]
                })
            })
            .collect();
        let alt: Vec<(&str, &[u8])> = pfade
            .iter()
            .zip(&bilder)
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        let neu = umgewandelt(1, 3, &alt);
        let bett = bild_aus(&neu, "entity/bed/red");
        assert_eq!((bett.breite, bett.hoehe), (64, 64));
        // Liegefläche, Unterseite und alle Flächen des ersten Beins sind gefüllt.
        for (x, y) in [
            (6, 6),
            (21, 21),
            (28, 6),
            (43, 43),
            (53, 0),
            (58, 2),
            (50, 3),
            (61, 5),
        ] {
            assert_eq!(bett.punkt(x, y)[3], 255, "{x} {y}");
        }
        let zurueck = umgewandelt(
            3,
            0,
            &[(&pfad("entity/bed/red"), &neu[&pfad("entity/bed/red")])],
        );
        for (n, name) in (0u8..).zip(&namen) {
            let b = bild_aus(&zurueck, name);
            for (x, y) in (0..16).flat_map(|y| (0..16).map(move |x| (x, y))) {
                if n % 3 == 0 || (7..13).contains(&y) {
                    assert_eq!(b.punkt(x, y), [x as u8, y as u8, n, 255], "{name} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn alle_bettfarben_bekommen_die_gemeinsamen_teile() {
        const ROT: &str = "assets/minecraft/textures/entity/bed/red.png";
        const BLAU: &str = "assets/minecraft/textures/entity/bed/blue.png";
        let bett = |f: u8| png_aus(64, 64, move |x, y| [x as u8, y as u8, f, 255]);
        let (rot, blau) = (bett(1), bett(2));
        let neu = umgewandelt(75, 29, &[(ROT, &rot), (BLAU, &blau)]);
        // Ohne schwarzes Bett liefert das erste vorhandene die Unterseite, hier das blaue.
        assert_eq!(
            bild_aus(&neu, "block/bed_down").punkt(0, 0),
            [43, 21, 2, 255]
        );
        let bilder: Vec<(&str, &[u8])> = neu
            .iter()
            .filter(|(p, _)| p.ends_with(".png"))
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect();
        let zurueck = umgewandelt(104, 25, &bilder);
        for (name, f) in [("entity/bed/red", 1), ("entity/bed/blue", 2)] {
            let b = bild_aus(&zurueck, name);
            assert_eq!(b.punkt(10, 10), [10, 10, f, 255]);
            assert_eq!(b.punkt(28, 6), [28, 6, 2, 255]);
            assert_eq!(b.punkt(10, 2), [10, 2, 2, 255]);
        }
    }

    #[test]
    fn bossbalken_wechselt_das_bild() {
        const SYMBOLE: &str = "assets/minecraft/textures/gui/icons.png";
        let png = png_aus(256, 256, |x, y| [200, 0, (x + y) as u8 / 2, 255]);
        let neu = umgewandelt(1, 1, &[(SYMBOLE, &png)]);
        let balken = bild_aus(&neu, "gui/bars");
        assert_eq!(balken.punkt(7, 3), [200, 0, 42, 255]);
        assert_eq!(balken.punkt(7, 23), [200, 46, 0, 255]);
        assert_eq!(balken.punkt(7, 63), [200, 200, 200, 255]);
        assert_eq!(balken.punkt(7, 90)[3], 0);
        let gruen = png_aus(256, 256, |_, y| [0, 100 + y as u8 / 2, 0, 255]);
        let alt = umgewandelt(
            2,
            0,
            &[
                (SYMBOLE, &png),
                ("assets/minecraft/textures/gui/bars.png", &gruen),
            ],
        );
        let symbole = bild_aus(&alt, "gui/icons");
        assert_eq!(symbole.punkt(9, 74), [0, 100, 0, 255]);
        assert_eq!(symbole.punkt(9, 83), [0, 104, 0, 255]);
        assert_eq!(symbole.punkt(9, 84), [200, 0, 46, 255]);
    }

    #[test]
    fn sattel_liegt_seit_1_21_5_in_einem_eigenen_bild() {
        const PFERD: &str = "assets/minecraft/textures/entity/horse/horse_white.png";
        const ESEL: &str = "assets/minecraft/textures/entity/horse/donkey.png";
        const SATTEL: &str = "assets/minecraft/textures/entity/equipment/horse_saddle/saddle.png";
        let voll = png_aus(128, 128, |x, y| [x as u8, y as u8, 5, 255]);
        let neu = bild_aus(
            &umgewandelt(46, 21, &[(PFERD, &voll)]),
            "entity/equipment/horse_saddle/saddle",
        );
        assert_eq!((neu.breite, neu.punkt(60, 40)), (128, [60, 40, 5, 255]));
        assert_eq!((neu.punkt(50, 30)[3], neu.punkt(0, 60)[3]), (0, 0));
        // Zurück: Das Pferd bekommt den feineren Sattel, der Esel ohne eigenen einen schlichten.
        let nackt = png_aus(64, 64, |x, y| {
            [x as u8, y as u8, 7, if y < 21 { 0 } else { 255 }]
        });
        let alt = umgewandelt(55, 20, &[(PFERD, &nackt), (ESEL, &nackt), (SATTEL, &voll)]);
        assert!(!alt.contains_key(SATTEL));
        let pferd = bild_aus(&alt, "entity/horse/horse_white");
        assert_eq!((pferd.breite, pferd.punkt(60, 40)), (128, [60, 40, 5, 255]));
        assert_eq!(pferd.punkt(2, 90), [1, 45, 7, 255]);
        let esel = bild_aus(&alt, "entity/horse/donkey");
        assert_eq!((esel.breite, esel.punkt(40, 4)[3]), (64, 255));
    }

    #[test]
    fn pferdeleder_bekommt_eine_leere_auflage() {
        const LEDER: &str = "assets/minecraft/textures/entity/equipment/horse_body/leather.png";
        let png = png_aus(64, 64, |x, y| [x as u8, y as u8, 5, 255]);
        let neu = umgewandelt(69, 25, &[(LEDER, &png)]);
        let auflage = bild_aus(&neu, "entity/equipment/horse_body/leather_overlay");
        assert!(
            !auflage.sichtbar() && bild_aus(&neu, "entity/equipment/horse_body/leather").sichtbar()
        );
    }

    #[test]
    fn pfeile_bekommen_eine_rueckseite() {
        const PFEIL: &str = "assets/minecraft/textures/entity/arrow.png";
        let png = png_aus(64, 64, |x, y| {
            let voll = y < 10 && x < 32 || y < 20 && x < 10;
            [x as u8, y as u8, 3, if voll { 255 } else { 0 }]
        });
        let alt = bild_aus(
            &umgewandelt(1, 18, &[(PFEIL, &png)]),
            "entity/projectiles/arrow",
        );
        assert_eq!(alt.punkt(40, 4)[3], 0);
        let neu = bild_aus(
            &umgewandelt(1, 19, &[(PFEIL, &png)]),
            "entity/projectiles/arrow",
        );
        assert_eq!(neu.punkt(32, 4), [31, 4, 3, 255]);
        assert_eq!(neu.punkt(63, 9), [0, 9, 3, 255]);
        assert_eq!(neu.punkt(10, 12), [9, 12, 3, 255]);
        assert_eq!(neu.punkt(30, 12)[3], 0);
    }

    #[test]
    fn verschobene_bilder_finden_den_rueckweg() {
        let png = png_aus(64, 64, |x, y| [x as u8, y as u8, 9, 255]);
        let pfad = |n: &str| format!("assets/minecraft/textures/{n}.png");
        for (alt, neu) in [
            ("entity/arrow", "entity/projectiles/arrow"),
            ("entity/iron_golem", "entity/iron_golem/iron_golem"),
        ] {
            let vor = umgewandelt(1, 9, &[(&pfad(alt), &png)]);
            assert!(vor.contains_key(&pfad(neu)) && !vor.contains_key(&pfad(alt)));
            let zurueck = umgewandelt(7, 0, &[(&pfad(neu), &png)]);
            assert!(zurueck.contains_key(&pfad(alt)), "{alt}");
        }
    }

    #[test]
    fn zusatzdaten_kommen_dazu_ohne_eigene_zu_ersetzen() {
        let png = png_aus(16, 16, |x, y| [x as u8, y as u8, 3, 255]);
        let pfad = |n: &str| format!("assets/minecraft/textures/{n}.png");
        let (glas, laub) = (pfad("block/glass"), pfad("block/oak_leaves"));
        let (besatz, fremd) = (pfad("trims/entity/humanoid/bolt"), pfad("block/stone"));
        let film = format!("{laub}.mcmeta");
        let neu = umgewandelt(
            69,
            29,
            &[
                (&glas, &png),
                (&laub, &png),
                (&film, br#"{"animation":{}}"#),
                (&besatz, &png),
                (&fremd, &png),
            ],
        );
        let meta = |p: &str| {
            let m = neu.get(&format!("{p}.mcmeta"))?;
            serde_json::from_slice::<serde_json::Value>(m).ok()
        };
        assert_eq!(meta(&glas).unwrap()["texture"]["mipmap_strategy"], "mean");
        assert!(meta(&laub).unwrap().get("texture").is_none());
        assert_eq!(
            meta(&besatz).unwrap()["palette"]["base_palette"],
            "trim_base"
        );
        assert!(meta(&fremd).is_none());

        let neu = umgewandelt(84, 29, &[(&pfad("gui/sprites/toast/advancement"), &png)]);
        let kopie = pfad("gui/sprites/friends/toast_background");
        assert!(neu.contains_key(&kopie) && neu.contains_key(&format!("{kopie}.mcmeta")));
    }

    #[test]
    fn luecken_zaehlen_nur_fuer_bilder_der_zielversion() {
        // Den Wechsler für den Spielmodus gibt es erst ab 1.16.
        const FELD: &str = "assets/minecraft/textures/gui/sprites/gamemode_switcher/slot.png";
        let png = png_aus(26, 26, |x, y| [x as u8, y as u8, 9, 255]);
        let meta = br#"{"pack":{"min_format":104,"max_format":104,"description":"x"}}"#;
        let zip = zip_aus(&[("pack.mcmeta", meta), (FELD, &png)]);
        let opt = Optionen {
            ziele: vec![0, 13],
            ..Default::default()
        };
        let fertig = pressen(&zip, &opt, |_, _| {}).unwrap();
        let luecken = |n: usize| fertig.ausgaben[n].umbau.as_ref().unwrap().luecken.len();
        assert_eq!((luecken(0), luecken(1)), (0, 1));
    }

    #[test]
    fn wasser_wird_grau_und_wieder_blau() {
        const ALT: &str = "assets/minecraft/textures/blocks/water_still.png";
        const NEU: &str = "assets/minecraft/textures/block/water_still.png";
        let blau = png_aus(16, 16, |x, _| [40 + x as u8, 70, 228, 180]);
        let grau = bild_aus(&umgewandelt(1, 29, &[(ALT, &blau)]), "block/water_still");
        let [r, g, b, a] = grau.punkt(3, 3);
        assert!(r == g && g == b && a == 180);
        // 79,9 von 114,1: Die Biomfarbe darüber ergibt wieder die Helligkeit von vorher.
        assert!((178..=180).contains(&r), "{r}");
        let hell = png_aus(16, 16, |x, _| [170 + x as u8, 170, 170, 180]);
        let zurueck = bild_aus(&umgewandelt(104, 0, &[(NEU, &hell)]), "blocks/water_still");
        let [r, g, b, a] = zurueck.punkt(0, 0);
        assert!(b > g && g > r && a == 180);
    }

    #[test]
    fn echte_graustufen_behalten_ihr_aussehen() {
        let mut dunkel = Bild::leer(1, 1);
        for (vorher, nachher) in [(0, 0), (64, 137), (128, 188), (255, 255)] {
            dunkel.setze_punkt(0, 0, [vorher, vorher, vorher, 90]);
            wie_im_alten_spiel(&mut dunkel);
            assert_eq!(dunkel.punkt(0, 0), [nachher, nachher, nachher, 90]);
        }
    }

    #[test]
    fn zusatzordner_landen_nur_in_ihrer_fassung() {
        let a = png_aus(16, 16, |x, _| [x as u8, 0, 0, 255]);
        let b = png_aus(16, 16, |x, _| [0, x as u8, 0, 255]);
        let meta = br#"{"pack":{"pack_format":34,"supported_formats":[34,64],"description":"x"},
            "overlays":{"entries":[{"directory":"neu","formats":[46,64]}]}}"#;
        let zip = zip_aus(&[
            ("pack.mcmeta", meta),
            ("assets/minecraft/textures/block/stone.png", &a),
            ("neu/assets/minecraft/textures/block/stone.png", &b),
        ]);
        let opt = Optionen {
            ziele: vec![18, 20],
            ..Default::default()
        };
        let e = pressen(&zip, &opt, |_, _| {}).unwrap();
        for (aus, soll) in e.ausgaben.iter().zip([&a, &b]) {
            let d = lesen(&aus.zip);
            assert_eq!(d.len(), 2);
            let ist = bild::lesen(&d["assets/minecraft/textures/block/stone.png"]);
            let (Ok(Gelesen::Bild(ist)), Ok(Gelesen::Bild(soll))) = (ist, bild::lesen(soll)) else {
                panic!()
            };
            assert_eq!(ist.rgba, soll.rgba);
        }
    }

    #[test]
    fn uralte_packs_werden_erklaert() {
        let zip = zip_aus(&[("terrain.png", b"x"), ("pack.txt", b"x")]);
        let f = pressen(&zip, &Optionen::default(), |_, _| {})
            .err()
            .unwrap();
        assert!(f.contains("1.5 oder älter"));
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
