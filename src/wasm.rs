//! Schmale Brücke zum Browser, ohne Zusatzwerkzeuge.
//!
//! Ablauf: `pp_reservieren`, Daten hineinschreiben, `pp_pressen` aufrufen, dann
//! die Ergebnisse über `pp_zeiger` und `pp_laenge` abholen. Ergebnis 0 ist
//! immer der Bericht als JSON, danach folgen die fertigen ZIP-Dateien.

use crate::paket::{Optionen, ansehen, original_lesen, pressen};
use crate::umwandeln::Dateien;
use crate::versionen::{VERSIONEN, label};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static EINGABEN: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
    static ORIGINALE: RefCell<HashMap<usize, Dateien>> = RefCell::new(HashMap::new());
    static ERGEBNISSE: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

#[link(wasm_import_module = "seite")]
unsafe extern "C" {
    fn fortschritt(fertig: u32, gesamt: u32);
}

/// Legt einen Eingabepuffer an und liefert seine Adresse.
#[unsafe(no_mangle)]
pub extern "C" fn pp_reservieren(laenge: usize) -> *mut u8 {
    EINGABEN.with_borrow_mut(|e| {
        e.push(vec![0; laenge]);
        e.last_mut()
            .map_or(std::ptr::null_mut(), |p| p.as_mut_ptr())
    })
}

fn ablegen(ergebnisse: Vec<Vec<u8>>) -> u32 {
    let anzahl = ergebnisse.len() as u32;
    ERGEBNISSE.set(ergebnisse);
    anzahl
}

fn fehler(text: &str) -> u32 {
    ablegen(vec![json!({"fehler": text}).to_string().into_bytes()])
}

/// Erwartet eine Original-Spieldatei und merkt sich ihre Texturen für spätere Umwandlungen.
/// Ergebnis 0 nennt die Stufe oder einen Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn pp_original() -> u32 {
    let Some(jar) = EINGABEN.take().pop() else {
        return fehler("Es kamen keine Daten an.");
    };
    match original_lesen(&jar) {
        Ok((stufe, dateien)) => {
            ORIGINALE.with_borrow_mut(|o| o.insert(stufe, dateien));
            let antwort = json!({"stufe": stufe, "label": label(stufe)});
            ablegen(vec![antwort.to_string().into_bytes()])
        }
        Err(f) => fehler(&f),
    }
}

/// Erwartet ein Pack und nennt als Ergebnis 0 die erkannte Stufe. Danach folgen Bilder daraus.
#[unsafe(no_mangle)]
pub extern "C" fn pp_ansehen() -> u32 {
    let Some(zip) = EINGABEN.take().pop() else {
        return fehler("Es kamen keine Daten an.");
    };
    match ansehen(&zip) {
        Ok((stufe, bilder)) => {
            let antwort = json!({"stufe": stufe, "label": stufe.map(label)});
            let mut alle = vec![antwort.to_string().into_bytes()];
            alle.extend(bilder);
            ablegen(alle)
        }
        Err(f) => fehler(&f),
    }
}

/// Erwartet zwei Eingaben: die ZIP-Datei und die Einstellungen als JSON.
/// Liefert die Zahl der Ergebnisse.
#[unsafe(no_mangle)]
pub extern "C" fn pp_pressen() -> u32 {
    let mut eingaben = EINGABEN.take();
    let (Some(einstellungen), Some(zip)) = (eingaben.pop(), eingaben.pop()) else {
        return fehler("Es kamen keine Daten an.");
    };
    let e: Value = serde_json::from_slice(&einstellungen).unwrap_or_default();
    let opt = Optionen {
        ziele: e["ziele"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|z| z.as_u64()?.try_into().ok())
                    .collect()
            })
            .unwrap_or_default(),
        quelle: e["quelle"].as_u64().and_then(|q| q.try_into().ok()),
        gruendlich: e["gruendlich"].as_bool().unwrap_or(false),
        aufraeumen: e["aufraeumen"].as_bool().unwrap_or(true),
    };
    let ergebnis = ORIGINALE.with_borrow(|originale| {
        pressen(&zip, &opt, originale, |fertig, gesamt| {
            // SAFETY: Die Funktion stellt die Webseite bereit, sie bekommt nur Zahlen.
            unsafe { fortschritt(fertig as u32, gesamt as u32) }
        })
    });
    ablegen(match ergebnis {
        Ok(e) => {
            let mut alle = vec![e.als_json().to_string().into_bytes()];
            alle.extend(e.ausgaben.into_iter().map(|a| a.zip));
            alle
        }
        Err(f) => return fehler(&f),
    })
}

/// Legt die Liste der bekannten Spielversionen als Ergebnis 0 ab.
#[unsafe(no_mangle)]
pub extern "C" fn pp_versionen() -> u32 {
    let liste: Vec<Value> = VERSIONEN
        .iter()
        .enumerate()
        .map(|(stufe, v)| json!({"stufe": stufe, "label": v.label()}))
        .collect();
    ablegen(vec![Value::from(liste).to_string().into_bytes()])
}

#[unsafe(no_mangle)]
pub extern "C" fn pp_zeiger(nummer: usize) -> *const u8 {
    ERGEBNISSE.with_borrow(|e| e.get(nummer).map_or(std::ptr::null(), |p| p.as_ptr()))
}

#[unsafe(no_mangle)]
pub extern "C" fn pp_laenge(nummer: usize) -> usize {
    ERGEBNISSE.with_borrow(|e| e.get(nummer).map_or(0, Vec::len))
}
