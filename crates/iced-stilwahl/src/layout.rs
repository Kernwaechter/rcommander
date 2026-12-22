//! Layout-Bausteine, die sich nicht nur in Farben, sondern in der *Struktur*
//! zwischen den Stilen unterscheiden.
//!
//! | Baustein                     | Fluent                | Adwaita              | Breeze                    |
//! |------------------------------|-----------------------|----------------------|---------------------------|
//! | [`Design::kopfleiste`]       | Titel links           | Titel mittig         | Titel links               |
//! | [`Design::gruppe`]           | Karte, Zeilen getrennt| Karte, Zeilen getrennt| Überschrift + Linie, frei |
//! | [`Design::formzeile`]        | Name links, Feld rechts | wie Fluent         | Name rechtsbündig, Feld daneben |
//! | [`Design::dialog_knoepfe`]   | OK links, gleich breit| Abbrechen links, gleich breit | OK links, rechtsbündig |

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    Button, Column, Text, button, column, container, row, rule, scrollable, space, text,
};
use iced::{Element, Length};

use crate::design::Design;
use crate::metriken::{DialogKnoepfe, GruppenDarstellung};
use crate::widgets::{FlaecheArt, KnopfArt, TextArt};

impl Design {
    // -----------------------------------------------------------------
    // Text
    // -----------------------------------------------------------------

    /// Seitentitel (groß, fett).
    pub fn titel<'a>(&self, inhalt: impl text::IntoFragment<'a>) -> Text<'a> {
        text(uebersetze(inhalt.into_fragment()))
            .size(self.metriken.schrift_titel)
            .font(self.schrift_fett())
            .style(self.text_stil(TextArt::Normal))
    }

    /// Zwischenüberschrift (mittelgroß, fett).
    pub fn ueberschrift<'a>(&self, inhalt: impl text::IntoFragment<'a>) -> Text<'a> {
        text(uebersetze(inhalt.into_fragment()))
            .size(self.metriken.schrift_ueberschrift)
            .font(self.schrift_fett())
            .style(self.text_stil(TextArt::Normal))
    }

    /// Normaler Text in der Systemschrift.
    pub fn text<'a>(&self, inhalt: impl text::IntoFragment<'a>) -> Text<'a> {
        text(uebersetze(inhalt.into_fragment()))
            .size(self.metriken.schrift_normal)
            .font(self.schrift())
            .style(self.text_stil(TextArt::Normal))
    }

    /// Wie [`Design::ueberschrift`], aber nie übersetzt (für Nutzerdaten wie Dateinamen).
    pub fn ueberschrift_roh<'a>(&self, inhalt: impl text::IntoFragment<'a>) -> Text<'a> {
        text(inhalt).size(self.metriken.schrift_ueberschrift).font(self.schrift_fett()).style(self.text_stil(TextArt::Normal))
    }

    /// Wie [`Design::beschreibung`], aber nie übersetzt (für Nutzerdaten wie Dateinamen).
    pub fn beschreibung_roh<'a>(&self, inhalt: impl text::IntoFragment<'a>) -> Text<'a> {
        text(inhalt).size(self.metriken.schrift_klein).font(self.schrift()).style(self.text_stil(TextArt::Gedaempft))
    }

    /// Kleiner, gedämpfter Text für Beschreibungen und Hilfen.
    pub fn beschreibung<'a>(&self, inhalt: impl text::IntoFragment<'a>) -> Text<'a> {
        text(uebersetze(inhalt.into_fragment()))
            .size(self.metriken.schrift_klein)
            .font(self.schrift())
            .style(self.text_stil(TextArt::Gedaempft))
    }

    // -----------------------------------------------------------------
    // Knöpfe
    // -----------------------------------------------------------------

    /// Knopf mit Beschriftung, Innenabstand und Style des Stils.
    ///
    /// Mit `.on_press(…)` aktivieren. Für andere Inhalte (Symbole) einfach
    /// `button(…).padding(d.metriken.knopf_padding).style(d.knopf_stil(…))`
    /// verwenden.
    pub fn knopf<'a, M: Clone + 'a>(&self, beschriftung: &'a str, art: KnopfArt) -> Button<'a, M> {
        // Das Label bekommt bewusst keinen eigenen Textstil: Die Textfarbe
        // kommt vom Knopf-Style (weiß auf Akzent, sonst Normaltext).
        button(
            text(uebersetze(beschriftung))
                .size(self.metriken.schrift_normal)
                .font(self.schrift()),
        )
            .padding(self.metriken.knopf_padding)
            .style(self.knopf_stil(art))
    }

    // -----------------------------------------------------------------
    // Flächen und Seiten
    // -----------------------------------------------------------------

    /// Fensterfüllende Seite mit Stil-Hintergrund und Seitenrand.
    pub fn seite<'a, M: 'a>(&self, inhalt: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(inhalt)
            .padding(self.metriken.seitenrand)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(self.flaeche_stil(FlaecheArt::Fenster))
            .into()
    }

    /// Scrollbarer Seiteninhalt mit dem Scroll-Style des Stils.
    pub fn scrollbereich<'a, M: 'a>(&self, inhalt: impl Into<Element<'a, M>>) -> Element<'a, M> {
        scrollable(inhalt)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(self.scroll_stil())
            .into()
    }

    /// Karte: erhöhte Fläche mit Rand und Rundung des Stils.
    pub fn karte<'a, M: 'a>(&self, inhalt: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(inhalt)
            .width(Length::Fill)
            .style(self.flaeche_stil(FlaecheArt::Karte))
            .into()
    }

    /// Horizontale Trennlinie im Stil der Rahmenfarbe.
    pub fn trennlinie<'a, M: 'a>(&self) -> Element<'a, M> {
        rule::horizontal(1).style(self.linie_stil()).into()
    }

    /// Kopfleiste mit Titel, Elementen links und rechts, darunter eine
    /// Trennlinie.
    ///
    /// Bei Adwaita steht der Titel exakt in der Mitte (links und rechts
    /// bekommen gleich viel Platz), bei Fluent und Breeze links neben den
    /// Elementen der linken Seite.
    pub fn kopfleiste<'a, M: 'a>(
        &self,
        titel: &'a str,
        links: impl Into<Element<'a, M>>,
        rechts: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        let m = &self.metriken;
        let titel = text(titel)
            .size(m.schrift_normal)
            .font(self.schrift_fett())
            .style(self.text_stil(TextArt::Normal));

        let zeile: Element<'a, M> = if m.titel_zentriert {
            row![
                container(links.into())
                    .width(Length::Fill)
                    .align_x(Horizontal::Left),
                titel,
                container(rechts.into())
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
            ]
            .align_y(Vertical::Center)
            .into()
        } else {
            row![links.into(), titel, space::horizontal(), rechts.into()]
                .spacing(m.abstand)
                .align_y(Vertical::Center)
                .into()
        };

        column![
            container(zeile)
                .padding([0.0, m.abstand])
                .height(Length::Fixed(m.kopfleiste_hoehe))
                .width(Length::Fill)
                .align_y(Vertical::Center)
                .style(self.flaeche_stil(FlaecheArt::Kopfleiste)),
            self.trennlinie(),
        ]
        .into()
    }

    // -----------------------------------------------------------------
    // Gruppen und Formulare
    // -----------------------------------------------------------------

    /// Gruppe von Zeilen unter einer Überschrift, optional mit Beschreibung.
    ///
    /// Fluent und Adwaita setzen die Zeilen in eine Karte, getrennt durch
    /// Linien. Breeze zeigt die Überschrift mit Linie darunter und lässt die
    /// Zeilen frei auf dem Fenster stehen.
    pub fn gruppe<'a, M: 'a>(
        &self,
        titel: &'a str,
        beschreibung: Option<&'a str>,
        zeilen: Vec<Element<'a, M>>,
    ) -> Element<'a, M> {
        let m = &self.metriken;

        let mut kopf: Column<'a, M> = column![
            text(titel)
                .size(if m.gruppen == GruppenDarstellung::Karte {
                    m.schrift_normal + 1.0
                } else {
                    m.schrift_normal
                })
                .font(self.schrift_fett())
                .style(self.text_stil(TextArt::Normal))
        ]
        .spacing(m.abstand_klein / 2.0);
        if let Some(beschreibung) = beschreibung {
            kopf = kopf.push(self.beschreibung(beschreibung));
        }

        match m.gruppen {
            GruppenDarstellung::Karte => {
                let mut inhalt: Column<'a, M> = column![];
                let anzahl = zeilen.len();
                for (i, zeile) in zeilen.into_iter().enumerate() {
                    inhalt = inhalt.push(
                        container(zeile)
                            .padding(m.zeile_padding)
                            .width(Length::Fill),
                    );
                    if i + 1 < anzahl {
                        inhalt = inhalt.push(self.trennlinie());
                    }
                }
                column![kopf, self.karte(inhalt)]
                    .spacing(m.abstand)
                    .width(Length::Fill)
                    .into()
            }
            GruppenDarstellung::Linie => {
                let inhalt = Column::with_children(
                    zeilen
                        .into_iter()
                        .map(|zeile| container(zeile).padding(m.zeile_padding).into()),
                )
                .spacing(m.abstand_klein);
                column![kopf, self.trennlinie(), inhalt]
                    .spacing(m.abstand)
                    .width(Length::Fill)
                    .into()
            }
        }
    }

    /// Formularzeile: Beschriftung und Steuerelement.
    ///
    /// Fluent und Adwaita: Beschriftung links (optional mit Beschreibung
    /// darunter), Steuerelement am rechten Rand. Breeze: Beschriftung
    /// rechtsbündig in fester Spalte, Steuerelement links daneben.
    pub fn formzeile<'a, M: 'a>(
        &self,
        beschriftung: &'a str,
        beschreibung: Option<&'a str>,
        steuerelement: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        let m = &self.metriken;
        if m.formular_beschriftung_rechts {
            // Oberkante der Beschriftung auf die Textzeile eines einzeiligen
            // Felds ausrichten; bei mehrzeiligen Feldern bleibt sie oben.
            let name = container(self.text(beschriftung))
                .padding(iced::Padding::ZERO.top(m.eingabe_padding.top))
                .width(Length::Fixed(m.formular_beschriftung_breite))
                .align_x(Horizontal::Right);
            let mut rechts: Column<'a, M> = column![steuerelement.into()].spacing(m.abstand_klein);
            if let Some(beschreibung) = beschreibung {
                rechts = rechts.push(self.beschreibung(beschreibung));
            }
            row![name, rechts]
                .spacing(m.abstand)
                .align_y(Vertical::Top)
                .into()
        } else {
            let mut links: Column<'a, M> = column![self.text(beschriftung)].spacing(2.0);
            if let Some(beschreibung) = beschreibung {
                links = links.push(self.beschreibung(beschreibung));
            }
            row![
                container(links).width(Length::Fill),
                steuerelement.into()
            ]
            .spacing(m.abstand)
            .align_y(Vertical::Center)
            .into()
        }
    }

    // -----------------------------------------------------------------
    // Dialoge
    // -----------------------------------------------------------------

    /// Knopfleiste eines Dialogs in der Reihenfolge und Breite des Stils.
    ///
    /// `bestaetigen` und `abbrechen` sind fertige Knöpfe (etwa mit
    /// [`Design::knopf`]); die Methode setzt nur Reihenfolge, Breite und
    /// Abstände. Bei Adwaita und Fluent füllen beide Knöpfe die Breite zu
    /// gleichen Teilen, bei Breeze sitzen sie rechtsbündig.
    pub fn dialog_knoepfe<'a, M: 'a>(
        &self,
        abbrechen: impl Into<Element<'a, M>>,
        bestaetigen: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        let m = &self.metriken;
        let gleich = |inhalt: Element<'a, M>| -> Element<'a, M> {
            container(inhalt)
                .width(Length::FillPortion(1))
                .align_x(Horizontal::Center)
                .into()
        };
        let abbrechen = abbrechen.into();
        let bestaetigen = bestaetigen.into();
        match m.dialog_knoepfe {
            DialogKnoepfe::AbbrechenLinksGleichBreit => row![gleich(abbrechen), gleich(bestaetigen)]
                .spacing(m.abstand)
                .into(),
            DialogKnoepfe::BestaetigenLinksGleichBreit => row![gleich(bestaetigen), gleich(abbrechen)]
                .spacing(m.abstand)
                .into(),
            DialogKnoepfe::RechtsbuendigBestaetigenLinks => {
                row![space::horizontal(), bestaetigen, abbrechen]
                    .spacing(m.abstand)
                    .into()
            }
        }
    }
}

// ---------------------------------------------------------------------
// Übersetzungs-Haken
// ---------------------------------------------------------------------

static UEBERSETZER: std::sync::OnceLock<fn(&str) -> Option<String>> = std::sync::OnceLock::new();

/// Registriert eine Übersetzungsfunktion für alle Texte, die diese Crate
/// anzeigt (`ueberschrift`, `text`, `beschreibung`, `knopf`). Sie liefert
/// `None`, wenn der Text unverändert bleiben soll.
pub fn set_uebersetzer(f: fn(&str) -> Option<String>) {
    let _ = UEBERSETZER.set(f);
}

fn uebersetze<'a>(s: impl text::IntoFragment<'a>) -> std::borrow::Cow<'a, str> {
    let frag = s.into_fragment();
    match UEBERSETZER.get().and_then(|f| f(&frag)) {
        Some(neu) => std::borrow::Cow::Owned(neu),
        None => frag,
    }
}
