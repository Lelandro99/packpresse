//! Gegenstandsmodelle: Haltung in der Hand, Bedingungen, Drehwinkel und Texturatlanten.

use super::tabellen::{Sorte, bedingungen, gegenstaende, kennt};
use super::verweise::{Art, Ordner, besuchen, name_aus, pfad_zu};
use super::{Dateien, Dok, Inhalt, Spur, Stand, texturpfad};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

fn dok(dateien: &Dateien, name: &str) -> Option<Rc<Dok>> {
    match dateien.get(&pfad_zu(name, "models", ".json")) {
        Some(Inhalt::Json(d, _)) => Some(d.clone()),
        _ => None,
    }
}

fn eltern(wert: &Value) -> Option<&str> {
    let p = wert.get("parent")?.as_str()?;
    Some(p.strip_prefix("minecraft:").unwrap_or(p))
}

/// Geht die Elternkette im Pack hoch. Liefert die Dateien und den ersten Namen außerhalb.
fn kette(dateien: &Dateien, name: &str) -> (Vec<Rc<Dok>>, Option<String>) {
    let mut aus = Vec::new();
    let mut offen = Some(name.to_string());
    while let Some(n) = offen.take() {
        let Some(d) = dok(dateien, &n) else {
            return (aus, Some(n));
        };
        offen = eltern(&d.wert).map(str::to_string);
        aus.push(d);
        if aus.len() > 40 {
            break;
        }
    }
    (aus, None)
}

/// Ob ein Modell aus Quadern besteht und nicht aus einem flachen Bild.
fn raeumlich(dateien: &Dateien, name: &str) -> bool {
    let (dateien, aussen) = kette(dateien, name);
    dateien.iter().any(|d| d.wert.get("elements").is_some())
        || aussen.is_some_and(|n| n.starts_with("block/"))
}

// --- Haltung: 1.8 und 1.9 messen in verschiedenen Koordinaten. ---

type Matrix = [[f64; 3]; 3];
type Dreier = [f64; 3];

fn mal(a: &Matrix, b: &Matrix) -> Matrix {
    let mut c = [[0.0; 3]; 3];
    for (i, zeile) in c.iter_mut().enumerate() {
        for (j, wert) in zeile.iter_mut().enumerate() {
            *wert = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    c
}

fn mal_punkt(a: &Matrix, p: Dreier) -> Dreier {
    std::array::from_fn(|i| (0..3).map(|k| a[i][k] * p[k]).sum())
}

fn um(achse: usize, grad: f64) -> Matrix {
    let (s, c) = grad.to_radians().sin_cos();
    let (a, b) = ((achse + 1) % 3, (achse + 2) % 3);
    let mut m = [[0.0; 3]; 3];
    m[achse][achse] = 1.0;
    m[a][a] = c;
    m[b][b] = c;
    m[a][b] = -s;
    m[b][a] = s;
    m
}

/// 1.8 dreht erst um y, dann um x und z.
fn aus_alt(r: Dreier) -> Matrix {
    mal(&mal(&um(1, r[1]), &um(0, r[0])), &um(2, r[2]))
}

/// Seit 1.9 gilt die Reihenfolge x, y, z.
fn aus_neu(r: Dreier) -> Matrix {
    mal(&mal(&um(0, r[0]), &um(1, r[1])), &um(2, r[2]))
}

fn als_neu(m: &Matrix) -> Dreier {
    let y = m[0][2].clamp(-1.0, 1.0).asin();
    let (x, z) = if m[0][2].abs() > 0.99999 {
        (m[2][1].atan2(m[1][1]), 0.0)
    } else {
        ((-m[1][2]).atan2(m[2][2]), (-m[0][1]).atan2(m[0][0]))
    };
    [x, y, z].map(f64::to_degrees)
}

fn als_alt(m: &Matrix) -> Dreier {
    let x = (-m[1][2]).clamp(-1.0, 1.0).asin();
    let (y, z) = if m[1][2].abs() > 0.99999 {
        ((-m[2][0]).atan2(m[0][0]), 0.0)
    } else {
        (m[0][2].atan2(m[2][2]), m[1][0].atan2(m[1][1]))
    };
    [x, y, z].map(f64::to_degrees)
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Haltung {
    dreh: Dreier,
    ort: Dreier,
    gross: Dreier,
}

const fn haltung(dreh: Dreier, ort: Dreier, gross: f64) -> Haltung {
    Haltung {
        dreh,
        ort,
        gross: [gross, gross, gross],
    }
}

fn dreier(w: &Value, name: &str, sonst: f64) -> Dreier {
    std::array::from_fn(|i| {
        w.get(name)
            .and_then(|a| a.get(i))
            .and_then(Value::as_f64)
            .unwrap_or(sonst)
    })
}

impl Haltung {
    fn lesen(w: &Value) -> Haltung {
        Haltung {
            dreh: dreier(w, "rotation", 0.0),
            ort: dreier(w, "translation", 0.0),
            gross: dreier(w, "scale", 1.0),
        }
    }

    fn json(self) -> Value {
        let zahlen = |d: Dreier| -> Value {
            let runden = |v: f64| {
                let v = (v * 100.0).round() / 100.0;
                if v == v.trunc() {
                    json!(v as i64)
                } else {
                    json!(v)
                }
            };
            Value::Array(d.iter().map(|&v| runden(v)).collect())
        };
        json!({
            "rotation": zahlen(self.dreh),
            "translation": zahlen(self.ort),
            "scale": zahlen(self.gross),
        })
    }

    fn fast(self, b: Haltung) -> bool {
        let paare = |a: Dreier, b: Dreier| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02);
        paare(self.dreh, b.dreh) && paare(self.ort, b.ort) && paare(self.gross, b.gross)
    }
}

/// Zusammengehörige Werte der Originalspiele: vor 1.9, seit 1.9.
const DRITTE: [(Haltung, Haltung); 5] = [
    (
        haltung([-90.0, 0.0, 0.0], [0.0, 1.0, -3.0], 0.55),
        haltung([0.0, 0.0, 0.0], [0.0, 3.0, 1.0], 0.55),
    ),
    (
        haltung([0.0, 90.0, -35.0], [0.0, 1.25, -3.5], 0.85),
        haltung([0.0, -90.0, 55.0], [0.0, 4.0, 0.5], 0.85),
    ),
    (
        haltung([10.0, -45.0, 170.0], [0.0, 1.5, -2.75], 0.375),
        haltung([75.0, 45.0, 0.0], [0.0, 2.5, 0.0], 0.375),
    ),
    (
        haltung([5.0, 80.0, -45.0], [0.75, 0.0, 0.25], 1.0),
        haltung([-80.0, 260.0, -40.0], [-1.0, -2.0, 2.5], 0.9),
    ),
    (
        haltung([180.0, 90.0, -35.0], [0.0, 0.0, -3.5], 0.85),
        haltung([0.0, 90.0, 55.0], [0.0, 4.0, 2.5], 0.85),
    ),
];
const ERSTE: [(Haltung, Haltung); 3] = [
    (
        haltung([0.0, -135.0, 25.0], [0.0, 4.0, 2.0], 1.7),
        haltung([0.0, -90.0, 25.0], [1.13, 3.2, 1.13], 0.68),
    ),
    (
        haltung([0.0, 45.0, 25.0], [0.0, 4.0, 2.0], 1.7),
        haltung([0.0, 90.0, 25.0], [0.0, 1.6, 0.8], 0.68),
    ),
    (
        haltung([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 1.0),
        haltung([0.0, 45.0, 0.0], [0.0, 0.0, 0.0], 0.4),
    ),
];
/// Blöcke im Inventar: 1.8 drehte sie von selbst.
const GUI_BLOCK: Haltung = haltung([30.0, 225.0, 0.0], [0.0, 0.0, 0.0], 0.625);

/// Weitere Werte aus dem Original von 1.8, die seit 1.9 schon im Elternmodell stehen.
fn original_1_8(platz: &str, h: Haltung) -> bool {
    match platz {
        "thirdperson" => {
            DRITTE[..3]
                .iter()
                .any(|(a, _)| a.dreh == h.dreh && a.gross == h.gross)
                && h.ort[0] == 0.0
        }
        "firstperson" => {
            h.fast(ERSTE[0].0) || (h.dreh[0] == 0.0 && h.dreh[2] == 0.0 && h.gross == [1.0; 3])
        }
        "gui" => h.dreh[0] == 0.0 && h.dreh[2] == 0.0 && h.gross == [1.0; 3],
        _ => false,
    }
}

fn dritte_vor(h: Haltung) -> Haltung {
    if let Some((_, neu)) = DRITTE.iter().find(|(a, _)| a.fast(h)) {
        return *neu;
    }
    let c = um(0, 90.0);
    Haltung {
        dreh: als_neu(&mal(&c, &aus_alt(h.dreh))),
        ort: mal_punkt(&c, h.ort),
        gross: h.gross,
    }
}

fn dritte_zurueck(h: Haltung) -> Haltung {
    if let Some((alt, _)) = DRITTE.iter().find(|(_, n)| n.fast(h)) {
        return *alt;
    }
    let c = um(0, -90.0);
    Haltung {
        dreh: als_alt(&mal(&c, &aus_neu(h.dreh))),
        ort: mal_punkt(&c, h.ort),
        gross: h.gross,
    }
}

fn erste_vor(h: Haltung) -> Haltung {
    if let Some((_, neu)) = ERSTE.iter().find(|(a, _)| a.fast(h)) {
        return *neu;
    }
    let c = um(1, 45.0);
    Haltung {
        dreh: als_neu(&mal(&c, &aus_alt(h.dreh))),
        ort: mal_punkt(&c, h.ort).map(|v| v * 0.8),
        gross: h.gross.map(|v| v * 0.4),
    }
}

fn erste_zurueck(h: Haltung) -> Haltung {
    if let Some((alt, _)) = ERSTE.iter().find(|(_, n)| n.fast(h)) {
        return *alt;
    }
    let c = um(1, -45.0);
    Haltung {
        dreh: als_alt(&mal(&c, &aus_neu(h.dreh))),
        ort: mal_punkt(&c, h.ort).map(|v| v / 0.8),
        gross: h.gross.map(|v| v / 0.4),
    }
}

fn gui_vor(h: Haltung) -> Haltung {
    let c = aus_neu(GUI_BLOCK.dreh);
    Haltung {
        dreh: als_neu(&mal(&c, &aus_alt(h.dreh))),
        ort: mal_punkt(&c, h.ort).map(|v| v * 0.625),
        gross: h.gross.map(|v| v * 0.625),
    }
}

fn gui_zurueck(h: Haltung) -> Haltung {
    // Die Umkehrung einer Drehung ist ihre gespiegelte Matrix.
    let c = aus_neu(GUI_BLOCK.dreh);
    let c: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| c[j][i]));
    Haltung {
        dreh: als_alt(&mal(&c, &aus_neu(h.dreh))),
        ort: mal_punkt(&c, h.ort).map(|v| v / 0.625),
        gross: h.gross.map(|v| v / 0.625),
    }
}

/// Setzt `parent` an den Anfang, so wie es im Original steht.
fn mit_eltern(wert: &mut Value, name: &str) {
    if let Value::Object(o) = wert {
        let mut neu = Map::new();
        neu.insert("parent".into(), json!(name));
        neu.extend(
            o.iter()
                .filter(|(k, _)| *k != "parent")
                .map(|(k, w)| (k.clone(), w.clone())),
        );
        *o = neu;
    }
}

fn anzeige_setzen(wert: &mut Value, anzeige: Map<String, Value>) {
    if let Value::Object(o) = wert {
        if anzeige.is_empty() {
            o.shift_remove("display");
        } else {
            o.insert("display".into(), Value::Object(anzeige));
        }
    }
}

fn haltung_vor(stand: &mut Stand) {
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let Some(name) = name_aus(&pfad, "models", ".json") else {
            continue;
        };
        let mut wert = d.wert.clone();
        let vater = eltern(&d.wert).unwrap_or("").to_string();
        if vater == "builtin/clock" || vater == "builtin/compass" {
            // Seit 1.9 besteht die Anzeige aus vielen Einzelmodellen, die das Spiel mitbringt.
            stand.dateien.remove(&pfad);
            continue;
        }
        let bau = raeumlich(&stand.dateien, &name);
        let mut anzeige = match d.wert.get("display") {
            Some(Value::Object(a)) => a.clone(),
            _ => Map::new(),
        };
        let vom_original = !vater.is_empty() && dok(&stand.dateien, &vater).is_none();
        let dritte = anzeige
            .shift_remove("thirdperson")
            .map(|w| Haltung::lesen(&w));
        let erste = anzeige
            .shift_remove("firstperson")
            .map(|w| Haltung::lesen(&w));
        let gui = anzeige.get("gui").map(Haltung::lesen);
        let flach = vater == "builtin/generated";
        let geerbt = |platz: &str, h: Haltung| vom_original && original_1_8(platz, h);
        if flach {
            let hand = dritte.is_some_and(|h| h.fast(DRITTE[1].0));
            let rute = dritte.is_some_and(|h| h.fast(DRITTE[4].0));
            let neu = match (rute, hand) {
                (true, _) => "item/handheld_rod",
                (_, true) => "item/handheld",
                _ => "item/generated",
            };
            mit_eltern(&mut wert, neu);
            if let Some(h) = dritte
                && !rute
                && !geerbt("thirdperson", h)
            {
                anzeige.insert("thirdperson_righthand".into(), dritte_vor(h).json());
            }
            if let Some(h) = erste
                && !rute
                && !h.fast(ERSTE[0].0)
            {
                anzeige.insert("firstperson_righthand".into(), erste_vor(h).json());
            }
        } else {
            if let Some(h) = dritte
                && !geerbt("thirdperson", h)
            {
                anzeige.insert("thirdperson_righthand".into(), dritte_vor(h).json());
            }
            if let Some(h) = erste
                && !geerbt("firstperson", h)
            {
                anzeige.insert("firstperson_righthand".into(), erste_vor(h).json());
            }
            if bau && let Some(h) = gui {
                if geerbt("gui", h) {
                    anzeige.shift_remove("gui");
                } else {
                    anzeige.insert("gui".into(), gui_vor(h).json());
                }
            }
            if vater.is_empty() && d.wert.get("elements").is_some() {
                mit_eltern(&mut wert, "block/block");
            }
        }
        anzeige_setzen(&mut wert, anzeige);
        if wert != d.wert {
            stand.json_setzen(pfad, wert, d.schon_kaputt);
        }
    }
}

fn haltung_zurueck(stand: &mut Stand) {
    let mut gebraucht = BTreeSet::new();
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let Some(name) = name_aus(&pfad, "models", ".json") else {
            continue;
        };
        let mut wert = d.wert.clone();
        if let Value::Object(o) = &mut wert {
            o.shift_remove("overrides");
        }
        let (alle, aussen) = kette(&stand.dateien, &name);
        let bau = raeumlich(&stand.dateien, &name);
        let mut anzeige = match d.wert.get("display") {
            Some(Value::Object(a)) => a.clone(),
            _ => Map::new(),
        };
        for (neu, alt) in [
            ("thirdperson_righthand", "thirdperson"),
            ("firstperson_righthand", "firstperson"),
        ] {
            if let Some(w) = anzeige.shift_remove(neu) {
                let h = Haltung::lesen(&w);
                let h = if alt == "thirdperson" {
                    dritte_zurueck(h)
                } else {
                    erste_zurueck(h)
                };
                anzeige.insert(alt.into(), h.json());
            }
        }
        anzeige.shift_remove("thirdperson_lefthand");
        anzeige.shift_remove("firstperson_lefthand");
        if bau && let Some(h) = anzeige.get("gui").map(Haltung::lesen) {
            if h.fast(GUI_BLOCK) {
                anzeige.shift_remove("gui");
            } else {
                anzeige.insert("gui".into(), gui_zurueck(h).json());
            }
        }
        // In 1.8 gab es kein gemeinsames Elternmodell, jeder Gegenstand trug seine Haltung selbst.
        let ohne = !alle.iter().any(|d| {
            d.wert
                .get("display")
                .is_some_and(|a| a.get("thirdperson_righthand").is_some())
        });
        if name.starts_with("item/")
            && bau
            && ohne
            && aussen.as_deref().is_some_and(|n| n != "block/block")
        {
            anzeige.insert("thirdperson".into(), DRITTE[2].0.json());
        }
        anzeige_setzen(&mut wert, anzeige);
        if let Some(v) = eltern(&d.wert) {
            gebraucht.insert(v.to_string());
        }
        if wert != d.wert {
            stand.json_setzen(pfad, wert, d.schon_kaputt);
        }
    }
    let flach = |dritte: usize, erste: usize| {
        json!({
            "parent": "builtin/generated",
            "display": {
                "thirdperson": DRITTE[dritte].0.json(),
                "firstperson": ERSTE[erste].0.json(),
            }
        })
    };
    for (name, wert) in [
        ("item/generated", flach(0, 0)),
        ("item/handheld", flach(1, 0)),
        ("item/handheld_rod", flach(4, 1)),
        (
            "block/block",
            json!({ "display": { "thirdperson": DRITTE[2].0.json() } }),
        ),
    ] {
        if gebraucht.contains(name) && dok(&stand.dateien, name).is_none() {
            stand.json_setzen(pfad_zu(name, "models", ".json"), wert, false);
        }
    }
}

// --- Bedingungen: bis 1.21.3 im Modell, seitdem in eigenen Dateien. ---

/// Trägt die Bedingungen des Originals nach, die ein Pack aus einer anderen Version nicht nennt.
fn bedingungen_ergaenzen(stand: &mut Stand, stufe: usize, nur: &[&str]) {
    for (name, liste) in bedingungen() {
        if !nur.is_empty() && !nur.contains(name) {
            continue;
        }
        let ganz = format!("item/{name}");
        let Some(d) = dok(&stand.dateien, &ganz) else {
            continue;
        };
        if d.wert.get("overrides").is_some() {
            continue;
        }
        let mut aus = Vec::new();
        for (wenn, modell) in liste {
            let modell = format!("item/{modell}");
            if kennt(Sorte::Modell, &modell, stufe) || dok(&stand.dateien, &modell).is_some() {
                let wenn: Map<String, Value> = wenn
                    .iter()
                    .map(|(k, w)| (k.to_string(), json!(w)))
                    .collect();
                aus.push(json!({ "predicate": wenn, "model": modell }));
            }
        }
        if aus.is_empty() {
            continue;
        }
        let mut wert = d.wert.clone();
        wert["overrides"] = Value::Array(aus);
        stand.json_setzen(pfad_zu(&ganz, "models", ".json"), wert, d.schon_kaputt);
    }
}

type Bedingung = BTreeMap<String, f64>;

/// Baut aus einer alten Bedingung die Entsprechung ab 1.21.4.
fn pruefung(gegenstand: &str, was: &str, ab: f64, dann: &Value, sonst: &Value) -> Option<Value> {
    let schalter = |name: &str| {
        json!({
            "type": "condition", "property": name, "on_true": dann, "on_false": sonst
        })
    };
    let stufen = |name: &str, zusatz: Value| {
        let mut w = json!({
            "type": "range_dispatch", "property": name,
            "entries": [{ "threshold": ab, "model": dann }], "fallback": sonst
        });
        if let (Value::Object(w), Value::Object(z)) = (&mut w, zusatz) {
            w.extend(z);
        }
        w
    };
    let auswahl = |name: &str, wann: Value| {
        json!({
            "type": "select", "property": name,
            "cases": [{ "when": wann, "model": dann }], "fallback": sonst
        })
    };
    Some(match was {
        "pulling" | "blocking" | "throwing" | "tooting" => schalter("using_item"),
        "pull" if gegenstand == "crossbow" => stufen("crossbow/pull", json!({})),
        "pull" => stufen("use_duration", json!({ "scale": 0.05 })),
        "brushing" => stufen("use_cycle", json!({ "period": 10.0, "scale": 0.1 })),
        "broken" => schalter("broken"),
        "damaged" => schalter("damaged"),
        "damage" => stufen("damage", json!({ "normalize": true })),
        "cast" => schalter("fishing_rod/cast"),
        "charged" => auswahl("charge_type", json!(["arrow", "rocket"])),
        "firework" => auswahl("charge_type", json!("rocket")),
        "lefthanded" => auswahl("main_hand", json!("left")),
        "cooldown" => stufen("cooldown", json!({})),
        "filled" => stufen("bundle/fullness", json!({})),
        "time" => stufen("time", json!({ "source": "daytime" })),
        "angle" => {
            let ziel = if gegenstand == "recovery_compass" {
                "recovery"
            } else {
                "spawn"
            };
            stufen("compass", json!({ "target": ziel }))
        }
        _ => return None,
    })
}

struct Fall {
    wenn: Bedingung,
    modell: Value,
}

/// Der letzte passende Fall gewinnt, wie im alten Spiel.
fn stapel(gegenstand: &str, faelle: &[&Fall], sonst: &Value, fremd: &mut bool) -> Value {
    let anfang = faelle
        .iter()
        .rposition(|f| f.wenn.keys().all(|k| k == "custom_model_data"));
    let mut aus = anfang.map_or(sonst, |n| &faelle[n].modell).clone();
    for f in &faelle[anfang.map_or(0, |n| n + 1)..] {
        let mut innen = f.modell.clone();
        let mut geht = true;
        for (k, ab) in f.wenn.iter().filter(|(k, _)| *k != "custom_model_data") {
            match pruefung(gegenstand, k, *ab, &innen, &aus) {
                Some(w) => innen = w,
                None => geht = false,
            }
        }
        if geht {
            aus = innen;
        } else {
            *fremd = true;
        }
    }
    aus
}

fn zahl(w: &Value) -> f64 {
    match w {
        Value::Bool(b) => f64::from(u8::from(*b)),
        w => w.as_f64().unwrap_or(0.0),
    }
}

/// 1.21.4: Was früher im Modell stand, wandert in `items/<Name>.json`.
fn gegenstaende_vor(stand: &mut Stand) {
    let g = gegenstaende();
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let Some(ganz) = name_aus(&pfad, "models", ".json") else {
            continue;
        };
        let (raum, kurz) = ganz.split_once(':').unwrap_or(("minecraft", &ganz));
        let Some(name) = kurz.strip_prefix("item/") else {
            continue;
        };
        let eigen = raum != "minecraft";
        let ziel = format!("assets/{raum}/items/{name}.json");
        if (eigen && stand.ursprung < 19)
            || (!eigen && !kennt(Sorte::Gegenstand, name, 20))
            || stand.dateien.contains_key(&ziel)
        {
            continue;
        }
        let farbe: Option<Value> = g
            .farbe
            .get(name)
            .filter(|_| !eigen)
            .and_then(|t| serde_json::from_str(t).ok());
        let zeigen = |modell: &str| {
            let mut w = json!({ "type": "model", "model": modell });
            if let Some(f) = &farbe {
                w["tints"] = f.clone();
            }
            w
        };
        let mut faelle = Vec::new();
        let mut besonders = false;
        if let Some(Value::Array(a)) = d.wert.get("overrides") {
            for o in a {
                let Some(modell) = o.get("model").and_then(Value::as_str) else {
                    continue;
                };
                let modell = modell.strip_prefix("minecraft:").unwrap_or(modell);
                let mut wenn = Bedingung::new();
                if let Some(Value::Object(p)) = o.get("predicate") {
                    for (k, w) in p {
                        let k = k.strip_prefix("minecraft:").unwrap_or(k);
                        // Alles ab 0 gilt immer.
                        if zahl(w) > 0.0 {
                            wenn.insert(k.to_string(), zahl(w));
                        }
                    }
                }
                if wenn.contains_key("pull") {
                    wenn.remove("pulling");
                }
                if wenn.contains_key("firework") {
                    wenn.remove("charged");
                }
                besonders |=
                    wenn.contains_key("custom_model_data") || !kennt(Sorte::Modell, modell, 19);
                let wo = name_aus(&pfad_zu(modell, "models", ".json"), "models", ".json");
                faelle.push(Fall {
                    wenn,
                    modell: zeigen(wo.as_deref().unwrap_or(modell)),
                });
            }
        }
        if !eigen && !besonders && !g.fremd.contains(name) {
            continue;
        }
        let (alle, aussen) = kette(&stand.dateien, &ganz);
        let gebaut = aussen.as_deref() == Some("builtin/entity");
        if gebaut && !(besonders && name == "shield") {
            if besonders {
                stand.hinweise.insert(format!(
                    "Die Zusatzmodelle von „{name}“ ließen sich nicht übernehmen, weil das Spiel \
                     diesen Gegenstand selbst zeichnet."
                ));
            }
            continue;
        }
        drop(alle);
        let mut grund = zeigen(&ganz);
        if gebaut {
            let schild =
                |m: &str| json!({ "type": "special", "base": m, "model": { "type": "shield" } });
            grund = json!({
                "type": "condition", "property": "using_item",
                "on_true": schild("item/shield_blocking"), "on_false": schild("item/shield")
            });
            faelle.retain(|f| f.wenn.contains_key("custom_model_data"));
        }
        let mut fremd = false;
        let mut werte: Vec<f64> = faelle
            .iter()
            .filter_map(|f| f.wenn.get("custom_model_data").copied())
            .collect();
        werte.sort_by(f64::total_cmp);
        werte.dedup();
        let bis = |ab: Option<f64>| -> Vec<&Fall> {
            faelle
                .iter()
                .filter(|f| match (f.wenn.get("custom_model_data"), ab) {
                    (None, _) => true,
                    (Some(w), Some(ab)) => *w <= ab,
                    (Some(_), None) => false,
                })
                .collect()
        };
        let mut modell = stapel(name, &bis(None), &grund, &mut fremd);
        if !werte.is_empty() {
            let mut stufen = Vec::new();
            for w in werte {
                let m = stapel(name, &bis(Some(w)), &grund, &mut fremd);
                stufen.push(json!({ "threshold": w, "model": m }));
            }
            modell = json!({
                "type": "range_dispatch", "property": "custom_model_data",
                "entries": stufen, "fallback": modell
            });
        }
        if fremd {
            stand.hinweise.insert(format!(
                "Einzelne Bedingungen im Modell von „{name}“ gibt es seit 1.21.4 nicht mehr."
            ));
        }
        stand.json_setzen(ziel, json!({ "model": modell }), false);
    }
}

/// Übersetzt eine Beschreibung ab 1.21.4 in die alte Liste. Liefert, ob alles übertragbar war.
fn flach(wurzel: &Value, aus: &mut Vec<(Bedingung, String)>) -> bool {
    let mut ganz = true;
    let mut offen = vec![(wurzel, Bedingung::new())];
    let feld = |w: &Value, k: &str| -> String {
        let t = w.get(k).and_then(Value::as_str).unwrap_or("");
        t.strip_prefix("minecraft:").unwrap_or(t).to_string()
    };
    while let Some((w, wenn)) = offen.pop() {
        let mit = |k: &str, ab: f64| {
            let mut neu = wenn.clone();
            neu.insert(k.to_string(), ab);
            neu
        };
        match feld(w, "type").as_str() {
            "model" => aus.push((wenn, feld(w, "model"))),
            "condition" => {
                let k = match feld(w, "property").as_str() {
                    "using_item" => "using_item",
                    "broken" => "broken",
                    "damaged" => "damaged",
                    "fishing_rod/cast" => "cast",
                    _ => {
                        ganz = false;
                        offen.extend(w.get("on_false").map(|f| (f, wenn.clone())));
                        continue;
                    }
                };
                offen.extend(w.get("on_true").map(|f| (f, mit(k, 1.0))));
                offen.extend(w.get("on_false").map(|f| (f, wenn.clone())));
            }
            "range_dispatch" => {
                let k = match feld(w, "property").as_str() {
                    "custom_model_data" => "custom_model_data",
                    "use_duration" | "crossbow/pull" => "pull",
                    "use_cycle" => "brushing",
                    "damage" => "damage",
                    "cooldown" => "cooldown",
                    "bundle/fullness" => "filled",
                    _ => "",
                };
                let mut stufen: Vec<(f64, &Value)> = Vec::new();
                if let Some(Value::Array(a)) = w.get("entries") {
                    for e in a {
                        if let Some(m) = e.get("model") {
                            stufen.push((e.get("threshold").map_or(0.0, zahl), m));
                        }
                    }
                }
                stufen.sort_by(|a, b| b.0.total_cmp(&a.0));
                if k.is_empty() {
                    ganz = false;
                } else {
                    let klein = stufen.into_iter();
                    offen.extend(klein.map(|(ab, m)| (m, mit(k, ab))));
                }
                offen.extend(w.get("fallback").map(|f| (f, wenn.clone())));
            }
            "select" => {
                let was = feld(w, "property");
                if let Some(Value::Array(a)) = w.get("cases") {
                    for c in a.iter().rev() {
                        let Some(m) = c.get("model") else {
                            continue;
                        };
                        let wann = c.get("when").map(Value::to_string).unwrap_or_default();
                        let neu = match was.as_str() {
                            "main_hand" if wann.contains("left") => mit("lefthanded", 1.0),
                            "charge_type" if wann.contains("arrow") => mit("charged", 1.0),
                            "charge_type" if wann.contains("rocket") => {
                                let mut n = mit("charged", 1.0);
                                n.insert("firework".into(), 1.0);
                                n
                            }
                            _ => {
                                ganz = false;
                                continue;
                            }
                        };
                        offen.push((m, neu));
                    }
                }
                offen.extend(w.get("fallback").map(|f| (f, wenn.clone())));
            }
            "special" => {
                ganz = false;
                aus.push((wenn, feld(w, "base")));
            }
            "composite" => {
                ganz = false;
                let erstes = w.get("models").and_then(|m| m.get(0));
                offen.extend(erstes.map(|m| (m, wenn.clone())));
            }
            _ => ganz = false,
        }
    }
    ganz
}

fn gegenstaende_zurueck(stand: &mut Stand) {
    let werkzeug = &gegenstaende().werkzeug;
    for (pfad, d) in stand.json_in(Ordner::Gegenstand) {
        stand.dateien.remove(&pfad);
        stand.spur.remove(&pfad);
        let Some(name) = name_aus(&pfad, "items", ".json") else {
            continue;
        };
        let (raum, kurz) = name.split_once(':').unwrap_or(("minecraft", &name));
        let eigenes = if raum == "minecraft" {
            format!("item/{kurz}")
        } else {
            format!("{raum}:item/{kurz}")
        };
        let mut faelle = Vec::new();
        let Some(wurzel) = d.wert.get("model") else {
            continue;
        };
        let ganz = flach(wurzel, &mut faelle);
        let nur_original = raum == "minecraft"
            && faelle
                .iter()
                .all(|(w, m)| !w.contains_key("custom_model_data") && kennt(Sorte::Modell, m, 20));
        // Beschreibungen, die nur das Original wiederholen, bringt die ältere Version selbst mit.
        if nur_original && (!ganz || bedingungen().iter().any(|(n, _)| *n == kurz)) {
            continue;
        }
        if !ganz {
            stand.vereinfacht.insert(name.clone());
        }
        let Some(grund) = faelle
            .iter()
            .find(|(w, _)| w.is_empty())
            .map(|(_, m)| m.clone())
        else {
            continue;
        };
        let mut liste = Vec::new();
        for (wenn, modell) in faelle.iter().filter(|(w, _)| !w.is_empty()) {
            let mut alt = Map::new();
            for (k, w) in wenn {
                let k = match (k.as_str(), kurz) {
                    ("using_item", "shield") => "blocking",
                    ("using_item", "trident") => "throwing",
                    ("using_item", "goat_horn") => "tooting",
                    ("using_item", _) => "pulling",
                    (k, _) => k,
                };
                alt.insert(k.to_string(), json!(w));
            }
            liste.push(json!({ "predicate": alt, "model": modell }));
        }
        let vorhanden = dok(&stand.dateien, &eigenes);
        if grund == eigenes && liste.is_empty() {
            continue;
        }
        let mut wert = if grund != eigenes {
            let im_kreis = kette(&stand.dateien, &grund)
                .0
                .iter()
                .any(|d| eltern(&d.wert) == Some(eigenes.as_str()));
            if im_kreis {
                stand.weg.push((
                    pfad,
                    "das Modell baut auf einem gleichnamigen auf, das dabei ersetzt würde".into(),
                ));
                continue;
            }
            json!({ "parent": grund })
        } else if let Some(d) = &vorhanden {
            d.wert.clone()
        } else {
            let vater = if werkzeug.contains(kurz) {
                "item/handheld"
            } else {
                "item/generated"
            };
            json!({ "parent": vater, "textures": { "layer0": eigenes } })
        };
        if !liste.is_empty() {
            wert["overrides"] = Value::Array(liste);
        }
        stand.json_setzen(pfad_zu(&eigenes, "models", ".json"), wert, false);
    }
    bedingungen_ergaenzen(stand, 19, &[]);
}

// --- Kleinere Änderungen am Modellformat. ---

/// Bis 1.21.10 dreht ein Quader nur um eine Achse, bis 1.21.5 nur in Schritten von 22,5 Grad.
fn winkel_zurueck(stand: &mut Stand, nur_stufen: bool) {
    let mut gerundet = 0;
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let Some(Value::Array(teile)) = d.wert.get("elements") else {
            continue;
        };
        if !teile.iter().any(|t| t.get("rotation").is_some()) {
            continue;
        }
        let mut wert = d.wert.clone();
        let mut genau = true;
        for t in wert["elements"].as_array_mut().into_iter().flatten() {
            let Some(Value::Object(r)) = t.get_mut("rotation") else {
                continue;
            };
            if !r.contains_key("axis") {
                let achsen =
                    ["x", "y", "z"].map(|a| (a, r.shift_remove(a).map_or(0.0, |w| zahl(&w))));
                genau &= achsen.iter().filter(|(_, w)| *w != 0.0).count() < 2;
                let (achse, w) = achsen
                    .into_iter()
                    .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                    .unwrap_or(("y", 0.0));
                r.insert("axis".into(), json!(achse));
                r.insert("angle".into(), json!(w));
            }
            let w = r.get("angle").map_or(0.0, zahl);
            let mut neu = w.clamp(-45.0, 45.0);
            if nur_stufen {
                neu = (neu / 22.5).round() * 22.5;
            }
            if neu != w {
                genau &= (neu - w).abs() < 0.5;
                r.insert("angle".into(), json!(neu));
            }
        }
        if wert != d.wert {
            gerundet += usize::from(!genau);
            stand.json_setzen(pfad, wert, d.schon_kaputt);
        }
    }
    if gerundet > 0 {
        stand.hinweise.insert(format!(
            "{gerundet} Modelle benutzen freie Drehwinkel, die ältere Versionen nicht kennen. Die \
             Winkel sind auf den nächsten erlaubten Wert gerundet."
        ));
    }
}

/// Seit 26.1 darf eine Textur im Modell ein Objekt sein. Davor war sie immer Text.
fn texturen_als_text(stand: &mut Stand) {
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let Some(Value::Object(t)) = d.wert.get("textures") else {
            continue;
        };
        if !t.values().any(Value::is_object) {
            continue;
        }
        let mut wert = d.wert.clone();
        for w in wert["textures"]
            .as_object_mut()
            .into_iter()
            .flat_map(|t| t.values_mut())
        {
            if let Some(s) = w.get("sprite").cloned() {
                *w = s;
            }
        }
        stand.json_setzen(pfad, wert, d.schon_kaputt);
    }
}

pub fn anpassen(stand: &mut Stand, sprung: usize, vor: bool) {
    match (sprung, vor) {
        (0, true) => {
            haltung_vor(stand);
            bedingungen_ergaenzen(stand, 1, &["bow", "fishing_rod"]);
        }
        (0, false) => haltung_zurueck(stand),
        (11, false) => atlas_aufloesen(stand),
        (19, true) => gegenstaende_vor(stand),
        (19, false) => gegenstaende_zurueck(stand),
        (21, false) => winkel_zurueck(stand, true),
        (24, false) => winkel_zurueck(stand, false),
        (25, false) => texturen_als_text(stand),
        _ => {}
    }
}

// --- Texturatlanten ---

const ATLAS: &str = "assets/minecraft/atlases/blocks.json";

/// Vor 1.19.3 gab es keine Atlasdateien. Umbenannte Bilder bekommen ihren echten Namen zurück.
fn atlas_aufloesen(stand: &mut Stand) {
    let mut echt: BTreeMap<String, String> = BTreeMap::new();
    let mut ordner: Vec<(String, String)> = Vec::new();
    for (pfad, d) in stand.json_in(Ordner::Atlas) {
        stand.dateien.remove(&pfad);
        for q in d
            .wert
            .get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let text = |k: &str| {
                let t = q.get(k).and_then(Value::as_str)?;
                Some(t.strip_prefix("minecraft:").unwrap_or(t).to_string())
            };
            match text("type").as_deref() {
                Some("single") => {
                    if let (Some(r), Some(s)) = (text("resource"), text("sprite"))
                        && r != s
                    {
                        echt.insert(s, r);
                    }
                }
                Some("directory") => {
                    if let (Some(q), Some(v)) = (text("source"), text("prefix"))
                        && format!("{q}/") != v
                    {
                        ordner.push((v, format!("{q}/")));
                    }
                }
                _ => {}
            }
        }
    }
    if echt.is_empty() && ordner.is_empty() {
        return;
    }
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let mut wert = d.wert.clone();
        let anders = besuchen(&mut wert, Ordner::Modell, &mut |art, name| {
            if art != Art::Textur || stand.dateien.contains_key(&texturpfad(name)) {
                return None;
            }
            if let Some(r) = echt.get(name) {
                return Some(r.clone());
            }
            let (raum, kurz) = match name.split_once(':') {
                Some((r, n)) => (format!("{r}:"), n),
                None => (String::new(), name),
            };
            ordner.iter().find_map(|(v, q)| {
                let neu = format!("{raum}{q}{}", kurz.strip_prefix(v.as_str())?);
                stand.dateien.contains_key(&texturpfad(&neu)).then_some(neu)
            })
        });
        if anders {
            stand.json_setzen(pfad, wert, d.schon_kaputt);
        }
    }
}

/// Seit 1.19.3 lädt das Spiel nur Texturen, die in einem Atlas stehen. Seit 1.21.11 liegen Blöcke
/// und Gegenstände in getrennten Atlanten, und ein Modell darf nur einen davon benutzen.
pub fn atlas_ergaenzen(stand: &mut Stand) {
    if stand.stufe < 12 {
        return;
    }
    let getrennt = stand.stufe >= 25;
    let mut von_bloecken = BTreeSet::new();
    if getrennt {
        let mut offen: Vec<String> = Vec::new();
        for (_, d) in stand.json_in(Ordner::Zustand) {
            offen.extend(d.verweise.iter().map(|(_, n)| n.clone()));
        }
        while let Some(n) = offen.pop() {
            if let Some(d) = dok(&stand.dateien, &n)
                && von_bloecken.insert(n)
            {
                offen.extend(eltern(&d.wert).map(str::to_string));
            }
        }
    }
    let bereich = |n: &str| n.split_once(':').map_or(n, |(_, n)| n).to_string();
    let mut einzeln = BTreeSet::new();
    let mut kopien: BTreeMap<String, String> = BTreeMap::new();
    for (pfad, d) in stand.json_in(Ordner::Modell) {
        let eigene: Vec<&String> = d
            .verweise
            .iter()
            .filter(|(art, n)| *art == Art::Textur && stand.dateien.contains_key(&texturpfad(n)))
            .map(|(_, n)| n)
            .collect();
        let gemischt = getrennt
            && d.verweise
                .iter()
                .any(|(a, n)| *a == Art::Textur && bereich(n).starts_with("item/"))
            && d.verweise
                .iter()
                .any(|(a, n)| *a == Art::Textur && !bereich(n).starts_with("item/"));
        let block = name_aus(&pfad, "models", ".json").is_some_and(|n| von_bloecken.contains(&n));
        let mut hier = Vec::new();
        for n in eigene {
            let kurz = bereich(n);
            if kurz.starts_with("item/") {
                if gemischt {
                    let neu = n.replacen("item/", "block/item_", 1);
                    hier.push(n.clone());
                    kopien.insert(n.clone(), neu);
                } else if block {
                    einzeln.insert(n.clone());
                }
            } else if !kurz.starts_with("block/") {
                einzeln.insert(n.clone());
            }
        }
        if !hier.is_empty() {
            let mut wert = d.wert.clone();
            besuchen(&mut wert, Ordner::Modell, &mut |art, n| {
                (art == Art::Textur && hier.iter().any(|h| h == n)).then(|| kopien[n].clone())
            });
            stand.json_setzen(pfad, wert, d.schon_kaputt);
        }
    }
    for (von, nach) in kopien {
        for endung in ["", ".mcmeta"] {
            let quelle = format!("{}{endung}", texturpfad(&von));
            if let Some(i) = stand.dateien.get(&quelle).cloned() {
                let ziel = format!("{}{endung}", texturpfad(&nach));
                stand.spur.insert(ziel.clone(), Spur::Umbenannt);
                stand.dateien.insert(ziel, i);
            }
        }
    }
    let mut quellen = match stand.dateien.get(ATLAS) {
        Some(Inhalt::Json(d, _)) => d.wert["sources"].as_array().cloned().unwrap_or_default(),
        _ => Vec::new(),
    };
    let vorhanden = |q: &Value, k: &str| -> String {
        let t = q.get(k).and_then(Value::as_str).unwrap_or("");
        t.strip_prefix("minecraft:").unwrap_or(t).to_string()
    };
    let ordner: Vec<String> = quellen
        .iter()
        .filter(|q| vorhanden(q, "type") == "directory")
        .map(|q| vorhanden(q, "prefix"))
        .collect();
    let schon: BTreeSet<String> = quellen.iter().map(|q| vorhanden(q, "resource")).collect();
    let vorher = quellen.len();
    for n in einzeln {
        let gedeckt = ordner
            .iter()
            .any(|o| !o.is_empty() && bereich(&n).starts_with(o));
        if !gedeckt && !schon.contains(&n) {
            quellen.push(json!({ "type": "single", "resource": n }));
        }
    }
    if quellen.len() > vorher {
        stand.json_setzen(ATLAS.into(), json!({ "sources": quellen }), false);
    }
}

#[cfg(test)]
mod tests {
    use super::super::einlesen;
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    fn stand(stufe: usize, dateien: &[(&str, Value)]) -> Stand {
        let roh = dateien
            .iter()
            .map(|(p, w)| (p.to_string(), Rc::new(w.to_string().into_bytes())));
        Stand {
            dateien: einlesen(roh, stufe),
            ursprung: stufe,
            stufe,
            spur: HashMap::new(),
            luecken: HashMap::new(),
            weg: Vec::new(),
            weg_stufe: Vec::new(),
            vereinfacht: Default::default(),
            ersetzt: Default::default(),
            hinweise: BTreeSet::new(),
        }
    }

    fn wert(s: &Stand, pfad: &str) -> Value {
        match &s.dateien[pfad] {
            Inhalt::Json(d, _) => d.wert.clone(),
            _ => panic!(),
        }
    }

    #[test]
    fn haltungen_passen_zum_original_und_zurueck() {
        let (alt, neu) = DRITTE[0];
        let c = um(0, 90.0);
        let h = Haltung {
            dreh: als_neu(&mal(&c, &aus_alt(alt.dreh))),
            ort: mal_punkt(&c, alt.ort),
            gross: alt.gross,
        };
        assert!(h.fast(neu), "{h:?}");
        let h = haltung([12.0, 34.0, -56.0], [1.0, 2.0, 3.0], 0.7);
        for (hin, zurueck) in [
            (
                dritte_vor as fn(Haltung) -> Haltung,
                dritte_zurueck as fn(Haltung) -> Haltung,
            ),
            (erste_vor, erste_zurueck),
            (gui_vor, gui_zurueck),
        ] {
            assert!(zurueck(hin(h)).fast(h), "{:?}", zurueck(hin(h)));
        }
    }

    #[test]
    fn schwert_aus_1_8_bekommt_neues_elternmodell() {
        let p = "assets/minecraft/models/item/diamond_sword.json";
        let mut s = stand(
            0,
            &[(
                p,
                json!({
                    "parent": "builtin/generated",
                    "textures": { "layer0": "items/diamond_sword" },
                    "display": {
                        "thirdperson": DRITTE[1].0.json(),
                        "firstperson": ERSTE[0].0.json()
                    }
                }),
            )],
        );
        anpassen(&mut s, 0, true);
        let w = wert(&s, p);
        assert_eq!(w["parent"], "item/handheld");
        assert!(w.get("display").is_none());
        anpassen(&mut s, 0, false);
        let w = wert(&s, "assets/minecraft/models/item/handheld.json");
        assert_eq!(w["display"]["thirdperson"]["rotation"], json!([0, 90, -35]));
    }

    #[test]
    fn zusatzmodelle_ueberleben_hin_und_zurueck() {
        let p = "assets/minecraft/models/item/paper.json";
        let anfang = json!({
            "parent": "item/generated",
            "textures": { "layer0": "item/paper" },
            "overrides": [
                { "predicate": { "custom_model_data": 1.0 }, "model": "item/a" },
                { "predicate": { "custom_model_data": 2.0 }, "model": "eigen:item/b" }
            ]
        });
        let mut s = stand(19, &[(p, anfang.clone())]);
        anpassen(&mut s, 19, true);
        let g = wert(&s, "assets/minecraft/items/paper.json");
        assert_eq!(g["model"]["entries"][1]["model"]["model"], "eigen:item/b");
        assert_eq!(g["model"]["fallback"]["model"], "item/paper");
        anpassen(&mut s, 19, false);
        assert_eq!(wert(&s, p), anfang);
        assert!(!s.dateien.contains_key("assets/minecraft/items/paper.json"));
    }

    #[test]
    fn bogen_mit_eigenen_nummern_behaelt_das_spannen() {
        let fall = |n: f64, zug: f64, m: &str| {
            let mut p = json!({ "custom_model_data": n });
            if zug >= 0.0 {
                p["pulling"] = json!(1);
                p["pull"] = json!(zug);
            }
            json!({ "predicate": p, "model": m })
        };
        let mut s = stand(
            18,
            &[(
                "assets/minecraft/models/item/bow.json",
                json!({ "parent": "item/generated", "overrides": [
                    fall(7.0, -1.0, "item/drache"), fall(7.0, 0.65, "item/drache_1"),
                    fall(7.0, 0.9, "item/drache_2")
                ] }),
            )],
        );
        anpassen(&mut s, 19, true);
        let g = wert(&s, "assets/minecraft/items/bow.json");
        let m = &g["model"]["entries"][0]["model"];
        assert_eq!(m["property"], "use_duration");
        assert_eq!(m["entries"][0]["model"]["model"], "item/drache_2");
        assert_eq!(
            m["fallback"]["entries"][0]["model"]["model"],
            "item/drache_1"
        );
        assert_eq!(m["fallback"]["fallback"]["model"], "item/drache");
    }

    #[test]
    fn eigene_ordner_kommen_in_den_atlas() {
        let mut s = stand(
            12,
            &[
                (
                    "assets/minecraft/models/item/a.json",
                    json!({ "textures": { "layer0": "eigen/bild" } }),
                ),
                ("assets/minecraft/textures/eigen/bild.png", json!(0)),
            ],
        );
        atlas_ergaenzen(&mut s);
        assert_eq!(wert(&s, ATLAS)["sources"][0]["resource"], "eigen/bild");
    }

    #[test]
    fn freie_winkel_werden_gerundet() {
        let p = "assets/minecraft/models/block/a.json";
        let mut s = stand(
            25,
            &[(
                p,
                json!({ "elements": [{ "rotation": { "origin": [8, 8, 8], "x": 0, "y": 30, "z": 5 } }] }),
            )],
        );
        anpassen(&mut s, 24, false);
        anpassen(&mut s, 21, false);
        let r = &wert(&s, p)["elements"][0]["rotation"];
        assert_eq!(
            (r["axis"].as_str(), r["angle"].as_f64()),
            (Some("y"), Some(22.5))
        );
        assert_eq!(s.hinweise.len(), 1);
    }
}
