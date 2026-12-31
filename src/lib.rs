//! Texturepack Transformer: bringt Minecraft-Resource-Packs in andere Spielversionen, macht sie kleiner
//! und findet Fehler darin. Läuft als Programm und im Browser.

pub mod bild;
pub mod paket;
pub mod pruefung;
pub mod umwandeln;
pub mod versionen;
#[cfg(target_arch = "wasm32")]
mod wasm;
