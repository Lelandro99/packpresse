# Packpresse

Macht Minecraft-Resource-Packs kleiner, ohne einen Bildpunkt zu ändern, und findet Fehler darin.

**[Im Browser öffnen](https://lelandro99.github.io/packpresse/)** – keine Installation, das Pack bleibt auf deinem Gerät.

![Die Packpresse nach einem Durchlauf](bilder/packpresse.png)

*English: Packpresse losslessly shrinks Minecraft Java resource packs, checks them for common mistakes and writes versions for several game releases. It runs entirely in your browser; nothing is uploaded. The interface is German.*

## Was es macht

- **Bilder verkleinern:** Jede PNG-Datei wird neu gepackt, danach wieder ausgepackt und Punkt für Punkt mit dem Original verglichen. Ist etwas anders oder nicht kleiner, bleibt das Original drin.
- **Fehler finden:** beschädigte Bilder, JPEG-Dateien mit der Endung `.png`, fehlende Texturen und Modelle, kaputtes JSON, falsche Animationen, unerlaubte Dateinamen.
- **Unterordner reparieren:** Liegt die `pack.mcmeta` nicht ganz oben im ZIP, erkennt Minecraft das Pack nicht. Die Presse rückt sie an die richtige Stelle.
- **Mehrere Versionen auf einmal:** Für jede gewählte Spielversion von 1.6.1 bis 26.4.1 entsteht eine eigene ZIP-Datei mit dem passenden Packformat.
- **Aufräumen:** `Thumbs.db`, `.DS_Store`, `__MACOSX` und Arbeitsdateien von Malprogrammen fallen weg.

## Was es nicht macht

- Es benennt keine Texturen um. Hat Mojang zwischen zwei Versionen Ordner oder Dateinamen geändert, steht das als Warnung im Bericht.
- Es verändert keine Bilder. Wer noch kleinere Packs will, muss die Auflösung selbst senken.

## Gemessen

Zwei eigene 32x-Packs, die vorher schon mit höchster Stufe gepackt waren:

| Pack | Bilder | Vorher | Schnell | Gründlich |
|---|---:|---:|---:|---:|
| Minecraft 1.8.9 | 535 | 1741 KB | 1569 KB (−9,9 %) | 1524 KB (−12,5 %) |
| Minecraft 26.4 | 2372 | 4125 KB | 3731 KB (−9,6 %) | nicht gemessen |

Schnell dauerte dabei 5 und 9 Sekunden, Gründlich beim kleineren Pack 64 Sekunden. Alle 2907 Bilder wurden zusätzlich mit einem zweiten, unabhängigen Programm (Pillow) verglichen, ohne Abweichung.

## Auf der Kommandozeile

```
cargo install --git https://github.com/Lelandro99/packpresse
packpresse MeinPack.zip --ziel 1.8.9,1.21.4,26.4
```

`packpresse --hilfe` zeigt alle Optionen. Das Original wird nie überschrieben.

## Wie es gebaut ist

Der Kern ist in Rust geschrieben und läuft als WebAssembly in einem Hintergrund-Thread des Browsers. Die Seite kommt ohne Framework und ohne fremde Dienste aus. Eine Content Security Policy verbietet dem Browser jede Verbindung zu anderen Servern.

| Datei | Aufgabe |
|---|---|
| `src/bild.rs` | PNG verlustfrei neu packen: beste Farbdarstellung und besten Filter suchen, Ergebnis vergleichen |
| `src/pruefung.rs` | Verweise, Animationen und Dateinamen prüfen |
| `src/versionen.rs` | Packformate aller Spielversionen und die Umbrüche dazwischen |
| `src/paket.rs` | ZIP lesen, alles zusammenführen, ZIP schreiben |
| `src/wasm.rs` | Brücke zum Browser |
| `web/` | die Webseite |

Selbst bauen:

```
cargo test
rustup target add wasm32-unknown-unknown
cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/packpresse.wasm web/
python -m http.server --directory web
```

Kein offizielles Minecraft-Produkt, nicht von Mojang oder Microsoft. Lizenz: [MIT](LICENSE).
