use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use texturepack_transformer::paket::{Optionen, original_lesen, pressen};
use texturepack_transformer::umwandeln::{Umbau, kurzliste};
use texturepack_transformer::versionen;

const HILFE: &str = "\
Texturepack Transformer bringt Minecraft-Resource-Packs in andere Spielversionen, macht sie kleiner
und prüft sie.

Aufruf:
  texturepack-transformer <pack.zip> [Optionen]

Optionen:
  --ziel <Versionen>   Umwandeln für diese Spielversionen, z. B. 1.8.9,1.21.4,26.4 oder alle
  --quelle <Version>   Für welche Version das Pack gebaut ist (sonst selbst erkannt)
  --original <Jar>     Spieldatei einer Zielversion. Aus ihr kommen Teile, die dem Pack fehlen.
                       Mehrfach möglich, liegt unter .minecraft/versions/<Version>/<Version>.jar
  --ordner <Pfad>      Wohin die neuen Dateien kommen (sonst neben das Original)
  --gruendlich         Langsamer, dafür noch etwas kleiner
  --alles-behalten     Auch Systemdateien und Arbeitsdateien im Pack lassen
  --nur-pruefen        Nur den Bericht zeigen, nichts schreiben
  --hilfe              Diese Hilfe

Das Original wird nie überschrieben.";

struct Aufruf {
    pack: PathBuf,
    ordner: Option<PathBuf>,
    nur_pruefen: bool,
    originale: Vec<PathBuf>,
    optionen: Optionen,
}

fn einlesen(mut teile: impl Iterator<Item = String>) -> Result<Option<Aufruf>, String> {
    let (mut pack, mut ordner, mut nur_pruefen) = (None, None, false);
    let (mut originale, mut optionen) = (Vec::new(), Optionen::default());
    let stufe = |name: &str| {
        versionen::stufe_zu(name.trim()).ok_or(format!("Die Version „{name}“ kenne ich nicht."))
    };
    while let Some(t) = teile.next() {
        match t.as_str() {
            "--hilfe" | "--help" | "-h" => return Ok(None),
            "--gruendlich" => optionen.gruendlich = true,
            "--alles-behalten" => optionen.aufraeumen = false,
            "--nur-pruefen" => nur_pruefen = true,
            "--ordner" => {
                ordner = Some(PathBuf::from(
                    teile.next().ok_or("Nach --ordner fehlt der Pfad.")?,
                ))
            }
            "--ziel" => {
                let namen = teile.next().ok_or("Nach --ziel fehlen die Versionen.")?;
                if namen == "alle" {
                    optionen.ziele = (0..versionen::VERSIONEN.len()).collect();
                    continue;
                }
                for name in namen.split(',') {
                    optionen.ziele.push(stufe(name)?);
                }
            }
            "--quelle" => {
                let name = teile.next().ok_or("Nach --quelle fehlt die Version.")?;
                optionen.quelle = Some(stufe(&name)?);
            }
            "--original" => originale.push(PathBuf::from(
                teile.next().ok_or("Nach --original fehlt der Pfad.")?,
            )),
            t if t.starts_with("--") => return Err(format!("Unbekannte Option: {t}")),
            _ if pack.is_none() => pack = Some(PathBuf::from(t)),
            _ => return Err("Bitte nur ein Pack auf einmal angeben.".into()),
        }
    }
    Ok(pack.map(|pack| Aufruf {
        pack,
        ordner,
        nur_pruefen,
        originale,
        optionen,
    }))
}

fn kb(bytes: usize) -> String {
    format!("{} KB", bytes.div_ceil(1024))
}

fn umbau_zeigen(u: &Umbau) {
    println!(
        "         {} umbenannt, {} angepasst, {} geteilt oder zusammengesetzt, {} neu gezeichnet",
        u.umbenannt, u.angepasst, u.geschnitten, u.gezeichnet
    );
    if u.ergaenzt > 0 {
        println!("         {} Bilder aus der Spieldatei ergänzt", u.ergaenzt);
    }
    if u.ohne_gegenstueck > 0 {
        println!(
            "         {} Dateien weggelassen, weil es sie in dieser Version nicht gibt",
            u.ohne_gegenstueck
        );
    }
    for text in u.luecken_text() {
        println!("         weggelassen: {text}. Mit --original geht es");
    }
    let mut gruende: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (datei, grund) in &u.weg {
        gruende.entry(grund).or_default().push(datei);
    }
    for (grund, dateien) in gruende {
        println!("         Weggelassen, {grund}: {}", kurzliste(&dateien));
    }
    for h in &u.hinweise {
        println!("         {h}");
    }
}

fn arbeiten(a: &Aufruf) -> Result<(), String> {
    let zip = std::fs::read(&a.pack).map_err(|f| format!("{}: {f}", a.pack.display()))?;
    let mut originale = HashMap::new();
    for p in &a.originale {
        let jar = std::fs::read(p).map_err(|f| format!("{}: {f}", p.display()))?;
        let (stufe, bilder) = original_lesen(&jar)?;
        originale.insert(stufe, bilder);
    }
    let mut zuletzt = usize::MAX;
    let e = pressen(&zip, &a.optionen, &originale, |fertig, gesamt| {
        let prozent = (fertig * 100).checked_div(gesamt).unwrap_or(100);
        if prozent != zuletzt {
            zuletzt = prozent;
            eprint!("\r{prozent:3} %");
            let _ = std::io::stderr().flush();
        }
    })?;
    eprintln!();
    let b = &e.bericht;
    println!(
        "Pack:    {} Dateien, {}, gebaut für {}",
        b.dateien,
        kb(b.eingabe),
        b.quelle.map_or("unbekannt".into(), versionen::label)
    );
    println!(
        "Bilder:  {} von {} verkleinert, {} → {}",
        b.bilder_kleiner,
        b.bilder,
        kb(b.bilder_vorher),
        kb(b.bilder_nachher)
    );
    for (grund, anzahl) in &b.belassen {
        println!("         {anzahl} unverändert gelassen ({grund})");
    }
    if !b.entfernt.is_empty() {
        println!("Entfernt: {} überflüssige Dateien", b.entfernt.len());
    }
    for f in &b.befunde {
        let datei = if f.datei.is_empty() {
            String::new()
        } else {
            format!("{}: ", f.datei)
        };
        println!("[{}] {datei}{}", f.schwere.name(), f.text);
    }
    if a.nur_pruefen {
        return Ok(());
    }
    let ordner = a
        .ordner
        .clone()
        .unwrap_or_else(|| a.pack.parent().map(PathBuf::from).unwrap_or_default());
    let stamm = a
        .pack
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pack".into());
    for aus in &e.ausgaben {
        let zusatz = match (a.optionen.ziele.is_empty(), aus.stufe) {
            (false, Some(f)) => format!("_{}", versionen::label(f).replace(" – ", "-")),
            _ => "_gepresst".into(),
        };
        let ziel = ordner.join(format!("{stamm}{zusatz}.zip"));
        std::fs::write(&ziel, &aus.zip).map_err(|f| format!("{}: {f}", ziel.display()))?;
        println!("Fertig:  {} ({})", ziel.display(), kb(aus.zip.len()));
        if let Some(u) = &aus.umbau {
            umbau_zeigen(u);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let ergebnis = match einlesen(std::env::args().skip(1)) {
        Ok(Some(a)) => arbeiten(&a),
        Ok(None) => {
            println!("{HILFE}");
            Ok(())
        }
        Err(f) => Err(f),
    };
    match ergebnis {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => {
            eprintln!("Fehler: {f}");
            ExitCode::FAILURE
        }
    }
}
