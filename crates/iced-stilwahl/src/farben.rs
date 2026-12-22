//! Farbpaletten der drei Stile (jeweils hell und dunkel) und Farb-Hilfsfunktionen.
//!
//! Die Werte sind den jeweiligen Design-Systemen nachempfunden:
//!
//! * **Fluent**: WinUI 3 / Windows 11 (Mica-Fensterhintergrund, Karten, Akzent
//!   `#005fb8` hell bzw. `#60cdff` dunkel).
//! * **Adwaita**: libadwaita 1.6 (GNOME), Akzent `#3584e4`.
//! * **Breeze**: KDE Plasma 6 (Breeze Hell / Breeze Dunkel), Akzent `#3daee9`.
//!
//! Es sind Näherungen, keine pixelgenauen Kopien: iced kennt keine
//! Transparenz-Überlagerung wie WinUI oder GTK, deshalb sind
//! halbtransparente Systemfarben hier gegen den Fensterhintergrund
//! vorgemischt (siehe [`ueberlagere`]).

use iced::Color;

use crate::erkennung::{Helligkeit, Stil};

/// Baut eine [`Color`] aus einem `0xRRGGBB`-Wert.
pub fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Gibt die Farbe mit neuem Alphawert zurück (die RGB-Anteile bleiben).
pub fn mit_alpha(farbe: Color, alpha: f32) -> Color {
    Color { a: alpha, ..farbe }
}

/// Mischt zwei Farben linear (in sRGB, reicht für UI-Zwecke).
///
/// `t = 0.0` ergibt `a`, `t = 1.0` ergibt `b`.
pub fn mische(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Legt `oben` (mit seinem Alphawert) über die deckende Farbe `unten` und
/// liefert das deckende Ergebnis. So werden halbtransparente Systemfarben
/// vorgemischt.
pub fn ueberlagere(unten: Color, oben: Color) -> Color {
    Color {
        r: unten.r + (oben.r - unten.r) * oben.a,
        g: unten.g + (oben.g - unten.g) * oben.a,
        b: unten.b + (oben.b - unten.b) * oben.a,
        a: 1.0,
    }
}

/// Relative Luminanz nach WCAG 2.x (0.0 = schwarz, 1.0 = weiß).
pub fn luminanz(farbe: Color) -> f32 {
    fn linear(x: f32) -> f32 {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(farbe.r) + 0.7152 * linear(farbe.g) + 0.0722 * linear(farbe.b)
}

/// Kontrastverhältnis zweier Farben nach WCAG (1.0 bis 21.0).
pub fn kontrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminanz(a), luminanz(b));
    let (hell, dunkel) = if la > lb { (la, lb) } else { (lb, la) };
    (hell + 0.05) / (dunkel + 0.05)
}

const WEISS: Color = Color::WHITE;
const SCHWARZ: Color = Color::BLACK;

/// Alle Farben, die die Widget-Styles dieser Crate benutzen.
///
/// Jede Farbe ist deckend (Alpha 1.0), außer `schatten` und `auswahl`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Farben {
    /// Fensterhintergrund (Fluent: Mica, Adwaita: `window_bg`, Breeze: Window).
    pub fenster: Color,
    /// Inhaltsfläche, z. B. Listen und Textflächen (Adwaita: `view_bg`).
    pub flaeche: Color,
    /// Erhöhte Fläche: Karten, Gruppen, Dialoge.
    pub karte: Color,
    /// Kopfleiste bzw. Werkzeugleiste.
    pub kopfleiste: Color,
    /// Seitenleiste bzw. Navigationsbereich.
    pub seitenleiste: Color,
    /// Standard-Knopf im Ruhezustand.
    pub knopf: Color,
    /// Standard-Knopf unter dem Mauszeiger.
    pub knopf_hover: Color,
    /// Standard-Knopf, gedrückt.
    pub knopf_gedrueckt: Color,
    /// Rahmenfarbe des Standard-Knopfs (bei Adwaita unbenutzt, dort 0 px).
    pub knopf_rand: Color,
    /// Hintergrund von Eingabefeldern im Ruhezustand.
    pub eingabe: Color,
    /// Hintergrund von Eingabefeldern unter dem Mauszeiger.
    pub eingabe_hover: Color,
    /// Hintergrund von Eingabefeldern mit Fokus.
    pub eingabe_fokus: Color,
    /// Rahmen von Eingabefeldern.
    pub eingabe_rand: Color,
    /// Normaler Text.
    pub text: Color,
    /// Gedämpfter Text (Beschreibungen, Platzhalter).
    pub text_gedaempft: Color,
    /// Dezente Trennlinie bzw. Kartenrand.
    pub rand: Color,
    /// Kräftiger Rand für Checkboxen, Radiobuttons, Schienen.
    pub rand_betont: Color,
    /// Akzentfarbe (gefüllte Knöpfe, Fokus, Auswahl).
    pub akzent: Color,
    /// Text auf der Akzentfarbe.
    pub akzent_text: Color,
    /// Akzentfarbe unter dem Mauszeiger.
    pub akzent_hover: Color,
    /// Akzentfarbe, gedrückt.
    pub akzent_gedrueckt: Color,
    /// Textauswahl (Akzent, halbtransparent).
    pub auswahl: Color,
    /// Erfolg / positiv.
    pub erfolg: Color,
    /// Warnung / neutral.
    pub warnung: Color,
    /// Fehler / gefährliche Aktion.
    pub gefahr: Color,
    /// Schattenfarbe (halbtransparent).
    pub schatten: Color,
}

impl Farben {
    /// Liefert die Palette für Stil und Helligkeit.
    pub fn fuer(stil: Stil, helligkeit: Helligkeit) -> Self {
        match (stil, helligkeit) {
            (Stil::Fluent, Helligkeit::Hell) => Self::fluent_hell(),
            (Stil::Fluent, Helligkeit::Dunkel) => Self::fluent_dunkel(),
            (Stil::Adwaita, Helligkeit::Hell) => Self::adwaita_hell(),
            (Stil::Adwaita, Helligkeit::Dunkel) => Self::adwaita_dunkel(),
            (Stil::Breeze, Helligkeit::Hell) => Self::breeze_hell(),
            (Stil::Breeze, Helligkeit::Dunkel) => Self::breeze_dunkel(),
        }
    }

    /// Ersetzt die Akzentfarbe und leitet Hover, Gedrückt, Text-auf-Akzent
    /// und Auswahl neu ab. Hell/Dunkel und Stil bleiben unverändert.
    pub fn mit_akzent(mut self, stil: Stil, akzent: Color) -> Self {
        let akzent = Color { a: 1.0, ..akzent };
        self.akzent = akzent;
        // Text auf Akzent: weiß, wenn der Kontrast für große UI-Schrift reicht
        // (>= 3:1), sonst fast schwarz.
        self.akzent_text = if kontrast(WEISS, akzent) >= 3.0 {
            WEISS
        } else {
            hex(0x1a1a1a)
        };
        self.leite_akzentzustaende_ab(stil);
        self
    }

    /// Berechnet Hover-, Gedrückt- und Auswahlfarbe aus `akzent`.
    fn leite_akzentzustaende_ab(&mut self, stil: Stil) {
        let (hover, gedrueckt) = match stil {
            // WinUI: Zustände sind der Akzent mit 90 % bzw. 80 % Deckkraft,
            // also gemischt mit dem Hintergrund dahinter.
            Stil::Fluent => (
                mische(self.akzent, self.fenster, 0.10),
                mische(self.akzent, self.fenster, 0.20),
            ),
            // libadwaita: Hover heller, Gedrückt dunkler.
            Stil::Adwaita => (
                mische(self.akzent, WEISS, 0.10),
                mische(self.akzent, SCHWARZ, 0.12),
            ),
            Stil::Breeze => (
                mische(self.akzent, WEISS, 0.12),
                mische(self.akzent, SCHWARZ, 0.15),
            ),
        };
        self.akzent_hover = hover;
        self.akzent_gedrueckt = gedrueckt;
        self.auswahl = mit_alpha(self.akzent, 0.35);
    }

    /// Fertigt die Palette an und leitet danach die Akzentzustände ab.
    fn fertig(mut self, stil: Stil) -> Self {
        self.leite_akzentzustaende_ab(stil);
        self
    }

    fn fluent_hell() -> Self {
        let fenster = hex(0xf3f3f3);
        Self {
            fenster,
            flaeche: hex(0xffffff),
            karte: hex(0xfbfbfb),
            kopfleiste: fenster,
            seitenleiste: hex(0xeeeeee),
            knopf: hex(0xfbfbfb),
            knopf_hover: hex(0xf6f6f6),
            knopf_gedrueckt: hex(0xf0f0f0),
            knopf_rand: hex(0xe0e0e0),
            eingabe: hex(0xfbfbfb),
            eingabe_hover: hex(0xf6f6f6),
            eingabe_fokus: hex(0xffffff),
            eingabe_rand: hex(0xd0d0d0),
            text: hex(0x1a1a1a),
            text_gedaempft: hex(0x5f5f5f),
            rand: hex(0xe5e5e5),
            rand_betont: hex(0x8a8a8a),
            akzent: hex(0x005fb8),
            akzent_text: WEISS,
            akzent_hover: WEISS,
            akzent_gedrueckt: WEISS,
            auswahl: WEISS,
            erfolg: hex(0x0f7b0f),
            warnung: hex(0x9d5d00),
            gefahr: hex(0xc42b1c),
            schatten: Color::from_rgba(0.0, 0.0, 0.0, 0.14),
        }
        .fertig(Stil::Fluent)
    }

    fn fluent_dunkel() -> Self {
        let fenster = hex(0x202020);
        Self {
            fenster,
            flaeche: hex(0x2d2d2d),
            karte: hex(0x2b2b2b),
            kopfleiste: fenster,
            seitenleiste: hex(0x1c1c1c),
            knopf: hex(0x2d2d2d),
            knopf_hover: hex(0x323232),
            knopf_gedrueckt: hex(0x272727),
            knopf_rand: hex(0x383838),
            eingabe: hex(0x2d2d2d),
            eingabe_hover: hex(0x323232),
            eingabe_fokus: hex(0x1f1f1f),
            eingabe_rand: hex(0x4a4a4a),
            text: hex(0xffffff),
            text_gedaempft: hex(0xcacaca),
            rand: hex(0x383838),
            rand_betont: hex(0x9a9a9a),
            akzent: hex(0x60cdff),
            akzent_text: hex(0x000000),
            akzent_hover: WEISS,
            akzent_gedrueckt: WEISS,
            auswahl: WEISS,
            erfolg: hex(0x6ccb5f),
            warnung: hex(0xfce100),
            gefahr: hex(0xff99a4),
            schatten: Color::from_rgba(0.0, 0.0, 0.0, 0.36),
        }
        .fertig(Stil::Fluent)
    }

    fn adwaita_hell() -> Self {
        Self {
            fenster: hex(0xfafafb),
            flaeche: hex(0xffffff),
            karte: hex(0xffffff),
            kopfleiste: hex(0xebebeb),
            seitenleiste: hex(0xebebeb),
            knopf: hex(0xebebec),
            knopf_hover: hex(0xe4e4e5),
            knopf_gedrueckt: hex(0xd9d9da),
            knopf_rand: hex(0xebebec),
            eingabe: hex(0xebebec),
            eingabe_hover: hex(0xe4e4e5),
            eingabe_fokus: hex(0xebebec),
            eingabe_rand: hex(0xd8d8d9),
            text: hex(0x323233),
            text_gedaempft: hex(0x77767b),
            rand: hex(0xdadadb),
            rand_betont: hex(0x9a9996),
            akzent: hex(0x3584e4),
            akzent_text: WEISS,
            akzent_hover: WEISS,
            akzent_gedrueckt: WEISS,
            auswahl: WEISS,
            erfolg: hex(0x2ec27e),
            warnung: hex(0xe5a50a),
            gefahr: hex(0xe01b24),
            schatten: Color::from_rgba(0.0, 0.0, 0.0, 0.10),
        }
        .fertig(Stil::Adwaita)
    }

    fn adwaita_dunkel() -> Self {
        Self {
            fenster: hex(0x242424),
            flaeche: hex(0x1e1e1e),
            karte: hex(0x353535),
            kopfleiste: hex(0x303030),
            seitenleiste: hex(0x303030),
            knopf: hex(0x383838),
            knopf_hover: hex(0x424242),
            knopf_gedrueckt: hex(0x4a4a4a),
            knopf_rand: hex(0x383838),
            eingabe: hex(0x383838),
            eingabe_hover: hex(0x424242),
            eingabe_fokus: hex(0x383838),
            eingabe_rand: hex(0x4a4a4a),
            text: hex(0xffffff),
            text_gedaempft: hex(0x9a9996),
            rand: hex(0x444444),
            rand_betont: hex(0x77767b),
            akzent: hex(0x3584e4),
            akzent_text: WEISS,
            akzent_hover: WEISS,
            akzent_gedrueckt: WEISS,
            auswahl: WEISS,
            erfolg: hex(0x26a269),
            warnung: hex(0xcd9309),
            gefahr: hex(0xc01c28),
            schatten: Color::from_rgba(0.0, 0.0, 0.0, 0.40),
        }
        .fertig(Stil::Adwaita)
    }

    fn breeze_hell() -> Self {
        Self {
            fenster: hex(0xeff0f1),
            flaeche: hex(0xfcfcfc),
            karte: hex(0xfcfcfc),
            kopfleiste: hex(0xe3e5e7),
            seitenleiste: hex(0xe6e8ea),
            knopf: hex(0xeff0f1),
            knopf_hover: hex(0xf5f6f7),
            knopf_gedrueckt: hex(0xe4e6e8),
            knopf_rand: hex(0xbcc0c4),
            eingabe: hex(0xfcfcfc),
            eingabe_hover: hex(0xfcfcfc),
            eingabe_fokus: hex(0xfcfcfc),
            eingabe_rand: hex(0xbcc0c4),
            text: hex(0x232627),
            text_gedaempft: hex(0x7f8c8d),
            rand: hex(0xc9cdd0),
            rand_betont: hex(0x7f8c8d),
            akzent: hex(0x3daee9),
            akzent_text: hex(0xfcfcfc),
            akzent_hover: WEISS,
            akzent_gedrueckt: WEISS,
            auswahl: WEISS,
            erfolg: hex(0x27ae60),
            warnung: hex(0xf67400),
            gefahr: hex(0xda4453),
            schatten: Color::from_rgba(0.0, 0.0, 0.0, 0.18),
        }
        .fertig(Stil::Breeze)
    }

    fn breeze_dunkel() -> Self {
        Self {
            fenster: hex(0x2a2e32),
            flaeche: hex(0x1b1e20),
            karte: hex(0x31363b),
            kopfleiste: hex(0x31363b),
            seitenleiste: hex(0x2a2e32),
            knopf: hex(0x31363b),
            knopf_hover: hex(0x3a4047),
            knopf_gedrueckt: hex(0x292d31),
            knopf_rand: hex(0x5c6168),
            eingabe: hex(0x1b1e20),
            eingabe_hover: hex(0x1b1e20),
            eingabe_fokus: hex(0x1b1e20),
            eingabe_rand: hex(0x5c6168),
            text: hex(0xfcfcfc),
            text_gedaempft: hex(0xa1a9b1),
            rand: hex(0x4a4f54),
            rand_betont: hex(0x7a8187),
            akzent: hex(0x3daee9),
            akzent_text: hex(0xfcfcfc),
            akzent_hover: WEISS,
            akzent_gedrueckt: WEISS,
            auswahl: WEISS,
            erfolg: hex(0x27ae60),
            warnung: hex(0xf67400),
            gefahr: hex(0xda4453),
            schatten: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
        }
        .fertig(Stil::Breeze)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lesbarkeit: Text auf Fenster, Fläche und Karte muss in allen sechs
    /// Paletten mindestens Kontrast 4,5:1 haben (WCAG AA).
    #[test]
    fn text_ist_ueberall_lesbar() {
        for stil in Stil::ALLE {
            for hell in [Helligkeit::Hell, Helligkeit::Dunkel] {
                let f = Farben::fuer(stil, hell);
                for (name, grund) in [
                    ("fenster", f.fenster),
                    ("flaeche", f.flaeche),
                    ("karte", f.karte),
                    ("knopf", f.knopf),
                    ("eingabe", f.eingabe),
                ] {
                    let k = kontrast(f.text, grund);
                    assert!(k >= 4.5, "{stil:?}/{hell:?}: Text auf {name} nur {k:.2}:1");
                }
            }
        }
    }

    /// Text auf Akzent: mindestens 2,2:1. Breeze-Blau mit weißer Schrift liegt
    /// bei etwa 2,4:1; das entspricht dem Original, deshalb die weiche Grenze.
    #[test]
    fn akzenttext_ist_nutzbar() {
        for stil in Stil::ALLE {
            for hell in [Helligkeit::Hell, Helligkeit::Dunkel] {
                let f = Farben::fuer(stil, hell);
                let k = kontrast(f.akzent_text, f.akzent);
                assert!(k >= 2.2, "{stil:?}/{hell:?}: Akzenttext nur {k:.2}:1");
            }
        }
    }

    /// Eine eigene Akzentfarbe liefert immer einen lesbaren Text darauf.
    #[test]
    fn eigener_akzent_waehlt_lesbaren_text() {
        for rgb in [0xffeb3b_u32, 0x0b3d91, 0x00ff00, 0x222222, 0xffffff] {
            let f = Farben::fuer(Stil::Adwaita, Helligkeit::Hell).mit_akzent(Stil::Adwaita, hex(rgb));
            assert!(
                kontrast(f.akzent_text, f.akzent) >= 3.0,
                "Akzent {rgb:06x}: Text unlesbar"
            );
        }
    }

    #[test]
    fn mischen_und_ueberlagern() {
        let m = mische(SCHWARZ, WEISS, 0.5);
        assert!((m.r - 0.5).abs() < 1e-6);
        let u = ueberlagere(WEISS, Color::from_rgba(0.0, 0.0, 0.0, 0.25));
        assert!((u.r - 0.75).abs() < 1e-6 && u.a == 1.0);
    }
}
