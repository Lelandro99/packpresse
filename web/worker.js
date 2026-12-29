'use strict';
// Rechnet im Hintergrund, damit die Seite bedienbar bleibt.

const modul = WebAssembly.compileStreaming(fetch('packpresse.wasm'));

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
    p.hinein(new Uint8Array(await data.datei.arrayBuffer()));
    p.hinein(new TextEncoder().encode(JSON.stringify(data.einstellungen)));
    const anzahl = p.rufen.pp_pressen();
    const bericht = alsJson(p.heraus(0));
    const packs = [];
    for (let n = 1; n < anzahl; n++) packs.push(p.heraus(n).buffer);
    postMessage({ typ: 'fertig', bericht, packs }, packs);
  } catch (fehler) {
    console.error(fehler);
    const text = data.typ === 'versionen'
      ? 'Die Presse konnte nicht geladen werden. Lade die Seite neu, oder nimm einen aktuellen Browser.'
      : 'Beim Pressen ist etwas schiefgegangen. Vielleicht ist das Pack zu groß für den Speicher des Browsers.';
    postMessage({ typ: 'fertig', bericht: { fehler: text }, packs: [] });
  }
};
