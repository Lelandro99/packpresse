//! Packpresse: macht Minecraft-Resource-Packs kleiner, ohne sie zu verändern,
//! und findet Fehler darin. Läuft als Programm und im Browser.

pub mod bild;
pub mod paket;
pub mod pruefung;
pub mod versionen;
#[cfg(target_arch = "wasm32")]
mod wasm;
