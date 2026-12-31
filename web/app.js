'use strict';

const $ = (id) => document.getElementById(id);
const arbeiter = new Worker('worker.js');
let datei = null;
let erkannt = null;
let arbeitet = false;
let adressen = [];
let bildadressen = [];
let versionen = [];
/** Spieldateien nach Stufe, aus ihnen kommen fehlende Teile. */
const spieldateien = new Map();

const zahl = new Intl.NumberFormat('de-DE');
function groesse(bytes) {
  if (bytes < 10240) return `${zahl.format(bytes)} Byte`;
  if (bytes < 1024 * 1024) return `${zahl.format(Math.ceil(bytes / 1024))} KB`;
  return `${new Intl.NumberFormat('de-DE', { maximumFractionDigits: 2 }).format(bytes / 1024 / 1024)} MB`;
}
const anzahl = (n, eins, viele) => `${zahl.format(n)} ${n === 1 ? eins : viele}`;

function element(art, eigenschaften = {}, ...kinder) {
  const e = Object.assign(document.createElement(art), eigenschaften);
  e.append(...kinder);
  return e;
}

function melden(text) {
  $('meldung').textContent = text;
  $('meldung').hidden = !text;
}

function weg(prozent) {
  $('presse').style.setProperty('--weg', prozent / 100);
  $('fortschritt').value = prozent;
}

function ablage(zustand, titel, text) {
  $('presse').dataset.zustand = zustand;
  $('ablage-titel').textContent = titel;
  $('ablage-text').textContent = text;
  $('fortschritt').hidden = zustand !== 'arbeitet';
}

const gewaehlt = () => [...document.querySelectorAll('#versionen input:checked')].map((e) => Number(e.value));
const name = (stufe) => versionen.find((v) => v.stufe === stufe)?.label ?? '';

/** Hält Knopf, Auswahl und Texte auf dem Stand der Einstellungen. */
function auffrischen() {
  const ziele = gewaehlt();
  $('los').disabled = !datei || arbeitet || !versionen.length;
  if (arbeitet) $('los').textContent = 'Arbeitet …';
  else if (!datei) $('los').textContent = 'Zuerst ein Pack ablegen';
  else if (!versionen.length) $('los').textContent = 'Lädt noch …';
  else if (!ziele.length) $('los').textContent = 'Nur verkleinern';
  else if (ziele.length === 1) $('los').textContent = `Für ${name(ziele[0])} umwandeln`;
  else $('los').textContent = `In ${ziele.length} Versionen umwandeln`;
  $('alle').textContent = versionen.length && ziele.length === versionen.length ? 'Auswahl leeren' : 'Alle auswählen';
  const quelle = $('quelle').value === '' ? erkannt?.stufe : Number($('quelle').value);
  document.querySelectorAll('#versionen label').forEach((l) => {
    l.classList.toggle('quelle', Number(l.firstChild.value) === quelle);
  });
}

function pressen() {
  if (!datei || arbeitet) return;
  arbeitet = true;
  melden('');
  weg(0);
  const ziele = gewaehlt();
  ablage('arbeitet', datei.name, ziele.length ? 'wird umgewandelt und geprüft …' : 'wird gepresst und geprüft …');
  $('ergebnis').hidden = true;
  auffrischen();
  $('presse').scrollIntoView({ block: 'center' });
  arbeiter.postMessage({
    typ: 'pressen',
    datei,
    originale: ziele.filter((z) => spieldateien.has(z)).map((z) => spieldateien.get(z)),
    einstellungen: {
      ziele,
      quelle: $('quelle').value === '' ? null : Number($('quelle').value),
      gruendlich: $('gruendlich').checked,
      aufraeumen: $('aufraeumen').checked,
    },
  });
}

function vorschau(bilder) {
  bildadressen.forEach((a) => URL.revokeObjectURL(a));
  bildadressen = bilder.map((b) => URL.createObjectURL(new Blob([b], { type: 'image/png' })));
  $('vorschau').replaceChildren(...bildadressen.map((src) => element('img', { src, alt: '' })));
  $('vorschau').hidden = !bilder.length;
}

function leeren() {
  datei = null;
  erkannt = null;
  vorschau([]);
  weg(0);
  ablage('leer', 'Pack hier ablegen', 'oder klicken und die ZIP-Datei auswählen');
  auffrischen();
}

function annehmen(neu) {
  if (!neu || arbeitet) return;
  if (/\.jar$/i.test(neu.name)) {
    $('original-kasten').open = true;
    spieldateiAnnehmen([neu]);
    return;
  }
  if (!/\.zip$/i.test(neu.name)) {
    melden('Bitte eine ZIP-Datei nehmen. Liegt dein Pack als Ordner vor, packe ihn vorher als ZIP.');
    return;
  }
  leeren();
  melden('');
  $('ergebnis').hidden = true;
  datei = neu;
  ablage('bereit', neu.name, 'wird angesehen …');
  auffrischen();
  arbeiter.postMessage({ typ: 'ansehen', datei: neu });
}

function angesehen({ datei: welche, pack, bilder }) {
  if (welche !== datei && welche.name !== datei?.name) return;
  if (pack.fehler) {
    leeren();
    melden(pack.fehler);
    return;
  }
  erkannt = pack;
  vorschau(bilder);
  if (!arbeitet) {
    ablage('bereit', datei.name, pack.label
      ? `Gebaut für Minecraft ${pack.label}. Wähle unten, wohin es soll.`
      : 'Die Version steht nicht im Pack. Wähle unten, wohin es soll.');
  }
  auffrischen();
}

// --- Spieldateien ---

function spieldateiAnnehmen(liste) {
  for (const jar of liste) {
    $('originale').append(element('li', { textContent: `${jar.name} wird gelesen …`, title: jar.name }));
    arbeiter.postMessage({ typ: 'original', datei: jar });
  }
}

function spieldateiGelesen({ datei: jar, spiel }) {
  const zeile = [...$('originale').children].find((l) => l.title === jar.name && !l.dataset.stufe && !l.dataset.fehler);
  if (!zeile) return;
  if (spiel.fehler) {
    zeile.dataset.fehler = 'ja';
    zeile.textContent = `${jar.name}: ${spiel.fehler}`;
    return;
  }
  document.querySelector(`#originale [data-stufe="${spiel.stufe}"]`)?.remove();
  spieldateien.set(spiel.stufe, jar);
  zeile.dataset.stufe = spiel.stufe;
  const entfernen = element('button', { type: 'button', className: 'klein', textContent: 'Entfernen' });
  entfernen.addEventListener('click', () => {
    spieldateien.delete(spiel.stufe);
    zeile.remove();
  });
  zeile.replaceChildren(`${jar.name} füllt Lücken für ${spiel.label}. `, entfernen);
}

const GRUPPEN = [
  ['fehler', 'Fehler', 'Fehler'],
  ['warnung', 'Warnung', 'Warnungen'],
  ['hinweis', 'Hinweis', 'Hinweise'],
];
const HOECHSTENS = 300;

function befundeZeigen(befunde) {
  const ziel = $('befunde');
  ziel.replaceChildren();
  if (!befunde.length) {
    ziel.append(element('p', { textContent: 'Keine Fehler gefunden.' }));
    return;
  }
  for (const [schwere, eins, viele] of GRUPPEN) {
    const treffer = befunde.filter((b) => b.schwere.toLowerCase() === schwere);
    if (!treffer.length) continue;
    const liste = element('ul');
    for (const b of treffer.slice(0, HOECHSTENS)) {
      const zeile = element('li', {}, b.text);
      if (b.datei) zeile.prepend(element('code', { textContent: b.datei }));
      liste.append(zeile);
    }
    if (treffer.length > HOECHSTENS) {
      liste.append(element('li', { textContent: `und ${zahl.format(treffer.length - HOECHSTENS)} weitere` }));
    }
    const gruppe = element('details', { className: 'gruppe', open: schwere !== 'hinweis' },
      element('summary', { textContent: anzahl(treffer.length, eins, viele) }), liste);
    gruppe.dataset.schwere = schwere;
    ziel.append(gruppe);
  }
}

/** Erzählt in Listenpunkten, was für eine Version umgebaut wurde. */
function umbauZeigen(u, label) {
  const punkte = [];
  const getan = [
    [u.umbenannt, 'umbenannt'], [u.angepasst, 'angepasst'],
    [u.geschnitten, 'zerlegt oder zusammengesetzt'], [u.gezeichnet, 'neu gezeichnet'],
  ].filter(([n]) => n).map(([n, was]) => `${zahl.format(n)} ${was}`);
  if (getan.length) punkte.push(`Dateien: ${getan.join(', ')}.`);
  if (u.ergaenzt) punkte.push(`${anzahl(u.ergaenzt, 'Bild', 'Bilder')} aus der Spieldatei ergänzt.`);
  if (u.ohne_gegenstueck) punkte.push(`${anzahl(u.ohne_gegenstueck, 'Datei', 'Dateien')} weggelassen, weil es sie in dieser Version nicht gibt.`);
  punkte.push(...u.hinweise);
  for (const { grund, dateien } of u.weg) {
    const kurz = dateien.slice(0, 3).join(', ');
    const rest = dateien.length > 3 ? ` und ${zahl.format(dateien.length - 3)} weitere` : '';
    punkte.push(`Weggelassen, ${grund}: ${kurz}${rest}.`);
  }
  const kasten = element('details', { className: 'umbau' },
    element('summary', { textContent: 'Was sich geändert hat' }),
    element('ul', {}, ...punkte.map((p) => element('li', { textContent: p }))));
  if (u.luecken.length) {
    kasten.append(
      element('p', { textContent: `Diese Bilder zeigt das Spiel im normalen Aussehen. Mit der Spieldatei von ${label} lassen sie sich ergänzen:` }),
      element('ul', {}, ...u.luecken.map((l) => element('li', { textContent: `${l}.` }))));
  }
  return kasten;
}

function ergebnisZeigen(bericht, packs) {
  adressen.forEach((a) => URL.revokeObjectURL(a));
  adressen = [];
  const stamm = datei.name.replace(/\.zip$/i, '');
  const mitZiel = bericht.ausgaben.some((a) => a.umbau) || gewaehlt().length > 0;
  const kleinstes = Math.min(...bericht.ausgaben.map((a) => a.bytes));
  const gespart = 1 - kleinstes / bericht.eingabe;
  const prozent = new Intl.NumberFormat('de-DE', { style: 'percent', maximumFractionDigits: 1 });
  const saetze = [];

  $('vergleich').hidden = mitZiel;
  if (mitZiel) {
    $('ergebnis-titel').textContent = bericht.ausgaben.length === 1
      ? `Fertig für ${bericht.ausgaben[0].label}`
      : `Fertig für ${bericht.ausgaben.length} Versionen`;
    saetze.push(`Dein Pack war ${groesse(bericht.eingabe)} groß.`);
  } else {
    $('ergebnis-titel').textContent = gespart > 0.0005 ? `${prozent.format(gespart)} kleiner` : 'Kleiner geht es nicht';
    $('balken').style.width = `${Math.min(100, (kleinstes / bericht.eingabe) * 100)}%`;
    saetze.push(`Von ${groesse(bericht.eingabe)} auf ${groesse(kleinstes)}.`);
  }
  if (bericht.bilder.kleiner) saetze.push(`${zahl.format(bericht.bilder.kleiner)} von ${anzahl(bericht.bilder.anzahl, 'Bild', 'Bildern')} ließen sich verkleinern und sehen genau gleich aus.`);
  if (bericht.entfernt.length) saetze.push(`${anzahl(bericht.entfernt.length, 'überflüssige Datei', 'überflüssige Dateien')} weggelassen.`);
  $('vergleich-text').textContent = saetze.join(' ');

  // Neueste Version zuerst, wie in der Auswahl darunter.
  const zeilen = bericht.ausgaben.map((a, n) => {
    const adresse = URL.createObjectURL(new Blob([packs[n]], { type: 'application/zip' }));
    adressen.push(adresse);
    const zusatz = mitZiel ? a.label.replaceAll(' – ', '-') : 'gepresst';
    const text = mitZiel ? `Minecraft ${a.label}` : 'Gepresstes Pack herunterladen';
    const zeile = element('li', {}, element('a', { href: adresse, download: `${stamm}_${zusatz}.zip` },
      text, element('span', { textContent: groesse(a.bytes) })));
    if (a.umbau) zeile.append(umbauZeigen(a.umbau, a.label));
    else if (mitZiel) zeile.append(element('p', { textContent: 'Das Pack passte schon zu dieser Version.' }));
    return zeile;
  });
  $('downloads').replaceChildren(...zeilen.reverse());
  $('alle-laden').hidden = zeilen.length < 2;
  befundeZeigen(bericht.befunde);
  $('ergebnis').hidden = false;
}

arbeiter.onmessage = ({ data }) => {
  if (data.typ === 'fortschritt') {
    weg(data.prozent);
  } else if (data.typ === 'versionen') {
    versionen = data.liste.reverse();
    $('versionen').replaceChildren(...versionen.map((v) =>
      element('label', {}, element('input', { type: 'checkbox', value: v.stufe }), v.label)));
    $('quelle').append(...versionen.map((v) => element('option', { value: v.stufe, textContent: v.label })));
    auffrischen();
  } else if (data.typ === 'angesehen') {
    angesehen(data);
  } else if (data.typ === 'original') {
    spieldateiGelesen(data);
  } else if (data.typ === 'fertig') {
    arbeitet = false;
    if (data.bericht.fehler) {
      leeren();
      melden(data.bericht.fehler);
      return;
    }
    weg(100);
    ablage('fertig', datei.name, 'ist fertig. Für das nächste Pack hier ablegen oder klicken');
    auffrischen();
    ergebnisZeigen(data.bericht, data.packs);
  }
};
arbeiter.onerror = () => {
  arbeitet = false;
  melden('Die Presse konnte nicht geladen werden. Lade die Seite neu, oder nimm einen aktuellen Browser.');
};
arbeiter.postMessage({ typ: 'versionen' });

$('datei').addEventListener('change', (e) => {
  annehmen(e.target.files[0]);
  e.target.value = '';
});
$('los').addEventListener('click', pressen);
$('versionen').addEventListener('change', auffrischen);
$('quelle').addEventListener('change', auffrischen);
$('alle').addEventListener('click', () => {
  const felder = [...document.querySelectorAll('#versionen input')];
  const an = felder.some((f) => !f.checked);
  felder.forEach((f) => { f.checked = an; });
  auffrischen();
});
$('original').addEventListener('change', (e) => {
  spieldateiAnnehmen(e.target.files);
  e.target.value = '';
});
$('alle-laden').addEventListener('click', async () => {
  for (const a of document.querySelectorAll('#downloads a')) {
    a.click();
    // Ohne Pause verschluckt der Browser einzelne Dateien.
    await new Promise((weiter) => setTimeout(weiter, 400));
  }
});

// Die ganze Seite nimmt Dateien an, damit niemand genau zielen muss.
let tiefe = 0;
addEventListener('dragenter', (e) => {
  e.preventDefault();
  tiefe++;
  if (!arbeitet) $('presse').dataset.zustand = 'drueber';
});
addEventListener('dragleave', () => {
  if (--tiefe === 0 && !arbeitet) $('presse').dataset.zustand = datei ? 'bereit' : 'leer';
});
addEventListener('dragover', (e) => e.preventDefault());
addEventListener('drop', (e) => {
  e.preventDefault();
  tiefe = 0;
  if (!arbeitet) $('presse').dataset.zustand = datei ? 'bereit' : 'leer';
  annehmen(e.dataTransfer.files[0]);
});
