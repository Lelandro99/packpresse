//! Welche Spielversion welches Packformat erwartet.
//!
//! Die Zahlen ab 1.14 stammen aus der `version.json` der offiziellen Spieldateien,
//! die älteren aus der Dokumentation des Formats.

use serde_json::{Map, Value, json};

/// Ab diesem Format steht statt `pack_format` ein Bereich aus `min_format` und `max_format`.
pub const BEREICH_AB: u32 = 65;

pub struct Version {
    pub format: u32,
    pub von: &'static str,
    pub bis: &'static str,
}

impl Version {
    pub fn label(&self) -> String {
        if self.von == self.bis {
            self.von.to_string()
        } else {
            format!("{} – {}", self.von, self.bis)
        }
    }
}

const fn v(format: u32, von: &'static str, bis: &'static str) -> Version {
    Version { format, von, bis }
}

/// Der Platz in dieser Liste heißt im ganzen Programm „Stufe“.
/// Manche Formatzahl gilt für mehrere Stufen, obwohl sich Dateinamen geändert haben.
pub const VERSIONEN: &[Version] = &[
    v(1, "1.6.1", "1.8.9"),
    v(2, "1.9", "1.10.2"),
    v(3, "1.11", "1.11.2"),
    v(3, "1.12", "1.12.2"),
    v(4, "1.13", "1.13.2"),
    v(4, "1.14", "1.14.4"),
    v(5, "1.15", "1.15.2"),
    v(5, "1.16", "1.16.1"),
    v(6, "1.16.2", "1.16.5"),
    v(7, "1.17", "1.17.1"),
    v(8, "1.18", "1.18.2"),
    v(9, "1.19", "1.19.2"),
    v(12, "1.19.3", "1.19.3"),
    v(13, "1.19.4", "1.19.4"),
    v(15, "1.20", "1.20.1"),
    v(18, "1.20.2", "1.20.2"),
    v(22, "1.20.3", "1.20.4"),
    v(32, "1.20.5", "1.20.6"),
    v(34, "1.21", "1.21.1"),
    v(42, "1.21.2", "1.21.3"),
    v(46, "1.21.4", "1.21.4"),
    v(55, "1.21.5", "1.21.5"),
    v(63, "1.21.6", "1.21.6"),
    v(64, "1.21.7", "1.21.8"),
    v(69, "1.21.9", "1.21.10"),
    v(75, "1.21.11", "1.21.11"),
    v(84, "26.1", "26.1.2"),
    v(88, "26.2", "26.2"),
    v(97, "26.3", "26.3"),
    v(104, "26.4", "26.4.1"),
];

pub fn label(stufe: usize) -> String {
    VERSIONEN[stufe].label()
}

/// Sucht die Stufe zu einer Spielversion wie `1.8.9` oder `26.4`.
pub fn stufe_zu(name: &str) -> Option<usize> {
    let teile = |s: &str| -> Option<Vec<u32>> { s.split('.').map(|t| t.parse().ok()).collect() };
    let gesucht = teile(name)?;
    for (stufe, v) in VERSIONEN.iter().enumerate() {
        if gesucht >= teile(v.von)? && gesucht <= teile(v.bis)? {
            return Some(stufe);
        }
    }
    None
}

/// Alle Stufen, die zu diesen Formatzahlen passen. Liegt keine darin, zählt die nächstältere.
pub fn stufen_zu(von: u32, bis: u32) -> Vec<usize> {
    let treffer: Vec<usize> = (0..VERSIONEN.len())
        .filter(|&s| (von..=bis).contains(&VERSIONEN[s].format))
        .collect();
    if !treffer.is_empty() {
        return treffer;
    }
    let davor = VERSIONEN.iter().rposition(|v| v.format <= bis).unwrap_or(0);
    vec![davor]
}

fn formatzahl(w: &Value) -> Option<u32> {
    let w = match w {
        Value::Array(a) => a.first()?,
        w => w,
    };
    w.as_u64().and_then(|z| u32::try_from(z).ok())
}

/// Liest einen Formatbereich in allen Schreibweisen, die es je gab.
pub fn bereich(w: &Value) -> Option<(u32, u32)> {
    let von = w.get("min_format").and_then(formatzahl);
    let bis = w.get("max_format").and_then(formatzahl);
    if let (Some(von), Some(bis)) = (von, bis) {
        return Some((von, bis));
    }
    let f = w.get("supported_formats").or_else(|| w.get("formats"))?;
    match f {
        Value::Array(a) => Some((formatzahl(a.first()?)?, formatzahl(a.get(1)?)?)),
        Value::Object(o) => Some((
            formatzahl(o.get("min_inclusive")?)?,
            formatzahl(o.get("max_inclusive")?)?,
        )),
        w => formatzahl(w).map(|z| (z, z)),
    }
}

/// Liest aus der pack.mcmeta, für welche Formate das Pack gebaut ist.
pub fn quellformat(mcmeta: &Value) -> Option<(u32, u32)> {
    let pack = mcmeta.get("pack")?;
    let einzeln = pack.get("pack_format").and_then(formatzahl);
    match (bereich(pack), einzeln) {
        (Some((von, bis)), Some(z)) => Some((von.min(z), bis.max(z))),
        (Some(b), None) => Some(b),
        (None, Some(z)) => Some((z, z)),
        (None, None) => None,
    }
}

/// Setzt die pack.mcmeta auf genau ein Zielformat. Alles andere bleibt stehen.
pub fn auf_format(mcmeta: &Value, format: u32) -> Value {
    let mut neu = mcmeta.as_object().cloned().unwrap_or_default();
    let alt = match neu.get("pack") {
        Some(Value::Object(p)) => p.clone(),
        _ => Map::new(),
    };
    let mut pack = Map::new();
    if format >= BEREICH_AB {
        pack.insert("min_format".into(), json!(format));
        pack.insert("max_format".into(), json!(format));
    } else {
        pack.insert("pack_format".into(), json!(format));
    }
    for (k, w) in alt {
        if ![
            "pack_format",
            "supported_formats",
            "min_format",
            "max_format",
        ]
        .contains(&k.as_str())
        {
            pack.insert(k, w);
        }
    }
    if !pack.contains_key("description") {
        pack.insert("description".into(), json!(""));
    }
    neu.shift_remove("overlays");
    neu.insert("pack".into(), Value::Object(pack));
    Value::Object(neu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versionen_sind_aufsteigend_und_lueckenlos_auffindbar() {
        for w in VERSIONEN.windows(2) {
            assert!(w[0].format <= w[1].format);
        }
        assert_eq!(stufe_zu("1.8.9"), Some(0));
        assert_eq!(stufe_zu("1.21.10"), Some(24));
        assert_eq!(stufe_zu("26.3"), Some(28));
        assert_eq!(stufe_zu("26.4.1"), Some(29));
        assert_eq!(stufe_zu("1.5"), None);
        assert_eq!(stufe_zu("unsinn"), None);
        assert_eq!(stufen_zu(4, 4), [4, 5]);
        assert_eq!(stufen_zu(16, 17), [14]);
        assert_eq!(stufen_zu(900, 900), [29]);
    }

    #[test]
    fn mcmeta_wechselt_zwischen_zahl_und_bereich() {
        let alt = json!({"pack": {"pack_format": 1, "description": "Hallo"}, "language": {"x": 1}});
        let neu = auf_format(&alt, 104);
        assert_eq!(neu["pack"]["min_format"], 104);
        assert_eq!(neu["pack"]["max_format"], 104);
        assert!(neu["pack"].get("pack_format").is_none());
        assert_eq!(neu["pack"]["description"], "Hallo");
        assert_eq!(neu["language"]["x"], 1);
        let zurueck = auf_format(&neu, 46);
        assert_eq!(zurueck["pack"]["pack_format"], 46);
        assert!(zurueck["pack"].get("min_format").is_none());
    }

    #[test]
    fn quellformat_versteht_alle_schreibweisen() {
        assert_eq!(
            quellformat(&json!({"pack": {"pack_format": 9}})),
            Some((9, 9))
        );
        assert_eq!(
            quellformat(
                &json!({"pack": {"pack_format": 34, "supported_formats": {"min_inclusive": 15, "max_inclusive": 46}}})
            ),
            Some((15, 46))
        );
        assert_eq!(
            quellformat(&json!({"pack": {"min_format": 69, "max_format": [97, 1]}})),
            Some((69, 97))
        );
        assert_eq!(quellformat(&json!({"pack": {}})), None);
        assert_eq!(quellformat(&json!([])), None);
    }
}
