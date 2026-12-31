//! Zerlegt Sammelbilder in Einzelbilder und setzt sie wieder zusammen.

use super::flaeche::Dreh;
use super::tabellen::{self, Art, Kasten, Sammelbild, Sorte, Teil, kennt};
use super::{Luecke, Spur, Wandel, texturpfad, zeichen};
use crate::bild::Bild;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Rechnet eine Länge der Tabelle in Bildpunkte um.
fn px(wert: u32, bild: u32, ganz: u32) -> u32 {
    (u64::from(wert) * u64::from(bild) / u64::from(ganz)) as u32
}

struct Lage {
    x: u32,
    y: u32,
    b: u32,
    h: u32,
}

/// Wo ein Kasten in einem Sammelbild dieser Größe liegt.
fn lage(k: &Kasten, breite: u32, hoehe: u32) -> Lage {
    let (x, y) = (px(k.x, breite, k.ganz.0), px(k.y, hoehe, k.ganz.1));
    Lage {
        x,
        y,
        b: (px(k.x + k.b, breite, k.ganz.0) - x).max(1),
        h: (px(k.y + k.h, hoehe, k.ganz.1) - y).max(1),
    }
}

fn ausschneiden(b: &Bild, teil: &Teil) -> Bild {
    let k = &teil.kaesten[0];
    let l = lage(k, b.breite, b.hoehe);
    match teil.art {
        Art::Freigestellt => {
            let mut neu = Bild::leer(b.breite, b.hoehe);
            neu.einsetzen(&b.ausschnitt(l.x, l.y, l.b, l.h), l.x, l.y);
            neu
        }
        Art::Quadrat => {
            let seite = l.b.max(l.h);
            let mut neu = Bild::leer(seite, seite);
            let stueck = b.ausschnitt(l.x, l.y, l.b, l.h);
            neu.einsetzen(&stueck, (seite - l.b) / 2, (seite - l.h) / 2);
            neu
        }
        Art::Streifen(n) => {
            let eins = l.b / n;
            let mut neu = Bild::leer(eins, l.h * n);
            for i in 0..n {
                let stueck = b.ausschnitt(l.x + i * eins, l.y, eins, l.h);
                neu.einsetzen(&stueck, 0, i * l.h);
            }
            neu
        }
        Art::Rand([vb, vh, x, y, nb, nh]) => {
            let mut neu = Bild::leer(px(nb, l.b, vb), px(nh, l.h, vh));
            let stueck = b.ausschnitt(l.x, l.y, l.b, l.h);
            neu.einsetzen(&stueck, px(x, l.b, vb), px(y, l.h, vh));
            neu
        }
        Art::Schlicht if teil.kaesten.len() == 1 && k.dreh.is_empty() && k.nach == (0, 0) => {
            b.ausschnitt(l.x, l.y, l.b, l.h)
        }
        Art::Schlicht => {
            let (gb, gh) = k.ganz;
            let mut neu = Bild::leer(
                px(teil.b, b.breite, gb).max(1),
                px(teil.h, b.hoehe, gh).max(1),
            );
            for k in &teil.kaesten {
                let l = lage(k, b.breite, b.hoehe);
                let mut stueck = b.ausschnitt(l.x, l.y, l.b, l.h);
                for d in &k.dreh {
                    stueck = stueck.gedreht(*d);
                }
                neu.einsetzen(
                    &stueck,
                    px(k.nach.0, b.breite, k.ganz.0),
                    px(k.nach.1, b.hoehe, k.ganz.1),
                );
            }
            neu
        }
    }
}

pub fn zerschneiden(w: &mut Wandel, sprung: usize) {
    // Einzelbilder, die sich mehrere Sammelbilder teilen, liefert das erste vorhandene.
    let mut quelle: HashMap<&str, &str> = HashMap::new();
    for s in tabellen::zuschnitt(sprung) {
        if !w.hat(s.name) {
            continue;
        }
        if s.nur_verschoben() {
            for t in &s.teile {
                if t.name != s.name {
                    w.umziehen(s.name, t.name, true);
                }
                if let Some(m) = t.meta {
                    w.meta_schreiben(t.name, m, false);
                }
            }
        } else {
            let Some(b) = w.bild(s.name) else {
                continue;
            };
            let eigene = w.meta(s.name).map(|m| m.to_string());
            let luecke = w.luecke(s.name);
            for t in &s.teile {
                // Teile, die jünger sind als das Pack, gibt es nur, wenn sie nachgezeichnet sind.
                let juenger = t.ab > w.stand.ursprung;
                if juenger && (sprung != 14 || !ausschneiden(&b, t).sichtbar()) {
                    continue;
                }
                if t.name == s.name && t.kaesten[0].ganz == (1, 1) {
                    continue;
                }
                if t.name != s.name && w.hat(t.name) {
                    continue;
                }
                if quelle.get(t.name).is_some_and(|q| *q != s.name) {
                    continue;
                }
                // Was schon im Sammelbild fehlte, darf nicht als leeres Einzelbild auftauchen.
                let mut offen = None;
                if let Some(l) = &luecke {
                    let maske = ausschneiden(&l.maske, t);
                    let fehlt = maske
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|p| p[3] > 0)
                        .count();
                    if fehlt * 4 == maske.rgba.len() {
                        continue;
                    }
                    if fehlt > 0 {
                        offen = Some(Luecke {
                            maske: Rc::new(maske),
                            ..l.clone()
                        });
                    }
                }
                quelle.insert(t.name, s.name);
                w.zeichnen_mit_luecke(t.name, ausschneiden(&b, t), Spur::Geschnitten, offen);
                if let Some(m) = eigene.as_deref().or(t.meta) {
                    w.meta_schreiben(t.name, m, false);
                }
            }
        }
        let bleibt = s.teile.iter().any(|t| t.name == s.name);
        if !bleibt && !kennt(Sorte::Textur, s.name, w.nach) {
            w.entfernen(s.name);
        }
    }
}

/// Zeichnet ein Bild, das im Spiel aus neun Feldern gestreckt wird, in voller Größe.
pub fn neunteilig(b: &Bild, meta: &Value, breite: u32, hoehe: u32) -> Option<Bild> {
    let s = meta.get("gui")?.get("scaling")?;
    let art = s.get("type")?.as_str()?.trim_start_matches("minecraft:");
    let zahl = |w: &Value, k: &str| w.get(k).and_then(Value::as_u64).map(|z| z as u32);
    let (qb, qh) = (zahl(s, "width")?, zahl(s, "height")?);
    if art == "stretch" || (qb, qh) == (breite, hoehe) || qb == 0 || qh == 0 {
        return None;
    }
    let (fb, fh) = ((b.breite / qb).max(1), (b.hoehe / qh).max(1));
    let rand = |k: &str| match s.get("border") {
        _ if art == "tile" => 0,
        Some(Value::Object(o)) => o.get(k).and_then(Value::as_u64).unwrap_or(0) as u32,
        Some(w) => w.as_u64().unwrap_or(0) as u32,
        None => 0,
    };
    let (l, r) = (rand("left").min(breite / 2), rand("right").min(breite / 2));
    let (o, u) = (rand("top").min(hoehe / 2), rand("bottom").min(hoehe / 2));
    // Ordnet einen Punkt der großen Fläche dem Vorlagenbild zu, die Mitte wiederholt sich.
    let woher = |p: u32, ganz: u32, vorlage: u32, a: u32, e: u32, f: u32| {
        let (p, rest) = (p / f, p % f);
        let q = if p < a {
            p
        } else if p >= ganz - e {
            vorlage - (ganz - p).min(vorlage)
        } else {
            a + (p - a) % vorlage.saturating_sub(a + e).max(1)
        };
        q.min(vorlage - 1) * f + rest
    };
    let mut neu = Bild::leer(breite * fb, hoehe * fh);
    for y in 0..neu.hoehe {
        for x in 0..neu.breite {
            let a = woher(x, breite, qb, l, r, fb);
            let c = woher(y, hoehe, qh, o, u, fh);
            if a < b.breite && c < b.hoehe {
                neu.setze_punkt(x, y, b.punkt(a, c));
            }
        }
    }
    Some(neu)
}

/// Holt ein Einzelbild und bringt es auf das Seitenverhältnis, das im Sammelbild vorgesehen ist.
fn einzelbild(w: &mut Wandel, t: &Teil) -> Option<(Rc<Bild>, Option<Luecke>)> {
    let b = w.bild(t.name)?;
    let luecke = w.luecke(t.name);
    let Some(meta) = w.meta(t.name) else {
        return Some((b, luecke));
    };
    if t.kaesten.len() == 1 && t.art == Art::Schlicht && t.kaesten[0].ganz != (1, 1) {
        if let Some(neu) = neunteilig(&b, &meta, t.b, t.h) {
            return Some((Rc::new(neu), None));
        }
        let hoehe = b.breite * t.h / t.b.max(1);
        if meta.get("animation").is_some() && hoehe > 0 && b.hoehe > hoehe {
            return Some((Rc::new(b.ausschnitt(0, 0, b.breite, hoehe)), None));
        }
    }
    Some((b, luecke))
}

/// Wie breit das Sammelbild sein müsste, damit dieses Teil seine Auflösung behält.
fn wunschbreite(b: &Bild, t: &Teil) -> u32 {
    let k = &t.kaesten[0];
    let (oben, unten) = match t.art {
        Art::Freigestellt => (1, 1),
        Art::Quadrat => (k.ganz.0, t.b.max(t.h)),
        Art::Streifen(n) => (k.ganz.0 * n, t.b),
        Art::Rand([vb, _, _, _, nb, _]) => (k.ganz.0 * vb, t.b * nb),
        Art::Schlicht => (k.ganz.0, t.b),
    };
    px(b.breite, oben, unten.max(1))
}

/// Das Gegenstück zu `ausschneiden`: die Stücke mit ihrer Lage im Sammelbild.
fn stuecke(b: &Bild, t: &Teil, breite: u32, hoehe: u32) -> Vec<(Bild, u32, u32)> {
    let k = &t.kaesten[0];
    let l = lage(k, breite, hoehe);
    let stueck = match t.art {
        Art::Freigestellt => {
            let q = lage(k, b.breite, b.hoehe);
            b.ausschnitt(q.x, q.y, q.b, q.h)
        }
        Art::Quadrat => {
            let seite = t.b.max(t.h);
            let (qb, qh) = (px(t.b, b.breite, seite), px(t.h, b.hoehe, seite));
            b.ausschnitt((b.breite - qb) / 2, (b.hoehe - qh) / 2, qb, qh)
        }
        Art::Streifen(n) => {
            let eins = b.hoehe / n;
            let mut neu = Bild::leer(b.breite * n, eins);
            for i in 0..n {
                neu.einsetzen(&b.ausschnitt(0, i * eins, b.breite, eins), i * b.breite, 0);
            }
            neu
        }
        Art::Rand([vb, vh, x, y, nb, nh]) => b.ausschnitt(
            px(x, b.breite, nb),
            px(y, b.hoehe, nh),
            px(vb, b.breite, nb),
            px(vh, b.hoehe, nh),
        ),
        Art::Schlicht if t.kaesten.len() == 1 && k.dreh.is_empty() => {
            return vec![(b.skaliert(l.b, l.h), l.x, l.y)];
        }
        Art::Schlicht => {
            let mut aus = Vec::new();
            for k in &t.kaesten {
                let quer = k
                    .dreh
                    .iter()
                    .filter(|d| matches!(d, Dreh::Viertel(1 | 3)))
                    .count()
                    % 2
                    == 1;
                let (kb, kh) = if quer { (k.h, k.b) } else { (k.b, k.h) };
                let mut stueck = b.ausschnitt(
                    px(k.nach.0, b.breite, t.b),
                    px(k.nach.1, b.hoehe, t.h),
                    px(kb, b.breite, t.b).max(1),
                    px(kh, b.hoehe, t.h).max(1),
                );
                for d in k.dreh.iter().rev() {
                    stueck = stueck.gedreht(d.zurueck());
                }
                let l = lage(k, breite, hoehe);
                aus.push((stueck.skaliert(l.b, l.h), l.x, l.y));
            }
            return aus;
        }
    };
    vec![(stueck.skaliert(l.b, l.h), l.x, l.y)]
}

fn kgv(a: u32, b: u32) -> u32 {
    let (mut x, mut y) = (a, b);
    while y > 0 {
        (x, y) = (y, x % y);
    }
    (u64::from(a) / u64::from(x.max(1)) * u64::from(b)).min(u64::from(u32::MAX)) as u32
}

/// `geteilt` nennt Einzelbilder, die in mehreren Sammelbildern stecken.
fn sammelbild_bauen(w: &mut Wandel, s: &Sammelbild, geteilt: &HashSet<&str>) {
    let mut teile: Vec<&Teil> = s.teile.iter().collect();
    // Große Flächen zuerst, damit Einzelteile darauf zu liegen kommen.
    let flaeche = |t: &Teil| {
        let k = &t.kaesten[0];
        if k.ganz == (1, 1) {
            u64::MAX
        } else {
            t.kaesten.iter().map(|k| u64::from(k.b * k.h)).sum::<u64>()
        }
    };
    teile.sort_by_key(|t| std::cmp::Reverse(flaeche(t)));
    // Manche Bilder behalten ihren Namen und geben nur einzelne Stellen ab, etwa das Inventar
    // die Effektsymbole. Dann ist das heutige Bild die Unterlage.
    let mut grund = None;
    if !teile.iter().any(|t| t.name == s.name) {
        grund = w.bild(s.name);
    }
    // Ein geteiltes Bild allein ist kein Grund, alle Sammelbilder anzufangen.
    let eigenes = |t: &&Teil| w.hat(t.name) && !geteilt.contains(t.name);
    if grund.is_none() && !teile.iter().any(eigenes) {
        return;
    }
    let bilder: Vec<_> = teile.iter().map(|t| einzelbild(w, t)).collect();
    let vorhanden = |n: usize| bilder[n].as_ref().map(|(b, _)| b);
    let erster = (0..teile.len()).find(|&n| bilder[n].is_some());
    // Seitenverhältnis: aus der Tabelle, sonst aus dem Bild, das unverändert übernommen wird.
    let mass = teile
        .iter()
        .map(|t| t.kaesten[0].ganz)
        .find(|g| *g != (1, 1));
    let (gb, gh) = match (mass, erster.and_then(vorhanden).or(grund.as_ref())) {
        (Some(m), _) => m,
        (None, Some(b)) => (b.breite, b.hoehe),
        _ => return,
    };
    let (mut gemeinsam, mut groesste) = (gb, gb);
    if let Some(g) = &grund {
        gemeinsam = kgv(gemeinsam, g.breite);
        groesste = groesste.max(g.breite);
    }
    for (n, t) in teile.iter().enumerate() {
        if let Some(b) = vorhanden(n) {
            let breite = if t.kaesten[0].ganz == (1, 1) {
                b.breite
            } else {
                wunschbreite(b, t)
            };
            if breite > 0 {
                gemeinsam = kgv(gemeinsam, breite);
                groesste = groesste.max(breite);
            }
        }
    }
    let breite = if gemeinsam <= 4096.max(groesste) {
        gemeinsam
    } else {
        groesste.next_multiple_of(gb)
    };
    let hoehe = (u64::from(breite) * u64::from(gh) / u64::from(gb)) as u32;
    let mut blatt = Bild::leer(breite, hoehe);
    let mut maske = Bild::leer(breite, hoehe);
    if let Some(g) = &grund {
        blatt = g.skaliert(breite, hoehe);
        if let Some(l) = w.luecke(s.name) {
            maske = l.maske.skaliert(breite, hoehe);
        }
    }
    let (mut fehlend, mut alle) = (Vec::new(), 0);
    let mut ersetzt = false;
    if grund.is_some()
        && let Some(l) = w.luecke(s.name)
    {
        (fehlend, alle) = (l.fehlend, l.alle);
    }
    for (n, t) in teile.iter().enumerate() {
        let noetig = t.ab <= w.nach;
        alle += usize::from(noetig);
        match &bilder[n] {
            Some((b, luecke)) => {
                for (stueck, x, y) in stuecke(b, t, breite, hoehe) {
                    maske.einsetzen(&Bild::leer(stueck.breite, stueck.hoehe), x, y);
                    blatt.einsetzen(&stueck, x, y);
                }
                if let Some(l) = luecke {
                    if noetig {
                        fehlend.push(t.name);
                    }
                    for (stueck, x, y) in stuecke(&l.maske, t, breite, hoehe) {
                        maske.einsetzen(&stueck, x, y);
                    }
                }
            }
            None => {
                let ersatz = zeichen::nebenteil(t.name);
                let mut gezaehlt = false;
                for k in &t.kaesten {
                    let l = lage(k, breite, hoehe);
                    // Steht dort im Grundbild schon etwas, gilt das Teil als vorhanden.
                    let schon_da = blatt
                        .ausschnitt(l.x, l.y, l.b, l.h)
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[3] > 0);
                    if schon_da {
                        continue;
                    }
                    gezaehlt = true;
                    let mut fleck = Bild::leer(l.b, l.h);
                    let farbe = [t.ab as u8, u8::from(ersatz.is_some()), 0, 255];
                    for p in fleck.rgba.as_chunks_mut::<4>().0.iter_mut() {
                        p.copy_from_slice(&farbe);
                    }
                    maske.einsetzen(&fleck, l.x, l.y);
                }
                match ersatz {
                    Some(b) if gezaehlt => {
                        for (stueck, x, y) in stuecke(&b, t, breite, hoehe) {
                            blatt.einsetzen(&stueck, x, y);
                        }
                        ersetzt = true;
                    }
                    None if gezaehlt && noetig => fehlend.push(t.name),
                    _ => {}
                }
            }
        }
    }
    let luecke = maske
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[3] > 0)
        .then(|| Luecke {
            maske: Rc::new(maske),
            fehlend,
            alle,
        });
    if ersetzt {
        w.stand.ersetzt.insert(texturpfad(s.name));
    }
    w.zeichnen_mit_luecke(s.name, blatt, Spur::Geschnitten, luecke);
    let traeger = erster.map_or(s.name, |n| teile[n].name);
    let spielt = w
        .meta(traeger)
        .is_some_and(|m| m.get("animation").is_some());
    if !spielt {
        w.weg.insert(format!("{}.mcmeta", texturpfad(s.name)));
    }
}

pub fn zusammensetzen(w: &mut Wandel, sprung: usize) {
    let (mut gesehen, mut geteilt) = (HashMap::new(), HashSet::new());
    for s in tabellen::zuschnitt(sprung) {
        for t in &s.teile {
            if *gesehen.entry(t.name).or_insert(s.name) != s.name {
                geteilt.insert(t.name);
            }
        }
    }
    for s in tabellen::zuschnitt(sprung) {
        if s.nur_verschoben() {
            if let Some(t) = s.teile.iter().find(|t| w.hat(t.name))
                && t.name != s.name
            {
                w.umziehen(t.name, s.name, true);
            }
        } else {
            sammelbild_bauen(w, s, &geteilt);
        }
    }
    for s in tabellen::zuschnitt(sprung) {
        for t in &s.teile {
            if !kennt(Sorte::Textur, t.name, w.nach) && w.hat(t.name) {
                w.entfernen(t.name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn neunteilige_flaeche_behaelt_ihre_ecken() {
        let mut b = Bild::leer(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                b.setze_punkt(x, y, [x as u8, y as u8, 0, 255]);
            }
        }
        let meta = json!({"gui": {"scaling": {"type": "nine_slice", "width": 4, "height": 4, "border": 1}}});
        let g = neunteilig(&b, &meta, 7, 5).unwrap();
        assert_eq!((g.breite, g.hoehe), (7, 5));
        let x: Vec<u8> = (0..7).map(|x| g.punkt(x, 0)[0]).collect();
        assert_eq!(x, [0, 1, 2, 1, 2, 1, 3]);
        assert_eq!(g.punkt(6, 4)[..2], [3, 3]);
        assert!(neunteilig(&b, &meta, 4, 4).is_none());
    }

    #[test]
    fn schneiden_und_zusammensetzen_heben_sich_auf() {
        let mut geprueft = 0;
        for sprung in 0..29 {
            for s in tabellen::zuschnitt(sprung) {
                for t in s.teile.iter().filter(|t| t.kaesten[0].ganz != (1, 1)) {
                    let g = t.kaesten[0].ganz;
                    let mut b = Bild::leer(g.0, g.1);
                    for (n, p) in b.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        p.copy_from_slice(&[n as u8, (n >> 8) as u8, 7, 255]);
                    }
                    let teil = ausschneiden(&b, t);
                    assert_eq!(wunschbreite(&teil, t), g.0, "{sprung} {}", t.name);
                    // Am Bett zeigen mehrere Flächen dieselbe Stelle, dort gilt nur der Rückweg.
                    let mehrfach = sprung == 2 || t.name == "block/bed_down";
                    let mut wieder = b.clone();
                    for (stueck, x, y) in stuecke(&teil, t, g.0, g.1) {
                        let soll = b.ausschnitt(x, y, stueck.breite, stueck.hoehe);
                        let gleich = mehrfach || stueck.rgba == soll.rgba;
                        assert!(gleich, "{sprung} {} {}", s.name, t.name);
                        wieder.einsetzen(&stueck, x, y);
                    }
                    let gleich = ausschneiden(&wieder, t).rgba == teil.rgba;
                    assert!(gleich, "{sprung} {} {}", s.name, t.name);
                    geprueft += 1;
                }
            }
        }
        assert_eq!(geprueft, 821);
    }
}
