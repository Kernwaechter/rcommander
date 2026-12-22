//! Style-Funktionen für die iced-Widgets.
//!
//! Jede Methode auf [`Design`] liefert eine Closure, die direkt in `.style(…)`
//! des jeweiligen Widgets passt, zum Beispiel:
//!
//! ```ignore
//! button("OK").style(d.knopf_stil(KnopfArt::Primaer))
//! text_input("Name", &self.name).style(d.eingabe_stil())
//! checkbox("Merken", self.merken).style(d.checkbox_stil())
//! ```
//!
//! Die Closures kopieren das (kleine, `Copy`-fähige) [`Design`] in sich hinein.
//! Sie sind deshalb `'static` und selbst `Copy`, lassen sich also mehrfach
//! verwenden. Das `&Theme`, das iced mitgibt, wird ignoriert: Die Farben
//! kommen aus dem Design, nicht aus dem Theme.

use iced::border::Radius;
use iced::overlay::menu;
use iced::widget::{
    button, checkbox, container, pick_list, progress_bar, radio, rule, scrollable, slider, text,
    text_editor, text_input, toggler,
};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

use crate::design::Design;
use crate::erkennung::Stil;
use crate::farben::{kontrast, mische, mit_alpha};

/// Art eines Knopfs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnopfArt {
    /// Hauptaktion, mit Akzentfarbe gefüllt (Adwaita „suggested-action“).
    Primaer,
    /// Normaler Knopf.
    Standard,
    /// Flach, ohne Hintergrund, bis der Mauszeiger darüber steht
    /// (Werkzeugleisten, Kopfleiste).
    Flach,
    /// Gefährliche Aktion, rot gefüllt (Adwaita „destructive-action“).
    Gefaehrlich,
}

/// Art einer Fläche (für [`Design::flaeche_stil`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlaecheArt {
    /// Fensterhintergrund.
    Fenster,
    /// Inhaltsfläche (Listen, Textbereiche).
    Flaeche,
    /// Erhöhte Karte mit Rand und Rundung.
    Karte,
    /// Kopf- oder Werkzeugleiste.
    Kopfleiste,
    /// Seitenleiste.
    Seitenleiste,
    /// Hinweisfeld in Akzentfarbe (Banner).
    Hinweis,
}

/// Art eines Textes (für [`Design::text_stil`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextArt {
    /// Normale Textfarbe.
    Normal,
    /// Gedämpft: Beschreibungen, Platzhalter.
    Gedaempft,
    /// Akzentfarbe, z. B. für Links.
    Akzent,
    /// Erfolg.
    Erfolg,
    /// Warnung.
    Warnung,
    /// Fehler.
    Gefahr,
}

/// Dimmt eine Farbe für deaktivierte Steuerelemente (alle drei Systeme
/// zeigen Deaktiviertes etwa halb deckend).
fn gedimmt(farbe: Color) -> Color {
    mit_alpha(farbe, farbe.a * 0.45)
}

/// Mindestkontrast zwischen Balken und Spur eines Fortschrittsbalkens.
const MIN_BALKEN_KONTRAST: f32 = 1.8;

fn rahmen(farbe: Color, breite: f32, radius: f32) -> Border {
    Border {
        color: farbe,
        width: breite,
        radius: Radius::from(radius),
    }
}

impl Design {
    // -----------------------------------------------------------------
    // Knopf
    // -----------------------------------------------------------------

    /// Style für `button(…).style(…)`.
    pub fn knopf_stil(
        self,
        art: KnopfArt,
    ) -> impl Fn(&Theme, button::Status) -> button::Style + Copy + 'static {
        move |_theme, status| self.knopf_aussehen(art, status)
    }

    /// Wie [`Design::knopf_stil`], aber direkt als Wert; praktisch für
    /// eigene Styles, die einen Knopf nur leicht abwandeln.
    pub fn knopf_aussehen(&self, art: KnopfArt, status: button::Status) -> button::Style {
        let f = &self.farben;
        let m = &self.metriken;
        let hover = matches!(status, button::Status::Hovered);
        let gedrueckt = matches!(status, button::Status::Pressed);
        let aus = matches!(status, button::Status::Disabled);

        let gefuellt = |normal: Color, ueber: Color, unten: Color| {
            Some(if gedrueckt {
                unten
            } else if hover {
                ueber
            } else {
                normal
            })
        };

        let (hintergrund, text, rand_farbe, rand_breite) = match art {
            KnopfArt::Primaer => (
                gefuellt(f.akzent, f.akzent_hover, f.akzent_gedrueckt),
                f.akzent_text,
                Color::TRANSPARENT,
                0.0,
            ),
            KnopfArt::Gefaehrlich => {
                let weiss = Color::WHITE;
                (
                    gefuellt(
                        f.gefahr,
                        mische(f.gefahr, weiss, 0.10),
                        mische(f.gefahr, Color::BLACK, 0.12),
                    ),
                    weiss,
                    Color::TRANSPARENT,
                    0.0,
                )
            }
            KnopfArt::Standard => {
                let rand = if hover && m.hover_rand_akzent {
                    mische(f.knopf_rand, f.akzent, 0.6)
                } else if gedrueckt && m.hover_rand_akzent {
                    f.akzent
                } else {
                    f.knopf_rand
                };
                (
                    gefuellt(f.knopf, f.knopf_hover, f.knopf_gedrueckt),
                    f.text,
                    rand,
                    m.knopf_rand_breite,
                )
            }
            KnopfArt::Flach => (
                if gedrueckt {
                    Some(f.knopf_gedrueckt)
                } else if hover {
                    Some(f.knopf_hover)
                } else {
                    None
                },
                f.text,
                Color::TRANSPARENT,
                0.0,
            ),
        };

        let (hintergrund, text, rand_farbe) = if aus {
            (hintergrund.map(gedimmt), gedimmt(text), gedimmt(rand_farbe))
        } else {
            (hintergrund, text, rand_farbe)
        };

        button::Style {
            background: hintergrund.map(Background::Color),
            text_color: text,
            border: rahmen(rand_farbe, rand_breite, m.radius),
            shadow: Shadow::default(),
            snap: true,
        }
    }

    // -----------------------------------------------------------------
    // Container
    // -----------------------------------------------------------------

    /// Style für `container(…).style(…)`.
    pub fn flaeche_stil(
        self,
        art: FlaecheArt,
    ) -> impl Fn(&Theme) -> container::Style + Copy + 'static {
        move |_theme| self.flaeche_aussehen(art)
    }

    /// Wie [`Design::flaeche_stil`], aber direkt als Wert.
    pub fn flaeche_aussehen(&self, art: FlaecheArt) -> container::Style {
        let f = &self.farben;
        let m = &self.metriken;
        let eben = |farbe: Color| container::Style {
            text_color: Some(f.text),
            background: Some(Background::Color(farbe)),
            border: Border::default(),
            shadow: Shadow::default(),
            snap: true,
        };
        match art {
            FlaecheArt::Fenster => eben(f.fenster),
            FlaecheArt::Flaeche => eben(f.flaeche),
            FlaecheArt::Kopfleiste => eben(f.kopfleiste),
            FlaecheArt::Seitenleiste => eben(f.seitenleiste),
            FlaecheArt::Karte => container::Style {
                border: rahmen(f.rand, 1.0, m.radius_karte),
                // Adwaita-Karten heben sich zusätzlich mit einem weichen
                // Schatten ab; Fluent und Breeze kommen mit dem Rand aus.
                shadow: if self.stil == Stil::Adwaita {
                    Shadow {
                        color: f.schatten,
                        offset: Vector::new(0.0, 1.0),
                        blur_radius: 3.0,
                    }
                } else {
                    Shadow::default()
                },
                ..eben(f.karte)
            },
            FlaecheArt::Hinweis => container::Style {
                border: rahmen(mit_alpha(f.akzent, 0.5), 1.0, m.radius),
                ..eben(mische(f.fenster, f.akzent, 0.15))
            },
        }
    }

    // -----------------------------------------------------------------
    // Text
    // -----------------------------------------------------------------

    /// Style für `text(…).style(…)`.
    pub fn text_stil(self, art: TextArt) -> impl Fn(&Theme) -> text::Style + Copy + 'static {
        move |_theme| {
            let f = &self.farben;
            text::Style {
                color: Some(match art {
                    TextArt::Normal => f.text,
                    TextArt::Gedaempft => f.text_gedaempft,
                    TextArt::Akzent => f.akzent,
                    TextArt::Erfolg => f.erfolg,
                    TextArt::Warnung => f.warnung,
                    TextArt::Gefahr => f.gefahr,
                }),
            }
        }
    }

    // -----------------------------------------------------------------
    // Eingabefelder
    // -----------------------------------------------------------------

    /// Rahmen und Hintergrund, die Eingabefeld und Texteditor teilen.
    fn eingabe_grund(&self, zustand: EingabeZustand) -> (Background, Border) {
        let f = &self.farben;
        let m = &self.metriken;
        // Adwaita zeichnet den Rahmen nur bei Fokus; sonst ist er transparent.
        let ruhe_rand = if self.stil == Stil::Adwaita {
            Color::TRANSPARENT
        } else {
            f.eingabe_rand
        };
        let (hintergrund, rand_farbe, rand_breite) = match zustand {
            EingabeZustand::Ruhe => (f.eingabe, ruhe_rand, m.eingabe_rand_breite),
            EingabeZustand::Hover => (
                f.eingabe_hover,
                if self.stil == Stil::Adwaita {
                    Color::TRANSPARENT
                } else {
                    mische(f.eingabe_rand, f.rand_betont, 0.5)
                },
                m.eingabe_rand_breite,
            ),
            EingabeZustand::Fokus => (f.eingabe_fokus, f.akzent, m.fokus_breite),
            EingabeZustand::Aus => (
                gedimmt(f.eingabe),
                gedimmt(ruhe_rand),
                m.eingabe_rand_breite,
            ),
        };
        (
            Background::Color(hintergrund),
            rahmen(rand_farbe, rand_breite, m.radius),
        )
    }

    /// Style für `text_input(…).style(…)`.
    pub fn eingabe_stil(
        self,
    ) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let zustand = match status {
                text_input::Status::Active => EingabeZustand::Ruhe,
                text_input::Status::Hovered => EingabeZustand::Hover,
                text_input::Status::Focused { .. } => EingabeZustand::Fokus,
                text_input::Status::Disabled => EingabeZustand::Aus,
            };
            let (background, border) = self.eingabe_grund(zustand);
            let aus = zustand == EingabeZustand::Aus;
            text_input::Style {
                background,
                border,
                icon: f.text_gedaempft,
                placeholder: if aus { gedimmt(f.text_gedaempft) } else { f.text_gedaempft },
                value: if aus { gedimmt(f.text) } else { f.text },
                selection: f.auswahl,
            }
        }
    }

    /// Style für `text_editor(…).style(…)`.
    pub fn editor_stil(
        self,
    ) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let zustand = match status {
                text_editor::Status::Active => EingabeZustand::Ruhe,
                text_editor::Status::Hovered => EingabeZustand::Hover,
                text_editor::Status::Focused { .. } => EingabeZustand::Fokus,
                text_editor::Status::Disabled => EingabeZustand::Aus,
            };
            let (background, border) = self.eingabe_grund(zustand);
            let aus = zustand == EingabeZustand::Aus;
            text_editor::Style {
                background,
                border,
                placeholder: if aus { gedimmt(f.text_gedaempft) } else { f.text_gedaempft },
                value: if aus { gedimmt(f.text) } else { f.text },
                selection: f.auswahl,
            }
        }
    }

    // -----------------------------------------------------------------
    // Auswahl: Checkbox, Radiobutton, Schalter
    // -----------------------------------------------------------------

    /// Style für `checkbox(…).style(…)`.
    pub fn checkbox_stil(
        self,
    ) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let m = &self.metriken;
            let (an, hover, aus) = match status {
                checkbox::Status::Active { is_checked } => (is_checked, false, false),
                checkbox::Status::Hovered { is_checked } => (is_checked, true, false),
                checkbox::Status::Disabled { is_checked } => (is_checked, false, true),
            };

            // Drei Stile, drei Auffassungen von „angekreuzt“:
            // Fluent und Adwaita füllen mit Akzent, Breeze zeichnet nur
            // Rand und Haken in Akzentfarbe.
            let (hintergrund, haken, rand_farbe, rand_breite) = match (self.stil, an) {
                (Stil::Breeze, true) => (f.flaeche, f.akzent, f.akzent, 1.0),
                (Stil::Breeze, false) => (
                    f.flaeche,
                    f.akzent,
                    if hover { f.akzent } else { f.rand_betont },
                    1.0,
                ),
                (Stil::Adwaita, true) => (
                    if hover { f.akzent_hover } else { f.akzent },
                    f.akzent_text,
                    Color::TRANSPARENT,
                    0.0,
                ),
                (Stil::Adwaita, false) => (
                    if hover { f.knopf_gedrueckt } else { f.knopf_hover },
                    f.akzent_text,
                    Color::TRANSPARENT,
                    0.0,
                ),
                (Stil::Fluent, true) => (
                    if hover { f.akzent_hover } else { f.akzent },
                    f.akzent_text,
                    f.akzent,
                    1.0,
                ),
                (Stil::Fluent, false) => (
                    if hover { f.knopf_hover } else { f.eingabe },
                    f.akzent_text,
                    f.rand_betont,
                    1.0,
                ),
            };
            let dimm = |c: Color| if aus { gedimmt(c) } else { c };
            checkbox::Style {
                background: Background::Color(dimm(hintergrund)),
                icon_color: dimm(haken),
                border: rahmen(dimm(rand_farbe), rand_breite, m.radius_klein),
                text_color: Some(dimm(f.text)),
            }
        }
    }

    /// Style für `radio(…).style(…)`.
    pub fn radio_stil(self) -> impl Fn(&Theme, radio::Status) -> radio::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let (gewaehlt, hover) = match status {
                radio::Status::Active { is_selected } => (is_selected, false),
                radio::Status::Hovered { is_selected } => (is_selected, true),
            };
            let (hintergrund, punkt, rand_farbe, rand_breite) = match (self.stil, gewaehlt) {
                // Breeze: heller Kreis, Punkt in Akzentfarbe.
                (Stil::Breeze, true) => (f.flaeche, f.akzent, f.akzent, 1.0),
                (Stil::Breeze, false) => (
                    f.flaeche,
                    f.akzent,
                    if hover { f.akzent } else { f.rand_betont },
                    1.0,
                ),
                // Adwaita und Fluent: gewählt = Akzentkreis mit hellem Punkt.
                (_, true) => (
                    if hover { f.akzent_hover } else { f.akzent },
                    f.akzent_text,
                    f.akzent,
                    1.0,
                ),
                (Stil::Adwaita, false) => (
                    if hover { f.knopf_gedrueckt } else { f.knopf_hover },
                    f.akzent_text,
                    Color::TRANSPARENT,
                    0.0,
                ),
                (Stil::Fluent, false) => (
                    if hover { f.knopf_hover } else { f.eingabe },
                    f.akzent_text,
                    f.rand_betont,
                    1.0,
                ),
            };
            radio::Style {
                background: Background::Color(hintergrund),
                dot_color: punkt,
                border_width: rand_breite,
                border_color: rand_farbe,
                text_color: Some(f.text),
            }
        }
    }

    /// Style für `toggler(…).style(…)`.
    pub fn schalter_stil(
        self,
    ) -> impl Fn(&Theme, toggler::Status) -> toggler::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let (an, hover, aus) = match status {
                toggler::Status::Active { is_toggled } => (is_toggled, false, false),
                toggler::Status::Hovered { is_toggled } => (is_toggled, true, false),
                toggler::Status::Disabled { is_toggled } => (is_toggled, false, true),
            };
            let dimm = |c: Color| if aus { gedimmt(c) } else { c };

            let (spur, spur_rand, spur_rand_breite, knopf, knopf_rand, padding) =
                match (self.stil, an) {
                    // Fluent: ein = Akzentspur, aus = Umriss mit kleinem Knopf.
                    (Stil::Fluent, true) => (
                        if hover { f.akzent_hover } else { f.akzent },
                        f.akzent,
                        1.0,
                        f.akzent_text,
                        Color::TRANSPARENT,
                        0.25,
                    ),
                    (Stil::Fluent, false) => (
                        if hover { f.knopf_hover } else { f.eingabe },
                        f.rand_betont,
                        1.0,
                        f.text_gedaempft,
                        Color::TRANSPARENT,
                        0.25,
                    ),
                    // Adwaita: großer weißer Knopf, graue oder Akzentspur.
                    (Stil::Adwaita, true) => (
                        if hover { f.akzent_hover } else { f.akzent },
                        Color::TRANSPARENT,
                        0.0,
                        Color::WHITE,
                        Color::TRANSPARENT,
                        0.12,
                    ),
                    (Stil::Adwaita, false) => (
                        if hover { f.knopf_gedrueckt } else { f.knopf_hover },
                        Color::TRANSPARENT,
                        0.0,
                        Color::WHITE,
                        Color::TRANSPARENT,
                        0.12,
                    ),
                    // Breeze: Spur grau bzw. Akzent, heller Knopf mit Rand.
                    (Stil::Breeze, true) => (
                        if hover { f.akzent_hover } else { f.akzent },
                        f.akzent,
                        1.0,
                        f.flaeche,
                        f.akzent,
                        0.15,
                    ),
                    (Stil::Breeze, false) => (
                        if hover { f.knopf_hover } else { f.knopf },
                        f.rand_betont,
                        1.0,
                        f.flaeche,
                        f.rand_betont,
                        0.15,
                    ),
                };

            toggler::Style {
                background: Background::Color(dimm(spur)),
                background_border_width: spur_rand_breite,
                background_border_color: dimm(spur_rand),
                foreground: Background::Color(dimm(knopf)),
                foreground_border_width: if knopf_rand == Color::TRANSPARENT { 0.0 } else { 1.0 },
                foreground_border_color: dimm(knopf_rand),
                text_color: Some(dimm(f.text)),
                border_radius: None,
                padding_ratio: padding,
            }
        }
    }

    // -----------------------------------------------------------------
    // Schieberegler, Fortschritt, Trennlinie
    // -----------------------------------------------------------------

    /// Style für `slider(…).style(…)`.
    pub fn slider_stil(self) -> impl Fn(&Theme, slider::Status) -> slider::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let (spur_breite, griff_radius, spur_aus) = match self.stil {
                Stil::Fluent => (4.0, 10.0, f.rand_betont),
                Stil::Adwaita => (6.0, 10.0, f.knopf_gedrueckt),
                Stil::Breeze => (4.0, 8.0, mische(f.rand, f.rand_betont, 0.4)),
            };
            let (griff, griff_rand, griff_rand_breite) = match self.stil {
                // Weißer Ring um einen Akzentkern, wie der WinUI-Daumen.
                Stil::Fluent => (f.akzent, f.knopf, 4.0),
                // Weißer Knopf mit zartem Rand.
                Stil::Adwaita => (Color::WHITE, f.rand_betont, 1.0),
                Stil::Breeze => (f.knopf, f.akzent, 1.0),
            };
            let (radius_zuschlag, griff) = match status {
                slider::Status::Active => (0.0, griff),
                slider::Status::Hovered => (1.0, griff),
                slider::Status::Dragged => (
                    if self.stil == Stil::Fluent { -1.0 } else { 1.0 },
                    griff,
                ),
            };
            slider::Style {
                rail: slider::Rail {
                    backgrounds: (Background::Color(f.akzent), Background::Color(spur_aus)),
                    width: spur_breite,
                    border: rahmen(Color::TRANSPARENT, 0.0, spur_breite / 2.0),
                },
                handle: slider::Handle {
                    shape: slider::HandleShape::Circle {
                        radius: griff_radius + radius_zuschlag,
                    },
                    background: Background::Color(griff),
                    border_width: griff_rand_breite,
                    border_color: griff_rand,
                },
            }
        }
    }

    /// Style für `progress_bar(…).style(…)`.
    pub fn fortschritt_stil(self) -> impl Fn(&Theme) -> progress_bar::Style + Copy + 'static {
        move |_theme| {
            let f = &self.farben;
            let m = &self.metriken;
            let (spur, radius) = match self.stil {
                Stil::Fluent => (f.rand_betont, m.fortschritt_dicke / 2.0),
                Stil::Adwaita => (f.knopf_gedrueckt, m.fortschritt_dicke / 2.0),
                Stil::Breeze => (mische(f.rand, f.rand_betont, 0.3), m.radius * 0.6),
            };
            // Die Spur muss sich deutlich vom Balken abheben, sonst sieht man keinen Fortschritt
            // (Beispiel: im klassischen Cyan-Look waren Spur und Akzent fast gleich). Erster Kandidat mit
            // genug Kontrast gewinnt: Stilfarbe, abgedunkelte Eingabefläche, dann Akzent stark abgedunkelt/aufgehellt.
            let kandidaten = [
                spur,
                mische(f.eingabe, f.text, 0.10),
                mische(f.akzent, Color::BLACK, 0.75),
                mische(f.akzent, Color::WHITE, 0.75),
            ];
            let gewaehlt = kandidaten.iter().position(|c| kontrast(*c, f.akzent) >= MIN_BALKEN_KONTRAST).unwrap_or(2);
            let spur = kandidaten[gewaehlt];
            // Nur ersetzte Spuren bekommen einen feinen Rand, damit sie auch auf ähnlichem Untergrund sichtbar bleiben.
            let rand = if gewaehlt == 0 { Color::TRANSPARENT } else { f.rand };
            progress_bar::Style {
                background: Background::Color(spur),
                bar: Background::Color(f.akzent),
                border: rahmen(rand, if rand.a > 0.0 { 1.0 } else { 0.0 }, radius),
            }
        }
    }

    /// Style für `rule::horizontal(…).style(…)` und `rule::vertical(…)`.
    pub fn linie_stil(self) -> impl Fn(&Theme) -> rule::Style + Copy + 'static {
        move |_theme| rule::Style {
            color: self.farben.rand,
            radius: Radius::from(0.0),
            fill_mode: rule::FillMode::Full,
            snap: true,
        }
    }

    // -----------------------------------------------------------------
    // Auswahlliste (pick_list) und ihr Menü
    // -----------------------------------------------------------------

    /// Style für `pick_list(…).style(…)`.
    pub fn auswahl_stil(
        self,
    ) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let m = &self.metriken;
            let (hover, offen) = match status {
                pick_list::Status::Active => (false, false),
                pick_list::Status::Hovered => (true, false),
                pick_list::Status::Opened { .. } => (false, true),
            };
            let hintergrund = if offen {
                f.knopf_gedrueckt
            } else if hover {
                f.knopf_hover
            } else {
                f.knopf
            };
            let rand_farbe = if (hover || offen) && m.hover_rand_akzent {
                mische(f.knopf_rand, f.akzent, 0.6)
            } else {
                f.knopf_rand
            };
            pick_list::Style {
                text_color: f.text,
                placeholder_color: f.text_gedaempft,
                handle_color: f.text_gedaempft,
                background: Background::Color(hintergrund),
                border: rahmen(rand_farbe, m.knopf_rand_breite, m.radius),
            }
        }
    }

    /// Style für das aufklappende Menü der Auswahlliste
    /// (`pick_list(…).menu_style(…)`).
    pub fn menue_stil(self) -> impl Fn(&Theme) -> menu::Style + Copy + 'static {
        move |_theme| {
            let f = &self.farben;
            let m = &self.metriken;
            // Breeze markiert den gewählten Eintrag mit voller Akzentfarbe,
            // Fluent und Adwaita nur mit einer dezenten Fläche.
            let (auswahl_hg, auswahl_text) = if self.stil == Stil::Breeze {
                (f.akzent, f.akzent_text)
            } else {
                (f.knopf_hover, f.text)
            };
            menu::Style {
                background: Background::Color(f.karte),
                border: rahmen(f.rand, 1.0, m.radius),
                text_color: f.text,
                selected_text_color: auswahl_text,
                selected_background: Background::Color(auswahl_hg),
                shadow: Shadow {
                    color: f.schatten,
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                },
            }
        }
    }

    // -----------------------------------------------------------------
    // Scrollleiste
    // -----------------------------------------------------------------

    /// Style für `scrollable(…).style(…)`.
    ///
    /// Adwaita und Fluent zeigen dünne, überlagerte Griffe ohne Schiene;
    /// Breeze zeigt eine dezente Schiene mit Griff.
    pub fn scroll_stil(
        self,
    ) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style + Copy + 'static {
        move |_theme, status| {
            let f = &self.farben;
            let (vertikal_hover, horizontal_hover, vertikal_zieht, horizontal_zieht) = match status
            {
                scrollable::Status::Active { .. } => (false, false, false, false),
                scrollable::Status::Hovered {
                    is_vertical_scrollbar_hovered,
                    is_horizontal_scrollbar_hovered,
                    ..
                } => (
                    is_vertical_scrollbar_hovered,
                    is_horizontal_scrollbar_hovered,
                    false,
                    false,
                ),
                scrollable::Status::Dragged {
                    is_vertical_scrollbar_dragged,
                    is_horizontal_scrollbar_dragged,
                    ..
                } => (
                    false,
                    false,
                    is_vertical_scrollbar_dragged,
                    is_horizontal_scrollbar_dragged,
                ),
            };

            let schiene = |hover: bool, zieht: bool| {
                let griff = if zieht {
                    if self.stil == Stil::Breeze { f.akzent } else { mit_alpha(f.text, 0.65) }
                } else if hover {
                    if self.stil == Stil::Breeze { f.akzent } else { mit_alpha(f.text, 0.50) }
                } else {
                    mit_alpha(f.text, 0.30)
                };
                scrollable::Rail {
                    background: match self.stil {
                        Stil::Breeze => Some(Background::Color(mit_alpha(f.text, 0.06))),
                        _ if hover || zieht => Some(Background::Color(mit_alpha(f.text, 0.06))),
                        _ => None,
                    },
                    border: rahmen(Color::TRANSPARENT, 0.0, 99.0),
                    scroller: scrollable::Scroller {
                        background: Background::Color(griff),
                        border: rahmen(Color::TRANSPARENT, 0.0, 99.0),
                    },
                }
            };

            scrollable::Style {
                container: container::Style::default(),
                vertical_rail: schiene(vertikal_hover, vertikal_zieht),
                horizontal_rail: schiene(horizontal_hover, horizontal_zieht),
                gap: None,
                auto_scroll: scrollable::AutoScroll {
                    background: Background::Color(f.karte),
                    border: rahmen(f.rand, 1.0, 99.0),
                    shadow: Shadow {
                        color: f.schatten,
                        offset: Vector::new(0.0, 1.0),
                        blur_radius: 4.0,
                    },
                    icon: f.text,
                },
            }
        }
    }
}

/// Zustand eines Eingabefelds, vereinheitlicht für `text_input` und
/// `text_editor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EingabeZustand {
    Ruhe,
    Hover,
    Fokus,
    Aus,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::erkennung::Helligkeit;

    /// Rauchtest: Jede Style-Funktion läuft für jeden Stil, jede Helligkeit
    /// und jeden Zustand ohne Absturz durch und liefert endliche Werte.
    #[test]
    fn alle_styles_laufen_durch() {
        let theme = Theme::Light;
        for stil in Stil::ALLE {
            for hell in [Helligkeit::Hell, Helligkeit::Dunkel] {
                let d = Design::neu(stil, hell);
                for art in [
                    KnopfArt::Primaer,
                    KnopfArt::Standard,
                    KnopfArt::Flach,
                    KnopfArt::Gefaehrlich,
                ] {
                    for status in [
                        button::Status::Active,
                        button::Status::Hovered,
                        button::Status::Pressed,
                        button::Status::Disabled,
                    ] {
                        let s = d.knopf_stil(art)(&theme, status);
                        assert!(s.border.width >= 0.0);
                    }
                }
                for status in [
                    text_input::Status::Active,
                    text_input::Status::Hovered,
                    text_input::Status::Focused { is_hovered: false },
                    text_input::Status::Disabled,
                ] {
                    let _ = d.eingabe_stil()(&theme, status);
                }
                for an in [false, true] {
                    let _ = d.checkbox_stil()(&theme, checkbox::Status::Active { is_checked: an });
                    let _ = d.checkbox_stil()(&theme, checkbox::Status::Hovered { is_checked: an });
                    let _ = d.checkbox_stil()(&theme, checkbox::Status::Disabled { is_checked: an });
                    let _ = d.radio_stil()(&theme, radio::Status::Active { is_selected: an });
                    let _ = d.schalter_stil()(&theme, toggler::Status::Active { is_toggled: an });
                    let _ = d.schalter_stil()(&theme, toggler::Status::Disabled { is_toggled: an });
                }
                for status in [
                    slider::Status::Active,
                    slider::Status::Hovered,
                    slider::Status::Dragged,
                ] {
                    let _ = d.slider_stil()(&theme, status);
                }
                let _ = d.fortschritt_stil()(&theme);
                {
                    let st = d.fortschritt_stil()(&theme);
                    let (Background::Color(spur), Background::Color(balken)) = (st.background, st.bar) else { unreachable!() };
                    assert!(kontrast(spur, balken) >= MIN_BALKEN_KONTRAST, "{stil:?}/{hell:?}: Spur {spur:?} vs. Balken {balken:?}");
                }
                let _ = d.linie_stil()(&theme);
                let _ = d.menue_stil()(&theme);
                let _ = d.auswahl_stil()(&theme, pick_list::Status::Active);
                let _ = d.scroll_stil()(
                    &theme,
                    scrollable::Status::Active {
                        is_horizontal_scrollbar_disabled: false,
                        is_vertical_scrollbar_disabled: false,
                    },
                );
                for art in [
                    FlaecheArt::Fenster,
                    FlaecheArt::Flaeche,
                    FlaecheArt::Karte,
                    FlaecheArt::Kopfleiste,
                    FlaecheArt::Seitenleiste,
                    FlaecheArt::Hinweis,
                ] {
                    let _ = d.flaeche_stil(art)(&theme);
                }
            }
        }
    }

    /// Deaktivierte Knöpfe sind sichtbar blasser als aktive.
    #[test]
    fn deaktivierter_knopf_ist_blasser() {
        let d = Design::neu(Stil::Fluent, Helligkeit::Hell);
        let an = d.knopf_aussehen(KnopfArt::Standard, button::Status::Active);
        let aus = d.knopf_aussehen(KnopfArt::Standard, button::Status::Disabled);
        assert!(aus.text_color.a < an.text_color.a);
    }
}
