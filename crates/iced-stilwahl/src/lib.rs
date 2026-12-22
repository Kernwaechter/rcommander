//! # iced-stilwahl
//!
//! Lässt eine [iced](https://iced.rs)-Anwendung (0.14) wie eine native Anwendung
//! des jeweiligen Desktops aussehen:
//!
//! | Stil      | Vorbild                     | Wird gewählt bei        |
//! |-----------|-----------------------------|-------------------------|
//! | `Fluent`  | Windows 11 (WinUI 3)        | Windows                 |
//! | `Adwaita` | GNOME (libadwaita)          | GNOME, COSMIC, sonst    |
//! | `Breeze`  | KDE Plasma 6                | KDE Plasma              |
//!
//! Die Crate macht dreierlei:
//!
//! 1. **Erkennen** ([`erkennung`]): Desktop, hell/dunkel, Akzentfarbe und
//!    Systemschrift, ohne zusätzliche Abhängigkeiten.
//! 2. **Stylen** ([`widgets`]): Style-Funktionen für Knopf, Eingabefeld,
//!    Checkbox, Radiobutton, Schalter, Schieberegler, Fortschrittsbalken,
//!    Auswahlliste, Scrollleiste, Trennlinie, Karten und Flächen.
//! 3. **Anordnen** ([`layout`]): Bausteine, die sich auch in der *Struktur*
//!    unterscheiden, so wie die Desktops es tun: Kopfleiste mit mittigem
//!    Titel (GNOME) oder linksbündig, Gruppen als Karten oder als Linie,
//!    Formularzeilen mit rechtsbündigen Beschriftungen (KDE) und die
//!    Reihenfolge der Dialogknöpfe.
//!
//! ## Kurzbeispiel
//!
//! ```no_run
//! use iced::widget::{button, column, text};
//! use iced::{Element, Theme};
//! use iced_stilwahl::{Design, KnopfArt};
//!
//! struct App {
//!     design: Design,
//! }
//!
//! #[derive(Debug, Clone)]
//! enum Nachricht {
//!     Klick,
//! }
//!
//! impl App {
//!     fn neu() -> Self {
//!         // Erkennt Desktop, hell/dunkel, Akzent und Schrift.
//!         Self { design: Design::automatisch() }
//!     }
//!
//!     fn update(&mut self, _n: Nachricht) {}
//!
//!     fn view(&self) -> Element<'_, Nachricht> {
//!         let d = self.design;
//!         d.seite(
//!             column![
//!                 d.titel("Hallo"),
//!                 button("Speichern")
//!                     .padding(d.metriken.knopf_padding)
//!                     .style(d.knopf_stil(KnopfArt::Primaer))
//!                     .on_press(Nachricht::Klick),
//!             ]
//!             .spacing(d.metriken.abstand),
//!         )
//!     }
//!
//!     fn theme(&self) -> Theme {
//!         self.design.theme()
//!     }
//! }
//!
//! fn main() -> iced::Result {
//!     iced::application(App::neu, App::update, App::view)
//!         .theme(App::theme)
//!         .default_font(Design::automatisch().schrift())
//!         .run()
//! }
//! ```
//!
//! ## Grenzen, ehrlich gesagt
//!
//! * iced zeichnet alles selbst. Die Optik ist eine Nachbildung, kein
//!   echtes GTK- oder Qt-Widget. Schatten, Unschärfe-Effekte (Mica, Acrylic)
//!   und Animationen der Vorbilder fehlen weitgehend.
//! * Fensterdekoration (Titelleiste) liefert der Compositor bzw. winit, nicht
//!   diese Crate. Die [`Design::kopfleiste`] ist eine Leiste *im* Fenster.
//! * Die Styles hängen an den Style-Strukturen von iced 0.14. Bei einer neuen
//!   iced-Version müssen sie angepasst werden; deshalb ist die Crate
//!   auf `iced = "0.14"` festgelegt.

pub mod design;
pub mod erkennung;
pub mod farben;
pub mod layout;
pub mod metriken;
pub mod widgets;

pub use design::Design;
pub use layout::set_uebersetzer;
pub use erkennung::{Helligkeit, Stil};
pub use farben::Farben;
pub use metriken::{DialogKnoepfe, GruppenDarstellung, Metriken};
pub use widgets::{FlaecheArt, KnopfArt, TextArt};
