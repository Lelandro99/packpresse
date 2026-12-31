//! Verkleinert PNG-Bilder, ohne einen einzigen Bildpunkt zu ändern.
//!
//! Auch die Farbe unsichtbarer Bildpunkte bleibt erhalten, weil Minecraft und
//! manche Shader sie auswerten. Jedes Ergebnis wird zur Kontrolle wieder
//! eingelesen und mit dem Original verglichen.

use flate2::{Compression, Crc, write::ZlibEncoder};
use std::collections::HashMap;
use std::io::{Cursor, Write};

/// Mehr Speicher darf ein einzelnes Bild beim Einlesen nicht belegen.
const GRENZE: usize = 256 * 1024 * 1024;
/// Bis zu dieser Rohgröße lohnt sich die langsame, gründliche Kompression.
const GRUENDLICH_BIS: usize = 300 * 1024;
/// Darüber werden nur noch wenige Filter ausprobiert.
const WENIGE_FILTER_AB: usize = 4 * 1024 * 1024;

const SIGNATUR: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Clone)]
pub struct Bild {
    pub breite: u32,
    pub hoehe: u32,
    pub rgba: Vec<u8>,
    pub graustufen: bool,
}

pub enum Gelesen {
    Bild(Bild),
    /// Gültig, wird aber nicht angefasst (Breite, Höhe, Grund).
    Belassen(u32, u32, &'static str),
}

pub struct Ergebnis {
    pub breite: u32,
    pub hoehe: u32,
    /// `None`, wenn das Original schon am kleinsten ist oder nicht angefasst wird.
    pub neu: Option<Vec<u8>>,
    pub belassen: Option<&'static str>,
}

/// Erkennt am Anfang der Datei, was wirklich drinsteckt.
pub fn fremdes_format(daten: &[u8]) -> Option<&'static str> {
    if daten.starts_with(&SIGNATUR) {
        None
    } else if daten.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("JPEG")
    } else if daten.starts_with(b"GIF8") {
        Some("GIF")
    } else if daten.starts_with(b"BM") {
        Some("BMP")
    } else if daten.len() > 12 && &daten[..4] == b"RIFF" && &daten[8..12] == b"WEBP" {
        Some("WebP")
    } else {
        Some("unbekannt")
    }
}

pub fn lesen(daten: &[u8]) -> Result<Gelesen, String> {
    let grenzen = png::Limits { bytes: GRENZE };
    let mut dec = png::Decoder::new_with_limits(Cursor::new(daten), grenzen);
    dec.set_transformations(png::Transformations::EXPAND);
    let mut leser = dec.read_info().map_err(|e| e.to_string())?;
    let (breite, hoehe, tiefe, farbe, bewegt) = {
        let i = leser.info();
        (
            i.width,
            i.height,
            i.bit_depth,
            i.color_type,
            i.animation_control.is_some(),
        )
    };
    if bewegt {
        return Ok(Gelesen::Belassen(breite, hoehe, "bewegtes PNG"));
    }
    let groesse = leser.output_buffer_size().ok_or("Bild ist zu groß")?;
    if groesse > GRENZE {
        return Err("Bild ist zu groß".into());
    }
    let mut puffer = vec![0u8; groesse];
    let bild = leser.next_frame(&mut puffer).map_err(|e| e.to_string())?;
    leser.finish().map_err(|e| e.to_string())?;
    if tiefe == png::BitDepth::Sixteen {
        return Ok(Gelesen::Belassen(breite, hoehe, "16 Bit je Farbkanal"));
    }
    puffer.truncate(bild.buffer_size());
    let punkte = breite as usize * hoehe as usize;
    let mut rgba = Vec::with_capacity(punkte * 4);
    match bild.color_type {
        png::ColorType::Rgba => rgba = puffer,
        png::ColorType::Rgb => {
            for p in puffer.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in &puffer {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for p in puffer.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]);
            }
        }
        png::ColorType::Indexed => return Err("Farbpalette nicht lesbar".into()),
    }
    if rgba.len() != punkte * 4 {
        return Err("Bilddaten sind unvollständig".into());
    }
    let graustufen = matches!(
        farbe,
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha
    );
    Ok(Gelesen::Bild(Bild {
        breite,
        hoehe,
        rgba,
        graustufen,
    }))
}

/// Eine Art, dasselbe Bild zu speichern.
struct Kandidat {
    farbtyp: u8,
    tiefe: u8,
    palette: Vec<[u8; 4]>,
    zeile: usize,
    schritt: usize,
    roh: Vec<u8>,
}

fn mit_palette(b: &Bild, sortiert: bool) -> Option<Kandidat> {
    let mut nummer: HashMap<[u8; 4], usize> = HashMap::new();
    let mut palette: Vec<[u8; 4]> = Vec::new();
    for p in b.rgba.as_chunks::<4>().0 {
        let f = [p[0], p[1], p[2], p[3]];
        if let std::collections::hash_map::Entry::Vacant(e) = nummer.entry(f) {
            if palette.len() == 256 {
                return None;
            }
            e.insert(palette.len());
            palette.push(f);
        }
    }
    let hell = |f: &[u8; 4]| 299 * f[0] as u32 + 587 * f[1] as u32 + 114 * f[2] as u32;
    if sortiert {
        palette.sort_by_key(|f| (f[3] == 255, hell(f), *f));
    } else {
        // Durchsichtige Farben nach vorn, damit die Liste der Deckkraft kurz bleibt.
        palette.sort_by_key(|f| f[3] == 255);
    }
    for (i, f) in palette.iter().enumerate() {
        nummer.insert(*f, i);
    }
    let tiefe: u8 = match palette.len() {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    };
    let breite = b.breite as usize;
    let zeile = (breite * tiefe as usize).div_ceil(8);
    let mut roh = vec![0u8; zeile * b.hoehe as usize];
    for (i, p) in b.rgba.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % breite, i / breite);
        let n = nummer[&[p[0], p[1], p[2], p[3]]] as u8;
        let bit = x * tiefe as usize;
        roh[y * zeile + bit / 8] |= n << (8 - tiefe as usize - bit % 8);
    }
    Some(Kandidat {
        farbtyp: 3,
        tiefe,
        palette,
        zeile,
        schritt: 1,
        roh,
    })
}

fn mit_vollfarbe(b: &Bild) -> Kandidat {
    let deckend = b.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let schritt = if deckend { 3 } else { 4 };
    let mut roh = Vec::with_capacity(b.rgba.len() / 4 * schritt);
    for p in b.rgba.as_chunks::<4>().0 {
        roh.extend_from_slice(&p[..schritt]);
    }
    Kandidat {
        farbtyp: if deckend { 2 } else { 6 },
        tiefe: 8,
        palette: Vec::new(),
        zeile: b.breite as usize * schritt,
        schritt,
        roh,
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (a as i32, b as i32, c as i32);
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn zeile_filtern(art: u8, jetzt: &[u8], davor: &[u8], schritt: usize, ziel: &mut Vec<u8>) {
    ziel.clear();
    for (i, &x) in jetzt.iter().enumerate() {
        let a = if i >= schritt { jetzt[i - schritt] } else { 0 };
        let b = davor[i];
        let c = if i >= schritt { davor[i - schritt] } else { 0 };
        let abzug = match art {
            0 => 0,
            1 => a,
            2 => b,
            3 => ((a as u16 + b as u16) / 2) as u8,
            _ => paeth(a, b, c),
        };
        ziel.push(x.wrapping_sub(abzug));
    }
}

/// `art` 0 bis 4 nimmt für jede Zeile denselben Filter, 5 sucht je Zeile den besten.
fn filtern(k: &Kandidat, art: u8) -> Vec<u8> {
    let leer = vec![0u8; k.zeile];
    let mut aus = Vec::with_capacity(k.roh.len() + k.roh.len() / k.zeile + 1);
    let mut davor: &[u8] = &leer;
    let (mut probe, mut beste) = (Vec::with_capacity(k.zeile), Vec::with_capacity(k.zeile));
    for jetzt in k.roh.chunks_exact(k.zeile) {
        if art < 5 {
            zeile_filtern(art, jetzt, davor, k.schritt, &mut probe);
            aus.push(art);
            aus.extend_from_slice(&probe);
        } else {
            let (mut wahl, mut wert) = (0u8, u64::MAX);
            for f in 0..5 {
                zeile_filtern(f, jetzt, davor, k.schritt, &mut probe);
                let summe: u64 = probe.iter().map(|&v| (v as i8).unsigned_abs() as u64).sum();
                if summe < wert {
                    (wahl, wert) = (f, summe);
                    std::mem::swap(&mut probe, &mut beste);
                }
            }
            aus.push(wahl);
            aus.extend_from_slice(&beste);
        }
        davor = jetzt;
    }
    aus
}

fn zlib(daten: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::best());
    e.write_all(daten).expect("Schreiben in den Speicher");
    e.finish().expect("Schreiben in den Speicher")
}

fn zlib_gruendlich(daten: &[u8]) -> Option<Vec<u8>> {
    let mut aus = Vec::new();
    zopfli::compress(
        zopfli::Options::default(),
        zopfli::Format::Zlib,
        daten,
        &mut aus,
    )
    .ok()?;
    Some(aus)
}

fn abschnitt(aus: &mut Vec<u8>, art: &[u8; 4], daten: &[u8]) {
    aus.extend_from_slice(&(daten.len() as u32).to_be_bytes());
    aus.extend_from_slice(art);
    aus.extend_from_slice(daten);
    let mut crc = Crc::new();
    crc.update(art);
    crc.update(daten);
    aus.extend_from_slice(&crc.sum().to_be_bytes());
}

fn schreiben(b: &Bild, k: &Kandidat, idat: &[u8]) -> Vec<u8> {
    let mut aus = SIGNATUR.to_vec();
    let mut kopf = Vec::with_capacity(13);
    kopf.extend_from_slice(&b.breite.to_be_bytes());
    kopf.extend_from_slice(&b.hoehe.to_be_bytes());
    kopf.extend_from_slice(&[k.tiefe, k.farbtyp, 0, 0, 0]);
    abschnitt(&mut aus, b"IHDR", &kopf);
    if k.farbtyp == 3 {
        let farben: Vec<u8> = k.palette.iter().flat_map(|f| [f[0], f[1], f[2]]).collect();
        abschnitt(&mut aus, b"PLTE", &farben);
        let deckkraft: Vec<u8> = k
            .palette
            .iter()
            .map(|f| f[3])
            .take_while(|&a| a != 255)
            .collect();
        if !deckkraft.is_empty() {
            abschnitt(&mut aus, b"tRNS", &deckkraft);
        }
    }
    abschnitt(&mut aus, b"IDAT", idat);
    abschnitt(&mut aus, b"IEND", &[]);
    aus
}

/// Zusatzbytes außerhalb der Bilddaten, damit der Vergleich fair ist.
fn nebenkosten(k: &Kandidat) -> usize {
    if k.farbtyp != 3 {
        return 0;
    }
    let durchsichtig = k.palette.iter().take_while(|f| f[3] != 255).count();
    12 + 3 * k.palette.len()
        + if durchsichtig > 0 {
            12 + durchsichtig
        } else {
            0
        }
}

/// Schreibt ein Bild in der kleinsten gefundenen Form.
pub fn packen(b: &Bild, gruendlich: bool) -> Result<Vec<u8>, String> {
    let mut kandidaten = vec![mit_vollfarbe(b)];
    kandidaten.extend(mit_palette(b, false));
    kandidaten.extend(mit_palette(b, true));

    let mut bestes: Option<(usize, usize, Vec<u8>, Vec<u8>)> = None;
    for (n, k) in kandidaten.iter().enumerate() {
        let arten: &[u8] = match (k.roh.len() > WENIGE_FILTER_AB, k.farbtyp) {
            (true, 3) => &[0],
            (true, _) => &[4, 5],
            _ => &[0, 1, 2, 3, 4, 5],
        };
        for &art in arten {
            let gefiltert = filtern(k, art);
            let gepackt = zlib(&gefiltert);
            let groesse = gepackt.len() + nebenkosten(k);
            if bestes.as_ref().is_none_or(|(g, ..)| groesse < *g) {
                bestes = Some((groesse, n, gefiltert, gepackt));
            }
        }
    }
    let (_, n, gefiltert, mut gepackt) = bestes.ok_or("leeres Bild")?;
    if gruendlich
        && gefiltert.len() <= GRUENDLICH_BIS
        && let Some(z) = zlib_gruendlich(&gefiltert)
        && z.len() < gepackt.len()
    {
        gepackt = z;
    }
    Ok(schreiben(b, &kandidaten[n], &gepackt))
}

/// `graustufen_ok`: Alte Spielversionen stellen Graustufenbilder heller dar.
/// Damit sich dort nichts verändert, bleiben sie bei `false` unberührt.
pub fn verkleinern(
    daten: &[u8],
    gruendlich: bool,
    graustufen_ok: bool,
) -> Result<Ergebnis, String> {
    let b = match lesen(daten)? {
        Gelesen::Bild(b) => b,
        Gelesen::Belassen(breite, hoehe, grund) => {
            return Ok(Ergebnis {
                breite,
                hoehe,
                neu: None,
                belassen: Some(grund),
            });
        }
    };
    let (breite, hoehe) = (b.breite, b.hoehe);
    if b.graustufen && !graustufen_ok {
        return Ok(Ergebnis {
            breite,
            hoehe,
            neu: None,
            belassen: Some("Graustufen"),
        });
    }
    let neu = packen(&b, gruendlich)?;
    if neu.len() >= daten.len() {
        return Ok(Ergebnis {
            breite,
            hoehe,
            neu: None,
            belassen: None,
        });
    }
    let gleich = matches!(lesen(&neu), Ok(Gelesen::Bild(p))
        if p.breite == breite && p.hoehe == hoehe && p.rgba == b.rgba);
    if !gleich {
        return Ok(Ergebnis {
            breite,
            hoehe,
            neu: None,
            belassen: Some("Kontrolle nicht bestanden"),
        });
    }
    Ok(Ergebnis {
        breite,
        hoehe,
        neu: Some(neu),
        belassen: None,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Schlichtes PNG mit voller Farbe, wie es viele Malprogramme speichern.
    pub fn png_aus(breite: u32, hoehe: u32, farbe: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut rgba = Vec::new();
        for y in 0..hoehe {
            for x in 0..breite {
                rgba.extend_from_slice(&farbe(x, y));
            }
        }
        let mut aus = Vec::new();
        let mut e = png::Encoder::new(&mut aus, breite, hoehe);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Fast);
        e.write_header().unwrap().write_image_data(&rgba).unwrap();
        aus
    }

    fn rgba(daten: &[u8]) -> Vec<u8> {
        match lesen(daten).unwrap() {
            Gelesen::Bild(b) => b.rgba,
            Gelesen::Belassen(..) => panic!("sollte lesbar sein"),
        }
    }

    fn zufall(n: u32) -> u32 {
        let mut x = n.wrapping_mul(2_654_435_761) ^ 0x9E37_79B9;
        x ^= x >> 15;
        x = x.wrapping_mul(0x85EB_CA6B);
        x ^ (x >> 13)
    }

    #[test]
    fn alle_farbzahlen_bleiben_bildgleich() {
        for (breite, hoehe) in [(1, 1), (3, 5), (16, 16), (17, 33), (32, 64)] {
            for farben in [1u32, 2, 3, 4, 5, 16, 17, 200, 256, 257, 5000] {
                for alpha in [false, true] {
                    let alt = png_aus(breite, hoehe, |x, y| {
                        let f = zufall(zufall(x + y * breite) % farben);
                        [
                            f as u8,
                            (f >> 8) as u8,
                            (f >> 16) as u8,
                            if alpha { (f >> 24) as u8 } else { 255 },
                        ]
                    });
                    let e = verkleinern(&alt, false, true).unwrap();
                    assert_eq!((e.breite, e.hoehe), (breite, hoehe));
                    assert_ne!(
                        e.belassen,
                        Some("Kontrolle nicht bestanden"),
                        "{breite}x{hoehe} {farben}"
                    );
                    if let Some(neu) = e.neu {
                        assert!(neu.len() < alt.len());
                        assert_eq!(rgba(&alt), rgba(&neu), "{breite}x{hoehe} {farben} {alpha}");
                    }
                }
            }
        }
    }

    #[test]
    fn unsichtbare_farben_bleiben_erhalten() {
        let alt = png_aus(32, 32, |x, _| {
            if x < 16 {
                [200, 10, 30, 0]
            } else {
                [0, 0, 0, 0]
            }
        });
        let neu = verkleinern(&alt, true, true)
            .unwrap()
            .neu
            .expect("wird kleiner");
        assert_eq!(&rgba(&neu)[..4], &[200, 10, 30, 0]);
        assert_eq!(rgba(&alt), rgba(&neu));
    }

    #[test]
    fn schreibt_nie_graustufen() {
        let alt = png_aus(32, 32, |x, y| {
            [
                (x * 8) as u8,
                (x * 8) as u8,
                (x * 8) as u8,
                255 - (y % 2) as u8,
            ]
        });
        let neu = verkleinern(&alt, true, true)
            .unwrap()
            .neu
            .expect("wird kleiner");
        assert!([2, 3, 6].contains(&neu[25]));
    }

    #[test]
    fn graustufen_bleiben_auf_wunsch_unberuehrt() {
        let mut alt = Vec::new();
        let mut e = png::Encoder::new(&mut alt, 16, 16);
        e.set_color(png::ColorType::Grayscale);
        e.write_header()
            .unwrap()
            .write_image_data(&[90; 256])
            .unwrap();
        let e = verkleinern(&alt, false, false).unwrap();
        assert_eq!(e.belassen, Some("Graustufen"));
        assert!(e.neu.is_none());
    }

    #[test]
    fn kaputte_bilder_werden_gemeldet() {
        let ganz = png_aus(32, 32, |x, y| {
            [zufall(x * 99 + y) as u8, x as u8, y as u8, 255]
        });
        assert!(verkleinern(&ganz[..ganz.len() / 2], false, true).is_err());
        assert!(verkleinern(b"kein Bild", false, true).is_err());
        assert_eq!(fremdes_format(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("JPEG"));
        assert_eq!(fremdes_format(&ganz), None);
    }

    #[test]
    fn paeth_wie_in_der_norm() {
        assert_eq!(paeth(10, 20, 10), 20);
        assert_eq!(paeth(10, 20, 20), 10);
        assert_eq!(paeth(5, 5, 5), 5);
    }
}
