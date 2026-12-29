//! Schmale Brücke zum Browser, ohne Zusatzwerkzeuge.
//!
//! Ablauf: `pp_reservieren`, Daten hineinschreiben, `pp_pressen` aufrufen, dann
//! die Ergebnisse über `pp_zeiger` und `pp_laenge` abholen. Ergebnis 0 ist
//! immer der Bericht als JSON, danach folgen die fertigen ZIP-Dateien.

use crate::paket::{Optionen, pressen};
use crate::versionen::VERSIONEN;
use serde_json::{Value, json};
use std::cell::RefCell;

thread_local! {
    static EINGABEN: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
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

/// Erwartet zwei Eingaben: die ZIP-Datei und die Einstellungen als JSON.
/// Liefert die Zahl der Ergebnisse.
#[unsafe(no_mangle)]
pub extern "C" fn pp_pressen() -> u32 {
    let mut eingaben = EINGABEN.take();
    let (Some(einstellungen), Some(zip)) = (eingaben.pop(), eingaben.pop()) else {
        return ablegen(vec![
            json!({"fehler": "Es kamen keine Daten an."})
                .to_string()
                .into_bytes(),
        ]);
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
        gruendlich: e["gruendlich"].as_bool().unwrap_or(false),
        aufraeumen: e["aufraeumen"].as_bool().unwrap_or(true),
    };
    let ergebnis = pressen(&zip, &opt, |fertig, gesamt| {
        // SAFETY: Die Funktion stellt die Webseite bereit, sie bekommt nur Zahlen.
        unsafe { fortschritt(fertig as u32, gesamt as u32) }
    });
    ablegen(match ergebnis {
        Ok(e) => {
            let mut alle = vec![e.als_json().to_string().into_bytes()];
            alle.extend(e.ausgaben.into_iter().map(|a| a.zip));
            alle
        }
        Err(f) => vec![json!({"fehler": f}).to_string().into_bytes()],
    })
}

/// Legt die Liste der bekannten Spielversionen als Ergebnis 0 ab.
#[unsafe(no_mangle)]
pub extern "C" fn pp_versionen() -> u32 {
    let liste: Vec<Value> = VERSIONEN
        .iter()
        .map(|v| json!({"format": v.format, "label": v.label()}))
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
