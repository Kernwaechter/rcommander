//! [`Design`]: der zentrale Wert dieser Crate.
//!
//! Ein `Design` bündelt Stil, Helligkeit, Farben, Maße und Schrift. Es ist
//! `Copy`, darf also beliebig in Closures wandern; die Widget-Styles und
//! Layout-Helfer sind Methoden darauf (siehe [`crate::widgets`] und
//! [`crate::layout`]).

use iced::theme::Palette;
use iced::theme::palette::{Extended, Pair};
use iced::{Color, Font, Theme, font};

use crate::erkennung::{Helligkeit, Stil, systemakzent, systemschrift};
use crate::farben::Farben;
use crate::metriken::Metriken;

/// Stil + Helligkeit + Farben + Maße + Schrift, fertig zum Benutzen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Design {
    /// Der gewählte Stil.
    pub stil: Stil,
    /// Hell oder dunkel.
    pub helligkeit: Helligkeit,
    /// Die daraus abgeleitete Palette (inklusive eigenem Akzent).
    pub farben: Farben,
    /// Die Maße des Stils.
    pub metriken: Metriken,
    /// Name der Systemschrift, falls eine installiert ist.
    pub schrift_familie: Option<&'static str>,
    /// Vom Nutzer oder System vorgegebener Akzent. Bleibt beim Wechsel von
    /// Stil oder Helligkeit erhalten.
    pub eigener_akzent: Option<Color>,
}

impl Design {
    /// Baut ein Design für Stil und Helligkeit mit dem Standardakzent.
    pub fn neu(stil: Stil, helligkeit: Helligkeit) -> Self {
        Self::aufbauen(stil, helligkeit, None, systemschrift(stil))
    }

    /// Erkennt Desktop, Hell/Dunkel, Akzent und Systemschrift selbst.
    ///
    /// Das ist der Einstieg für „einfach so aussehen wie der Desktop“. Die
    /// Erkennung startet kurz einige Hilfsprogramme (siehe
    /// [`crate::erkennung`]); einmal beim Programmstart reicht.
    pub fn automatisch() -> Self {
        let stil = Stil::automatisch();
        let helligkeit = Helligkeit::automatisch();
        Self::aufbauen(stil, helligkeit, systemakzent(stil), systemschrift(stil))
    }

    /// Wie [`Design::automatisch`], aber mit festem Stil. Hell/Dunkel und
    /// Akzent kommen weiter vom System.
    pub fn automatisch_mit_stil(stil: Stil) -> Self {
        Self::aufbauen(
            stil,
            Helligkeit::automatisch(),
            systemakzent(stil),
            systemschrift(stil),
        )
    }

    fn aufbauen(
        stil: Stil,
        helligkeit: Helligkeit,
        akzent: Option<Color>,
        schrift_familie: Option<&'static str>,
    ) -> Self {
        let mut farben = Farben::fuer(stil, helligkeit);
        if let Some(akzent) = akzent {
            farben = farben.mit_akzent(stil, akzent);
        }
        Self {
            stil,
            helligkeit,
            farben,
            metriken: Metriken::fuer(stil),
            schrift_familie,
            eigener_akzent: akzent,
        }
    }

    /// Wechselt den Stil, behält Helligkeit und eigenen Akzent.
    #[must_use]
    pub fn mit_stil(self, stil: Stil) -> Self {
        Self::aufbauen(
            stil,
            self.helligkeit,
            self.eigener_akzent,
            systemschrift(stil),
        )
    }

    /// Wechselt hell/dunkel, behält Stil und eigenen Akzent.
    #[must_use]
    pub fn mit_helligkeit(self, helligkeit: Helligkeit) -> Self {
        Self::aufbauen(self.stil, helligkeit, self.eigener_akzent, self.schrift_familie)
    }

    /// Setzt eine eigene Akzentfarbe (Fokus, gefüllte Knöpfe, Auswahl).
    #[must_use]
    pub fn mit_akzent(self, akzent: Color) -> Self {
        Self::aufbauen(self.stil, self.helligkeit, Some(akzent), self.schrift_familie)
    }

    /// Entfernt eigenen oder erkannten Akzent und nutzt den Standard des Stils.
    #[must_use]
    pub fn ohne_akzent(self) -> Self {
        Self::aufbauen(self.stil, self.helligkeit, None, self.schrift_familie)
    }

    /// Normale Schrift. Ohne installierte Systemschrift ist das iced' Standard.
    pub fn schrift(&self) -> Font {
        match self.schrift_familie {
            Some(name) => Font::with_name(name),
            None => Font::DEFAULT,
        }
    }

    /// Fette Variante der Schrift (Überschriften, Titel).
    pub fn schrift_fett(&self) -> Font {
        Font {
            weight: font::Weight::Bold,
            ..self.schrift()
        }
    }

    /// Das [`iced::Theme`] zum Design.
    ///
    /// Alle Styles dieser Crate lesen ihre Farben direkt aus dem `Design`.
    /// Das Theme sorgt dafür, dass auch Widgets ohne Stil von hier
    /// (Tooltips, Markdown, eigene Widgets) zu den Farben passen. Übergib es
    /// iced mit `.theme(|zustand| zustand.design.theme())`.
    pub fn theme(&self) -> Theme {
        let f = self.farben;
        let palette = Palette {
            background: f.fenster,
            text: f.text,
            primary: f.akzent,
            success: f.erfolg,
            warning: f.warnung,
            danger: f.gefahr,
        };
        let name = format!(
            "{} {}",
            self.stil.kurzname(),
            if self.helligkeit.ist_dunkel() { "dunkel" } else { "hell" }
        );
        Theme::custom_with_fn(name, palette, move |palette| erweiterte_palette(palette, &f))
    }
}

/// Erzeugt die erweiterte iced-Palette aus unseren Farben.
///
/// Startpunkt ist die automatisch erzeugte Palette (sie legt `is_dark` und
/// die Textfarben fest); danach ersetzen wir die Hintergrundstufen und die
/// Akzentzustände durch die Werte des Stils.
fn erweiterte_palette(palette: Palette, f: &Farben) -> Extended {
    let mut e = Extended::generate(palette);
    let paar = |farbe: Color| Pair::new(farbe, f.text);

    e.background.base = paar(f.fenster);
    e.background.weakest = paar(f.flaeche);
    e.background.weaker = paar(f.karte);
    e.background.weak = paar(f.knopf);
    e.background.neutral = paar(f.knopf_hover);
    e.background.strong = paar(f.rand);
    e.background.stronger = paar(f.rand_betont);
    e.background.strongest = paar(f.text_gedaempft);

    e.primary.base = Pair::new(f.akzent, f.akzent_text);
    e.primary.weak = Pair::new(f.akzent_hover, f.akzent_text);
    e.primary.strong = Pair::new(f.akzent_gedrueckt, f.akzent_text);
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_fuer_alle_kombinationen() {
        for stil in Stil::ALLE {
            for hell in [Helligkeit::Hell, Helligkeit::Dunkel] {
                let d = Design::neu(stil, hell);
                let theme = d.theme();
                assert_eq!(theme.extended_palette().is_dark, hell.ist_dunkel());
            }
        }
    }

    #[test]
    fn akzent_bleibt_beim_stilwechsel() {
        let rot = Color::from_rgb8(200, 30, 30);
        let d = Design::neu(Stil::Adwaita, Helligkeit::Hell).mit_akzent(rot);
        let d2 = d.mit_stil(Stil::Breeze);
        assert_eq!(d2.farben.akzent, rot);
        assert_eq!(d2.stil, Stil::Breeze);
        assert_ne!(d2.farben.akzent, d2.ohne_akzent().farben.akzent);
    }
}
