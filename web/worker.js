'use strict';
// Rechnet im Hintergrund, damit die Seite bedienbar bleibt.

const modul = WebAssembly.compileStreaming(fetch('texturepack_transformer.wasm'));

async function presse() {
  let zuletzt = -1;
  const { exports: p } = await WebAssembly.instantiate(await modul, {
    seite: {
      fortschritt(fertig, gesamt) {
        const prozent = gesamt ? Math.floor((fertig * 100) / gesamt) : 100;
        if (prozent !== zuletzt) {
          zuletzt = prozent;
          postMessage({ typ: 'fortschritt', prozent });
        }
      },
    },
  });
  return {
    rufen: p,
    hinein(bytes) {
      const ort = p.pp_reservieren(bytes.length);
      new Uint8Array(p.memory.buffer, ort, bytes.length).set(bytes);
    },
    heraus(nummer) {
      return new Uint8Array(p.memory.buffer, p.pp_zeiger(nummer), p.pp_laenge(nummer)).slice();
    },
  };
}

const alsJson = (bytes) => JSON.parse(new TextDecoder().decode(bytes));

onmessage = async ({ data }) => {
  try {
    // Jeder Durchlauf bekommt frischen Speicher, danach wird er komplett frei.
    const p = await presse();
    if (data.typ === 'versionen') {
      p.rufen.pp_versionen();
      postMessage({ typ: 'versionen', liste: alsJson(p.heraus(0)) });
      return;
    }
    const lesen = async (datei) => p.hinein(new Uint8Array(await datei.arrayBuffer()));
    if (data.typ === 'ansehen') {
      await lesen(data.datei);
      const anzahl = p.rufen.pp_ansehen();
      const bilder = [];
      for (let n = 1; n < anzahl; n++) bilder.push(p.heraus(n));
      postMessage({ typ: 'angesehen', datei: data.datei, pack: alsJson(p.heraus(0)), bilder });
      return;
    }
    if (data.typ === 'original') {
      await lesen(data.datei);
      p.rufen.pp_original();
      postMessage({ typ: 'original', datei: data.datei, spiel: alsJson(p.heraus(0)) });
      return;
    }
    for (const jar of data.originale) {
      await lesen(jar);
      p.rufen.pp_original();
    }
    await lesen(data.datei);
    p.hinein(new TextEncoder().encode(JSON.stringify(data.einstellungen)));
    const anzahl = p.rufen.pp_pressen();
    const bericht = alsJson(p.heraus(0));
    const packs = [];
    for (let n = 1; n < anzahl; n++) packs.push(p.heraus(n).buffer);
    postMessage({ typ: 'fertig', bericht, packs }, packs);
  } catch (fehler) {
    console.error(fehler);
    if (data.typ === 'original') {
      postMessage({ typ: 'original', datei: data.datei, spiel: { fehler: 'Die Spieldatei ist nicht lesbar.' } });
      return;
    }
    const text = data.typ === 'versionen'
      ? 'Die Presse konnte nicht geladen werden. Lade die Seite neu, oder nimm einen aktuellen Browser.'
      : 'Dabei ist etwas schiefgegangen. Vielleicht ist das Pack zu groß für den Speicher des Browsers. Weniger Versionen auf einmal helfen dann.';
    postMessage({ typ: 'fertig', bericht: { fehler: text }, packs: [] });
  }
};
