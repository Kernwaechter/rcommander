//! Demo: alle Widgets im gewählten Stil, mit Umschalter für Stil, hell/dunkel
//! und Akzentfarbe.
//!
//! Start (reine Wayland-Sitzung, Stil und Helligkeit automatisch erkannt):
//!
//! ```text
//! cargo run --example demo
//! ```
//!
//! Stil und Helligkeit von außen erzwingen:
//!
//! ```text
//! ICED_STILWAHL=breeze ICED_STILWAHL_HELLIGKEIT=dunkel cargo run --example demo
//! ```

// Die Typen sind `pub`, damit der Schnappschuss-Test die Demo einbinden kann.
#![allow(missing_docs, unreachable_pub)]

use iced::widget::{
    checkbox, column, container, pick_list, progress_bar, radio, row, slider, text_editor,
    text_input, toggler,
};
use iced::{Color, Element, Length, Subscription, Theme, system, theme};

use iced_stilwahl::{Design, FlaecheArt, Helligkeit, KnopfArt, Stil};

fn main() -> iced::Result {
    iced::application(Demo::neu, Demo::update, Demo::view)
        .title("iced-stilwahl Demo")
        .theme(Demo::theme)
        .subscription(Demo::subscription)
        // Die Systemschrift gilt für alle Widgets ohne eigene Schriftangabe.
        .default_font(Design::automatisch().schrift())
        .window_size((900.0, 1000.0))
        .run()
}

/// Auswahl für die Radiobuttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lieferart {
    Abholung,
    Post,
    Kurier,
}

/// Zustand der Demo.
pub struct Demo {
    /// Das aktive Design; wird bei jeder Umschaltung neu aufgebaut.
    pub design: Design,
    name: String,
    merken: bool,
    lieferart: Lieferart,
    benachrichtigungen: bool,
    lautstaerke: f32,
    frucht: Option<&'static str>,
    notiz: text_editor::Content,
}

#[derive(Debug, Clone)]
pub enum Nachricht {
    StilGewaehlt(Stil),
    Dunkel(bool),
    Akzent(Option<Color>),
    SystemThema(theme::Mode),
    Name(String),
    Merken(bool),
    Lieferart(Lieferart),
    Benachrichtigungen(bool),
    Lautstaerke(f32),
    Frucht(&'static str),
    Notiz(text_editor::Action),
    Nichts,
}

const FRUECHTE: [&str; 4] = ["Apfel", "Birne", "Kirsche", "Pflaume"];

impl Demo {
    pub fn neu() -> Self {
        Self {
            design: Design::automatisch(),
            name: String::new(),
            merken: true,
            lieferart: Lieferart::Post,
            benachrichtigungen: true,
            lautstaerke: 40.0,
            frucht: Some("Kirsche"),
            notiz: text_editor::Content::with_text("Mehrzeiliger Text.\nZweite Zeile."),
        }
    }

    fn update(&mut self, nachricht: Nachricht) {
        match nachricht {
            Nachricht::StilGewaehlt(stil) => self.design = self.design.mit_stil(stil),
            Nachricht::Dunkel(dunkel) => {
                let h = if dunkel { Helligkeit::Dunkel } else { Helligkeit::Hell };
                self.design = self.design.mit_helligkeit(h);
            }
            Nachricht::Akzent(Some(farbe)) => self.design = self.design.mit_akzent(farbe),
            Nachricht::Akzent(None) => self.design = self.design.ohne_akzent(),
            // Das System meldet Wechsel zwischen hell und dunkel von selbst.
            Nachricht::SystemThema(modus) => match modus {
                theme::Mode::Dark => self.design = self.design.mit_helligkeit(Helligkeit::Dunkel),
                theme::Mode::Light => self.design = self.design.mit_helligkeit(Helligkeit::Hell),
                theme::Mode::None => {}
            },
            Nachricht::Name(name) => self.name = name,
            Nachricht::Merken(an) => self.merken = an,
            Nachricht::Lieferart(art) => self.lieferart = art,
            Nachricht::Benachrichtigungen(an) => self.benachrichtigungen = an,
            Nachricht::Lautstaerke(wert) => self.lautstaerke = wert,
            Nachricht::Frucht(frucht) => self.frucht = Some(frucht),
            Nachricht::Notiz(aktion) => self.notiz.perform(aktion),
            Nachricht::Nichts => {}
        }
    }

    fn theme(&self) -> Theme {
        self.design.theme()
    }

    fn subscription(&self) -> Subscription<Nachricht> {
        system::theme_changes().map(Nachricht::SystemThema)
    }

    pub fn view(&self) -> Element<'_, Nachricht> {
        let d = self.design;
        let m = d.metriken;
        let gross = m.schrift_normal + 4.0;

        let kopf = d.kopfleiste(
            "iced-stilwahl",
            d.knopf("Zurück", KnopfArt::Flach).on_press(Nachricht::Nichts),
            d.knopf("Menü", KnopfArt::Flach).on_press(Nachricht::Nichts),
        );

        // --- Darstellung ---------------------------------------------------
        let stil_liste = pick_list(Stil::ALLE, Some(d.stil), Nachricht::StilGewaehlt)
            .padding(m.knopf_padding)
            .text_size(m.schrift_normal)
            .font(d.schrift())
            .style(d.auswahl_stil())
            .menu_style(d.menue_stil());

        let dunkel = toggler(d.helligkeit.ist_dunkel())
            .on_toggle(Nachricht::Dunkel)
            .style(d.schalter_stil());

        let akzente = row![
            d.knopf("Stil", KnopfArt::Standard).on_press(Nachricht::Akzent(None)),
            d.knopf("Orange", KnopfArt::Standard)
                .on_press(Nachricht::Akzent(Some(Color::from_rgb8(0xe9, 0x6d, 0x00)))),
            d.knopf("Violett", KnopfArt::Standard)
                .on_press(Nachricht::Akzent(Some(Color::from_rgb8(0x91, 0x41, 0xac)))),
        ]
        .spacing(m.abstand_klein);

        let darstellung = d.gruppe(
            "Darstellung",
            Some("Stil, Helligkeit und Akzent lassen sich zur Laufzeit umschalten."),
            vec![
                d.formzeile("Stil", None, stil_liste),
                d.formzeile("Dunkles Farbschema", None, dunkel),
                d.formzeile("Akzentfarbe", None, akzente),
            ],
        );

        // --- Knöpfe --------------------------------------------------------
        let knoepfe = row![
            d.knopf("Primär", KnopfArt::Primaer).on_press(Nachricht::Nichts),
            d.knopf("Standard", KnopfArt::Standard).on_press(Nachricht::Nichts),
            d.knopf("Flach", KnopfArt::Flach).on_press(Nachricht::Nichts),
            d.knopf("Löschen", KnopfArt::Gefaehrlich).on_press(Nachricht::Nichts),
            d.knopf("Gesperrt", KnopfArt::Standard),
        ]
        .spacing(m.abstand)
        .wrap();
        let knopf_gruppe = d.gruppe("Knöpfe", None, vec![knoepfe.into()]);

        // --- Eingaben ------------------------------------------------------
        let name = text_input("Dein Name", &self.name)
            .on_input(Nachricht::Name)
            .padding(m.eingabe_padding)
            .size(m.schrift_normal)
            .font(d.schrift())
            .style(d.eingabe_stil())
            .width(Length::Fixed(260.0));

        let notiz = text_editor(&self.notiz)
            .on_action(Nachricht::Notiz)
            .padding(m.eingabe_padding)
            .size(m.schrift_normal)
            .font(d.schrift())
            .style(d.editor_stil())
            .height(90.0)
            .width(260.0);

        let eingaben = d.gruppe(
            "Eingaben",
            None,
            vec![
                d.formzeile("Name", Some("Erscheint auf dem Beleg"), name),
                d.formzeile("Notiz", None, notiz),
            ],
        );

        // --- Auswahl -------------------------------------------------------
        let merken = checkbox(self.merken)
            .label("Eingaben merken")
            .on_toggle(Nachricht::Merken)
            .size(gross)
            .text_size(m.schrift_normal)
            .font(d.schrift())
            .style(d.checkbox_stil());

        // Ein Radiobutton nach dem Muster des Stils; die drei Aufrufe
        // unterscheiden sich nur in Beschriftung und Wert.
        let radio_knopf = |beschriftung: &'static str, art: Lieferart| {
            radio(beschriftung, art, Some(self.lieferart), Nachricht::Lieferart)
                .size(gross)
                .text_size(m.schrift_normal)
                .font(d.schrift())
                .style(d.radio_stil())
        };
        let lieferung = row![
            radio_knopf("Abholung", Lieferart::Abholung),
            radio_knopf("Post", Lieferart::Post),
            radio_knopf("Kurier", Lieferart::Kurier),
        ]
        .spacing(m.abstand_gross);

        let benachrichtigung = toggler(self.benachrichtigungen)
            .on_toggle(Nachricht::Benachrichtigungen)
            .style(d.schalter_stil());

        let frucht = pick_list(FRUECHTE, self.frucht, Nachricht::Frucht)
            .padding(m.knopf_padding)
            .text_size(m.schrift_normal)
            .font(d.schrift())
            .style(d.auswahl_stil())
            .menu_style(d.menue_stil());

        let regler = column![
            slider(0.0..=100.0, self.lautstaerke, Nachricht::Lautstaerke).style(d.slider_stil()),
            progress_bar(0.0..=100.0, self.lautstaerke)
                .girth(m.fortschritt_dicke)
                .style(d.fortschritt_stil()),
        ]
        .spacing(m.abstand)
        .width(Length::Fixed(260.0));

        let auswahl = d.gruppe(
            "Auswahl",
            None,
            vec![
                merken.into(),
                lieferung.into(),
                d.formzeile("Benachrichtigungen", None, benachrichtigung),
                d.formzeile("Lieblingsobst", None, frucht),
                d.formzeile("Lautstärke", None, regler),
            ],
        );

        // --- Dialog --------------------------------------------------------
        let dialog = d.karte(
            container(
                column![
                    d.ueberschrift("Änderungen speichern?"),
                    d.beschreibung("Nicht gespeicherte Änderungen gehen sonst verloren."),
                    d.dialog_knoepfe(
                        d.knopf("Abbrechen", KnopfArt::Standard).on_press(Nachricht::Nichts),
                        d.knopf("Speichern", KnopfArt::Primaer).on_press(Nachricht::Nichts),
                    ),
                ]
                .spacing(m.abstand),
            )
            .padding(m.seitenrand),
        );

        let seite = column![
            d.titel("Widget-Galerie"),
            darstellung,
            knopf_gruppe,
            eingaben,
            auswahl,
            dialog,
        ]
        .spacing(m.abstand_gross)
        .max_width(760);

        let inhalt = column![
            kopf,
            d.scrollbereich(
                container(seite)
                    .padding(m.seitenrand)
                    .center_x(Length::Fill),
            ),
        ];

        container(inhalt)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(d.flaeche_stil(FlaecheArt::Fenster))
            .into()
    }
}
