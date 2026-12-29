'use strict';

const $ = (id) => document.getElementById(id);
const arbeiter = new Worker('worker.js');
let datei = null;
let arbeitet = false;
let adressen = [];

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

function pressen() {
  if (!datei || arbeitet) return;
  arbeitet = true;
  melden('');
  weg(0);
  ablage('arbeitet', datei.name, 'wird gepresst und geprüft …');
  $('nochmal').disabled = true;
  $('ergebnis').hidden = true;
  arbeiter.postMessage({
    typ: 'pressen',
    datei,
    einstellungen: {
      ziele: [...document.querySelectorAll('#versionen input:checked')].map((e) => Number(e.value)),
      gruendlich: $('gruendlich').checked,
      aufraeumen: $('aufraeumen').checked,
    },
  });
}

function annehmen(neu) {
  if (!neu || arbeitet) return;
  if (!/\.zip$/i.test(neu.name)) {
    melden('Bitte eine ZIP-Datei nehmen. Liegt dein Pack als Ordner vor, packe ihn vorher als ZIP.');
    return;
  }
  datei = neu;
  pressen();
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

function ergebnisZeigen(bericht, packs) {
  adressen.forEach((a) => URL.revokeObjectURL(a));
  adressen = [];
  const stamm = datei.name.replace(/\.zip$/i, '');
  const mitZiel = document.querySelector('#versionen input:checked') !== null;
  const kleinstes = Math.min(...bericht.ausgaben.map((a) => a.bytes));
  const gespart = 1 - kleinstes / bericht.eingabe;
  const prozent = new Intl.NumberFormat('de-DE', { style: 'percent', maximumFractionDigits: 1 });

  $('ergebnis-titel').textContent = gespart > 0.0005
    ? `${prozent.format(gespart)} kleiner`
    : 'Kleiner geht es nicht';
  $('balken').style.width = `${Math.min(100, (kleinstes / bericht.eingabe) * 100)}%`;
  const saetze = [`Von ${groesse(bericht.eingabe)} auf ${groesse(kleinstes)}.`];
  if (bericht.quelle) saetze.push(`Das Pack ist für Minecraft ${bericht.quelle.label} gebaut.`);
  if (bericht.bilder.kleiner) saetze.push(`${zahl.format(bericht.bilder.kleiner)} von ${anzahl(bericht.bilder.anzahl, 'Bild', 'Bildern')} ließen sich verkleinern, alle sehen genau gleich aus.`);
  if (bericht.entfernt.length) saetze.push(`${anzahl(bericht.entfernt.length, 'überflüssige Datei', 'überflüssige Dateien')} weggelassen.`);
  $('vergleich-text').textContent = saetze.join(' ');

  $('downloads').replaceChildren(...bericht.ausgaben.map((a, n) => {
    const adresse = URL.createObjectURL(new Blob([packs[n]], { type: 'application/zip' }));
    adressen.push(adresse);
    const zusatz = mitZiel ? a.label.replaceAll(' – ', '-') : 'gepresst';
    const text = mitZiel ? `Für ${a.label} herunterladen` : 'Gepresstes Pack herunterladen';
    return element('li', {}, element('a', { href: adresse, download: `${stamm}_${zusatz}.zip` },
      text, element('span', { textContent: groesse(a.bytes) })));
  }));
  befundeZeigen(bericht.befunde);
  $('ergebnis').hidden = false;
}

arbeiter.onmessage = ({ data }) => {
  if (data.typ === 'fortschritt') {
    weg(data.prozent);
  } else if (data.typ === 'versionen') {
    $('versionen').replaceChildren(...data.liste.reverse().map((v) =>
      element('label', {}, element('input', { type: 'checkbox', value: v.format }), v.label)));
  } else if (data.typ === 'fertig') {
    arbeitet = false;
    $('nochmal').disabled = false;
    if (data.bericht.fehler) {
      weg(0);
      ablage('leer', 'Pack hier ablegen', 'oder klicken und die ZIP-Datei auswählen');
      melden(data.bericht.fehler);
      return;
    }
    weg(100);
    ablage('fertig', datei.name, 'ist fertig. Für das nächste Pack hier ablegen oder klicken');
    $('nochmal').hidden = false;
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
$('nochmal').addEventListener('click', () => {
  pressen();
  $('presse').scrollIntoView({ block: 'center' });
});

// Die ganze Seite nimmt Dateien an, damit niemand genau zielen muss.
let tiefe = 0;
addEventListener('dragenter', (e) => {
  e.preventDefault();
  tiefe++;
  if (!arbeitet) $('presse').dataset.zustand = 'drueber';
});
addEventListener('dragleave', () => {
  if (--tiefe === 0 && !arbeitet) $('presse').dataset.zustand = datei ? 'fertig' : 'leer';
});
addEventListener('dragover', (e) => e.preventDefault());
addEventListener('drop', (e) => {
  e.preventDefault();
  tiefe = 0;
  if (!arbeitet) $('presse').dataset.zustand = datei ? 'fertig' : 'leer';
  annehmen(e.dataTransfer.files[0]);
});
