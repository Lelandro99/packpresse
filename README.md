# Texturepack Transformer

Bringt Minecraft-Texture-Packs in jede andere Spielversion, von 1.6.1 bis 26.4.1 und auch zurück. Nebenbei werden sie kleiner, ohne dass sich ein Bildpunkt ändert.

**[Im Browser öffnen](https://lelandro99.github.io/texturepack-transformer/)** – keine Installation, das Pack bleibt auf deinem Gerät.

![Ein Pack für 1.8.9, umgewandelt für drei neuere Versionen](bilder/texturepack-transformer.png)

*English: Texturepack Transformer converts Minecraft Java resource packs between all game versions from 1.6.1 to 26.4.1, forwards and backwards. It renames and re-cuts textures, rewrites models, block states and item definitions, losslessly shrinks every image and reports common mistakes. It runs entirely in your browser; nothing is uploaded. The interface is German.*

## Was es macht

- **Umwandeln:** Mojang hat in fast jeder Version etwas umgebaut. Die Presse geht jeden Schritt zwischen Ausgangs- und Zielversion nach, vorwärts oder rückwärts:
  - Dateien und Ordner umbenennen, auch dort, wo Texturen, Modelle und Schriften darauf verweisen
  - Sammelbilder wie `widgets.png`, `icons.png`, `particles.png` oder `paintings_kristoffer_zetterstrand.png` zerlegen oder wieder zusammensetzen
  - Truhen, Betten, Sättel, Inventar, Wasser, Karte und andere Sonderfälle neu anordnen oder umfärben
  - Modelle, Blockzustände und Gegenstandsbeschreibungen in die Form der Zielversion bringen, dazu OptiFine-Ordner
- **Mehrere Versionen auf einmal:** Für jede gewählte Version entsteht eine eigene ZIP-Datei mit einem Bericht, was sich geändert hat.
- **Bilder verkleinern:** Jede PNG-Datei wird neu gepackt, danach wieder ausgepackt und Punkt für Punkt mit dem Original verglichen. Ist etwas anders oder nicht kleiner, bleibt das Original drin.
- **Fehler finden:** beschädigte Bilder, JPEG-Dateien mit der Endung `.png`, fehlende Texturen und Modelle, kaputtes JSON, falsche Animationen, unerlaubte Dateinamen, Packs in einem Unterordner.

## Was es nicht macht

- Es erfindet keine Texturen. Für Blöcke, die es in der Ausgangsversion noch nicht gab, zeigt das Spiel sein normales Aussehen.
- Hat Mojang das Modell eines Tieres oder Gegenstands neu gebaut, passt die alte Textur nicht mehr darauf. Das betrifft zum Beispiel Pferde, Dorfbewohner, Hasen und Boote. Solche Bilder fallen weg und stehen im Bericht.
- Alte Versionen legen viele Symbole in ein gemeinsames Bild. Hat das Pack nur einen Teil davon, fällt dieses Bild weg und steht im Bericht. Mit der eigenen Spieldatei (`.minecraft/versions/…/….jar`) füllt die Presse die Lücken. Solche Packs nicht weitergeben, die ergänzten Teile gehören Mojang.
- Shader sind fest an ihre Version gebunden und fallen weg, wenn die Zielversion andere benutzt. Übersetzungen und eigene Schriften schaffen es nicht über die Grenze zwischen 1.12 und 1.13.
- Packs für die Bedrock-Ausgabe und Texture Packs von vor 1.6 gehen nicht.

## Geprüft

- Die vollständigen Texturen, Modelle und Blockzustände von Minecraft 1.8.9 und 26.4 sowie vier echte Packs, jeweils in alle 30 Versionsstufen umgewandelt: 180 Packs, alle ZIP-, JSON- und PNG-Dateien darin lesbar.
- Rundreise von 1.8.9 nach 26.4 und zurück: Von 1043 Texturen kommen 762 wieder an, 744 davon Bild für Bild gleich. Die 18 anderen baut das Spiel inzwischen anders auf, etwa Wasser, Karte und Schriftzug. Von den 281 fehlenden sind 222 alte Schriftseiten, der Rest gehört zu umgebauten Modellen oder zu Bildern, die neue Versionen nicht mehr kennen.
- Ein 32x-Pack von 26.4 nach 1.21.4: Von 1956 Bildern stimmen 1955 mit dem Ausgangspack überein, eins wurde neu zusammengesetzt. Verglichen hat ein zweites, unabhängiges Programm (Pillow).

Verglichen wurde mit den Dateien des Spiels. Im laufenden Spiel ist nicht jede Kombination ausprobiert. Sieht etwas falsch aus, hilft ein [Issue](https://github.com/Lelandro99/texturepack-transformer/issues) mit Pack und Zielversion.

Größe und Dauer bei zwei eigenen 32x-Packs, die vorher schon mit höchster Stufe gepackt waren:

| Pack | Bilder | Vorher | Nur verkleinert | In eine Version | In alle 30 |
|---|---:|---:|---:|---:|---:|
| Minecraft 1.8.9 | 535 | 1741 KB | 1569 KB (−9,9 %) | 6 s | 8 s |
| Minecraft 26.4 | 2372 | 4125 KB | 3731 KB (−9,6 %) | 10 s | 12 s |

„Gründlich pressen“ spart beim kleineren Pack 12,5 % statt 9,9 %, braucht dafür aber gut eine Minute.

## Auf der Kommandozeile

```
cargo install --git https://github.com/Lelandro99/texturepack-transformer
texturepack-transformer MeinPack.zip --ziel 1.8.9,1.21.4
```

Das ergibt `MeinPack_1.6.1-1.8.9.zip` und `MeinPack_1.21.4.zip`. Das Original wird nie überschrieben. Mit `--ziel alle` entstehen alle Versionen, `texturepack-transformer --hilfe` zeigt den Rest.

## Wie es gebaut ist

Der Kern ist in Rust geschrieben und läuft als WebAssembly in einem Hintergrund-Thread des Browsers. Die Seite kommt ohne Framework und ohne fremde Dienste aus. Eine Content Security Policy verbietet dem Browser jede Verbindung zu anderen Servern.

| Datei | Aufgabe |
|---|---|
| `src/bild.rs` | PNG verlustfrei neu packen: beste Farbdarstellung und besten Filter suchen, Ergebnis vergleichen |
| `src/pruefung.rs` | Verweise, Animationen und Dateinamen prüfen |
| `src/versionen.rs` | Packformate aller Spielversionen |
| `src/umwandeln/` | die Schritte zwischen den Versionen: Zuschnitt, Sonderfälle, Modelle, Blockzustände, OptiFine |
| `src/tabellen/` | was zwischen zwei Versionen umbenannt, zerlegt oder entfernt wurde |
| `werkzeug/` | erzeugt diese Tabellen aus den Dateilisten der Spielversionen |
| `src/paket.rs` | ZIP lesen, alles zusammenführen, ZIP schreiben |
| `src/wasm.rs` | Brücke zum Browser |
| `web/` | die Webseite |

Selbst bauen:

```
cargo test
rustup target add wasm32-unknown-unknown
cargo build --release --lib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/texturepack_transformer.wasm web/
python -m http.server --directory web
```

Bilder aus Minecraft sind nicht enthalten. Die Zuschnittlisten in `src/tabellen/zuschnitt.txt` stammen aus Mojangs Werkzeug [slicer](https://github.com/Mojang/slicer) ([MIT](LICENSE-slicer)).

Kein offizielles Minecraft-Produkt, nicht von Mojang oder Microsoft. Lizenz: [MIT](LICENSE).
