//! Schlichte, selbst gezeichnete Symbole für Nebensachen, die in einem Pack fehlen.
//!
//! Alte Versionen legen viele Symbole in ein gemeinsames Bild. Fehlt dem Pack auch nur eines
//! davon, wäre dort im Spiel ein Loch. Für Kleinigkeiten wie die Verbindungsanzeige lohnt es
//! nicht, deshalb das ganze Bild samt Herzen und Schnellleiste wegzulassen.

use crate::bild::Bild;

const ROT: [u8; 4] = [214, 44, 44, 255];

fn farbe(z: u8) -> [u8; 4] {
    match z {
        b'#' => [24, 34, 66, 255],
        b'b' => [72, 128, 222, 255],
        b'g' => [92, 176, 84, 255],
        b'k' => [0, 0, 0, 255],
        b'r' => ROT,
        b'w' => [236, 236, 236, 255],
        b's' => [168, 168, 176, 255],
        _ => [0; 4],
    }
}

fn aus_muster(muster: &[&str]) -> Bild {
    let breite = muster.first().map_or(0, |z| z.len());
    let mut b = Bild::leer(breite as u32, muster.len() as u32);
    for (y, zeile) in (0..).zip(muster) {
        for (x, z) in (0..).zip(zeile.bytes()) {
            b.setze_punkt(x, y, farbe(z));
        }
    }
    b
}

/// Das Zeichen auf dem Sprachknopf, 15×15.
pub fn weltkugel() -> Bild {
    aus_muster(&[
        ".....#####.....",
        "...##bbggb##...",
        "..#bbbgggggb#..",
        ".#bbggggggbbb#.",
        ".#bbgggggbbbg#.",
        "#bbbbgggbbbggg#",
        "#bbbbbgbbbgggg#",
        "#gbbbbggbbbggg#",
        "#ggbbbbgggbbgb#",
        "#gggbbbgggbbbb#",
        ".#ggbbbgggbbb#.",
        ".#gbbbbbggbbb#.",
        "..#bbbbbgbbb#..",
        "...##bbbbb##...",
        ".....#####.....",
    ])
}

/// Fünf ansteigende Balken, 10×8. `an` sagt je Balken, ob er leuchtet.
fn balken(an: impl Fn(u32) -> Option<[u8; 3]>, kreuz: bool) -> Bild {
    let mut b = Bild::leer(10, 8);
    for n in 0..5 {
        let ton = an(n).unwrap_or([96, 96, 96]);
        let dunkel = ton.map(|v| v / 2);
        for y in 6 - n..8 {
            for (x, t) in [(2 * n, ton), (2 * n + 1, dunkel)] {
                b.setze_punkt(x, y, [t[0], t[1], t[2], 255]);
            }
        }
    }
    if kreuz {
        for i in 0..5 {
            b.setze_punkt(i, i + 3, ROT);
            b.setze_punkt(4 - i, i + 3, ROT);
        }
    }
    b
}

/// Ersatz für ein fehlendes Nebensymbol. Für alles, was ein Pack prägt, gibt es keinen.
pub fn nebenteil(name: &str) -> Option<Bild> {
    let (_, kurz) = name.rsplit_once('/')?;
    if name == "entity/fishing_hook" {
        return Some(aus_muster(&[
            "...k....", "..krk...", ".krrrk..", ".krrrk..", ".kwwwk..", "..kwk...", "...s.s..",
            "....s...",
        ]));
    }
    if name == "block/bed_down" {
        return Some(bretter());
    }
    if kurz == "draft_report" {
        return Some(aus_muster(&[
            "...............",
            ".....kkkkk.....",
            ".....krrrk.....",
            ".....krrrk.....",
            ".....krrrk.....",
            ".....krrrk.....",
            ".....krrrk.....",
            "......krk......",
            "......krk......",
            "......kkk......",
            ".....kkkkk.....",
            ".....krrrk.....",
            ".....krrrk.....",
            ".....kkkkk.....",
            "...............",
        ]));
    }
    if !name.starts_with("gui/sprites/icon/") && !name.starts_with("gui/sprites/server_list/") {
        return None;
    }
    match kurz {
        "ping_unknown" | "unreachable" | "incompatible" => Some(balken(|_| None, true)),
        _ => {
            let (art, zahl) = kurz.split_once('_')?;
            let zahl: u32 = zahl.parse().ok().filter(|n| (1..=5).contains(n))?;
            match art {
                "ping" => Some(balken(|n| (n < zahl).then_some([84, 220, 84]), false)),
                "pinging" => Some(balken(|n| (n + 1 == zahl).then_some([84, 132, 236]), false)),
                _ => None,
            }
        }
    }
}

/// Vier schlichte Bretter mit versetzten Stößen.
fn bretter() -> Bild {
    let mut b = Bild::leer(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            let reihe = y / 4;
            let fuge = y % 4 == 3 || x == [5, 13, 2, 10][reihe as usize];
            let maser = (x * 5 + reihe * 7) % 11 < 4 && y % 4 == 1;
            let ton = match (fuge, maser) {
                (true, _) => [104, 80, 46, 255],
                (_, true) => [150, 119, 72, 255],
                _ => [166, 134, 82, 255],
            };
            b.setze_punkt(x, y, ton);
        }
    }
    b
}

/// Ein schlichter rosa Bossbalken: oben der leere, darunter der volle.
pub fn bossbalken() -> Bild {
    let mut b = Bild::leer(182, 10);
    for y in 0..10 {
        for x in 0..182 {
            let rand = [0, 4].contains(&(y % 5));
            if rand && (x == 0 || x == 181) {
                continue;
            }
            let ton = match (y < 5, rand || x == 0 || x == 181) {
                (true, true) => [32, 6, 26, 255],
                (true, false) => [62, 12, 50, 255],
                (false, true) => [92, 14, 74, 255],
                (false, false) => [206, 40, 164, 255],
            };
            b.setze_punkt(x, y, ton);
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nebenteile_haben_die_masse_des_spiels() {
        let mut gefunden = 0;
        for s in (0..29).flat_map(super::super::tabellen::zuschnitt) {
            for t in &s.teile {
                if let Some(b) = nebenteil(t.name) {
                    assert_eq!((b.breite, b.hoehe), (t.b, t.h), "{}", t.name);
                    assert!(b.sichtbar());
                    gefunden += 1;
                }
            }
        }
        assert_eq!(gefunden, 36);
        assert!(nebenteil("gui/sprites/hud/hotbar").is_none());
        assert!(nebenteil("gui/sprites/server_list/join").is_none());
        assert_eq!((weltkugel().breite, weltkugel().hoehe), (15, 15));
    }
}
