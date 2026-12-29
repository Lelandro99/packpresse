use packpresse::paket::{Optionen, pressen};
use packpresse::versionen;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

const HILFE: &str = "\
Packpresse macht Minecraft-Resource-Packs kleiner und prüft sie.

Aufruf:
  packpresse <pack.zip> [Optionen]

Optionen:
  --ziel <Versionen>   Fassungen für diese Spielversionen, z. B. 1.8.9,1.21.4,26.4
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
    optionen: Optionen,
}

fn einlesen(mut teile: impl Iterator<Item = String>) -> Result<Option<Aufruf>, String> {
    let (mut pack, mut ordner, mut nur_pruefen, mut optionen) =
        (None, None, false, Optionen::default());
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
                for name in teile
                    .next()
                    .ok_or("Nach --ziel fehlen die Versionen.")?
                    .split(',')
                {
                    let f = versionen::format_zu(name.trim())
                        .ok_or(format!("Die Version „{name}“ kenne ich nicht."))?;
                    optionen.ziele.push(f);
                }
            }
            t if t.starts_with("--") => return Err(format!("Unbekannte Option: {t}")),
            _ if pack.is_none() => pack = Some(PathBuf::from(t)),
            _ => return Err("Bitte nur ein Pack auf einmal angeben.".into()),
        }
    }
    Ok(pack.map(|pack| Aufruf {
        pack,
        ordner,
        nur_pruefen,
        optionen,
    }))
}

fn kb(bytes: usize) -> String {
    format!("{} KB", bytes.div_ceil(1024))
}

fn arbeiten(a: &Aufruf) -> Result<(), String> {
    let zip = std::fs::read(&a.pack).map_err(|f| format!("{}: {f}", a.pack.display()))?;
    let mut zuletzt = usize::MAX;
    let e = pressen(&zip, &a.optionen, |fertig, gesamt| {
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
        let zusatz = match (a.optionen.ziele.is_empty(), aus.format) {
            (false, Some(f)) => format!("_{}", versionen::label(f).replace(" – ", "-")),
            _ => String::new(),
        };
        let ziel = ordner.join(format!("{stamm}_gepresst{zusatz}.zip"));
        std::fs::write(&ziel, &aus.zip).map_err(|f| format!("{}: {f}", ziel.display()))?;
        println!("Fertig:  {} ({})", ziel.display(), kb(aus.zip.len()));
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
