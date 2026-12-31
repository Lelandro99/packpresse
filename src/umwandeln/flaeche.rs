//! Rechnen mit Bildflächen: ausschneiden, einsetzen, drehen, vergrößern.
//!
//! Alles arbeitet mit ganzen Bildpunkten. Es wird nie gemischt oder geglättet,
//! damit Pixelgrafik genau so bleibt, wie sie gezeichnet wurde.

use crate::bild::Bild;

/// Eine Drehung oder Spiegelung eines Ausschnitts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dreh {
    /// Oben und unten vertauscht.
    Kopf,
    /// Links und rechts vertauscht.
    Seite,
    /// Vierteldrehungen im Uhrzeigersinn.
    Viertel(u8),
}

impl Dreh {
    pub fn zurueck(self) -> Dreh {
        match self {
            Dreh::Viertel(n) => Dreh::Viertel((4 - n % 4) % 4),
            d => d,
        }
    }
}

impl Bild {
    pub fn leer(breite: u32, hoehe: u32) -> Bild {
        Bild {
            breite,
            hoehe,
            rgba: vec![0; breite as usize * hoehe as usize * 4],
            graustufen: false,
        }
    }

    pub fn punkt(&self, x: u32, y: u32) -> [u8; 4] {
        let n = (y as usize * self.breite as usize + x as usize) * 4;
        [
            self.rgba[n],
            self.rgba[n + 1],
            self.rgba[n + 2],
            self.rgba[n + 3],
        ]
    }

    pub fn setze_punkt(&mut self, x: u32, y: u32, farbe: [u8; 4]) {
        let n = (y as usize * self.breite as usize + x as usize) * 4;
        self.rgba[n..n + 4].copy_from_slice(&farbe);
    }

    /// Baut ein neues Bild, dessen Punkte aus diesem kommen. Außerhalb ist es durchsichtig.
    fn aus(&self, breite: u32, hoehe: u32, woher: impl Fn(u32, u32) -> (i64, i64)) -> Bild {
        let mut neu = Bild::leer(breite, hoehe);
        for y in 0..hoehe {
            for x in 0..breite {
                let (a, b) = woher(x, y);
                if a >= 0 && b >= 0 && a < i64::from(self.breite) && b < i64::from(self.hoehe) {
                    neu.setze_punkt(x, y, self.punkt(a as u32, b as u32));
                }
            }
        }
        neu
    }

    pub fn ausschnitt(&self, x: u32, y: u32, breite: u32, hoehe: u32) -> Bild {
        self.aus(breite, hoehe, |a, b| {
            (i64::from(a) + i64::from(x), i64::from(b) + i64::from(y))
        })
    }

    /// Setzt ein Bild ein und ersetzt dabei, was dort war, auch die Durchsichtigkeit.
    pub fn einsetzen(&mut self, b: &Bild, x: u32, y: u32) {
        for v in 0..b.hoehe {
            for u in 0..b.breite {
                if x + u < self.breite && y + v < self.hoehe {
                    self.setze_punkt(x + u, y + v, b.punkt(u, v));
                }
            }
        }
    }

    pub fn gedreht(&self, wie: Dreh) -> Bild {
        let (b, h) = (i64::from(self.breite), i64::from(self.hoehe));
        let quer = matches!(wie, Dreh::Viertel(1 | 3));
        let (nb, nh) = if quer {
            (self.hoehe, self.breite)
        } else {
            (self.breite, self.hoehe)
        };
        self.aus(nb, nh, |x, y| {
            let (x, y) = (i64::from(x), i64::from(y));
            match wie {
                Dreh::Kopf => (x, h - 1 - y),
                Dreh::Seite => (b - 1 - x, y),
                Dreh::Viertel(1) => (y, h - 1 - x),
                Dreh::Viertel(2) => (b - 1 - x, h - 1 - y),
                Dreh::Viertel(3) => (b - 1 - y, x),
                Dreh::Viertel(_) => (x, y),
            }
        })
    }

    /// Ändert die Größe, ohne Farben zu mischen.
    pub fn skaliert(&self, breite: u32, hoehe: u32) -> Bild {
        if (breite, hoehe) == (self.breite, self.hoehe) {
            return self.ausschnitt(0, 0, breite, hoehe);
        }
        self.aus(breite, hoehe, |x, y| {
            (
                i64::from(x) * i64::from(self.breite) / i64::from(breite),
                i64::from(y) * i64::from(self.hoehe) / i64::from(hoehe),
            )
        })
    }

    /// Ob irgendein Punkt zu sehen ist.
    pub fn sichtbar(&self) -> bool {
        self.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0)
    }

    /// Füllt durchsichtige Punkte mit der Farbe des nächsten sichtbaren.
    pub fn ohne_loecher(&self) -> Bild {
        let sichtbar: Vec<(i64, i64)> = (0..self.hoehe)
            .flat_map(|y| (0..self.breite).map(move |x| (x, y)))
            .filter(|&(x, y)| self.punkt(x, y)[3] > 0)
            .map(|(x, y)| (i64::from(x), i64::from(y)))
            .collect();
        self.aus(self.breite, self.hoehe, |x, y| {
            let (x, y) = (i64::from(x), i64::from(y));
            sichtbar
                .iter()
                .copied()
                .min_by_key(|(a, b)| (a - x).pow(2) + (b - y).pow(2))
                .unwrap_or((x, y))
        })
    }

    /// Ändert jede Farbe einzeln.
    pub fn umgefaerbt(&self, wie: impl Fn([u8; 4]) -> [u8; 4]) -> Bild {
        let mut neu = Bild::leer(self.breite, self.hoehe);
        for (z, q) in neu
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.rgba.as_chunks::<4>().0.iter())
        {
            z.copy_from_slice(&wie([q[0], q[1], q[2], q[3]]));
        }
        neu
    }

    /// Legt ein gleich großes Bild darüber, wo es sichtbar ist.
    pub fn darueber(&mut self, oben: &Bild) {
        for (z, q) in self
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(oben.rgba.as_chunks::<4>().0.iter())
        {
            if q[3] > 0 {
                z.copy_from_slice(q);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> Bild {
        let mut b = Bild::leer(3, 2);
        for n in 0..6u8 {
            b.setze_punkt(u32::from(n) % 3, u32::from(n) / 3, [n, n, n, 255]);
        }
        b
    }

    fn zahlen(b: &Bild) -> Vec<u8> {
        b.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
    }

    #[test]
    fn drehen_im_uhrzeigersinn() {
        let b = probe();
        assert_eq!(zahlen(&b.gedreht(Dreh::Viertel(1))), [3, 0, 4, 1, 5, 2]);
        assert_eq!(zahlen(&b.gedreht(Dreh::Viertel(2))), [5, 4, 3, 2, 1, 0]);
        assert_eq!(zahlen(&b.gedreht(Dreh::Kopf)), [3, 4, 5, 0, 1, 2]);
        assert_eq!(zahlen(&b.gedreht(Dreh::Seite)), [2, 1, 0, 5, 4, 3]);
        for d in [
            Dreh::Kopf,
            Dreh::Seite,
            Dreh::Viertel(1),
            Dreh::Viertel(2),
            Dreh::Viertel(3),
        ] {
            assert_eq!(zahlen(&b.gedreht(d).gedreht(d.zurueck())), zahlen(&b));
        }
    }

    #[test]
    fn vergroessern_mischt_keine_farben() {
        let b = probe().skaliert(6, 4);
        assert_eq!(zahlen(&b)[..6], [0, 0, 1, 1, 2, 2]);
        assert_eq!(zahlen(&b.skaliert(3, 2)), zahlen(&probe()));
    }
}
