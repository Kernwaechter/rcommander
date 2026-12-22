//! Maße und Layout-Eigenheiten der drei Stile: Abstände, Rundungen,
//! Schriftgrößen und strukturelle Unterschiede (zentrierter Titel,
//! Dialogknöpfe, Formularausrichtung).
//!
//! Alle Längen sind logische Pixel (iced skaliert mit dem Display-Faktor).

use iced::Padding;

use crate::erkennung::Stil;

/// Wie eine Gruppe von Einstellungen dargestellt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GruppenDarstellung {
    /// Überschrift, darunter eine abgerundete Karte; die Zeilen sind durch
    /// Linien getrennt (Adwaita „Boxed List“, Fluent „Settings Card“).
    Karte,
    /// Überschrift mit Trennlinie, die Zeilen stehen frei auf dem Fenster
    /// (KDE-Systemeinstellungen).
    Linie,
}

/// Reihenfolge und Breite der Dialogknöpfe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKnoepfe {
    /// GNOME: Abbrechen links, bestätigen rechts, beide gleich breit.
    AbbrechenLinksGleichBreit,
    /// Windows: bestätigen links, Abbrechen rechts, beide gleich breit.
    BestaetigenLinksGleichBreit,
    /// KDE: rechtsbündig, bestätigen links von Abbrechen.
    RechtsbuendigBestaetigenLinks,
}

/// Alle Maße eines Stils.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metriken {
    /// Kleiner Abstand zwischen eng zusammengehörigen Elementen.
    pub abstand_klein: f32,
    /// Normaler Abstand zwischen Steuerelementen.
    pub abstand: f32,
    /// Großer Abstand zwischen Gruppen.
    pub abstand_gross: f32,
    /// Außenrand einer Seite.
    pub seitenrand: f32,
    /// Innenabstand eines Knopfs.
    pub knopf_padding: Padding,
    /// Innenabstand eines Eingabefelds.
    pub eingabe_padding: Padding,
    /// Innenabstand einer Zeile in einer Gruppe.
    pub zeile_padding: Padding,
    /// Eckenradius von Knöpfen, Eingabefeldern, Listen.
    pub radius: f32,
    /// Eckenradius von Karten und Dialogen.
    pub radius_karte: f32,
    /// Eckenradius der Checkbox.
    pub radius_klein: f32,
    /// Rahmenstärke des Standard-Knopfs (Adwaita: 0).
    pub knopf_rand_breite: f32,
    /// Rahmenstärke von Eingabefeldern.
    pub eingabe_rand_breite: f32,
    /// Rahmenstärke eines Eingabefelds mit Fokus.
    pub fokus_breite: f32,
    /// `true`: Hover färbt den Knopfrand in der Akzentfarbe (Breeze).
    pub hover_rand_akzent: bool,
    /// Normale Schriftgröße (Fließtext, Knöpfe).
    pub schrift_normal: f32,
    /// Kleine Schrift (Beschreibungen, Hilfetexte).
    pub schrift_klein: f32,
    /// Zwischenüberschrift.
    pub schrift_ueberschrift: f32,
    /// Seitentitel.
    pub schrift_titel: f32,
    /// Höhe der Kopfleiste.
    pub kopfleiste_hoehe: f32,
    /// Breite der Seitenleiste.
    pub seitenleiste_breite: f32,
    /// Dicke eines Fortschrittsbalkens.
    pub fortschritt_dicke: f32,
    /// Breite der Beschriftungsspalte bei rechtsbündigen Formularen (Breeze).
    pub formular_beschriftung_breite: f32,
    /// `true`: Der Titel der Kopfleiste steht mittig (GNOME).
    pub titel_zentriert: bool,
    /// `true`: Formularbeschriftungen stehen rechtsbündig vor dem Feld (KDE),
    /// sonst links und das Feld rechts am Zeilenende.
    pub formular_beschriftung_rechts: bool,
    /// Darstellung von Gruppen.
    pub gruppen: GruppenDarstellung,
    /// Anordnung der Dialogknöpfe.
    pub dialog_knoepfe: DialogKnoepfe,
}

impl Metriken {
    /// Liefert die Maße des Stils.
    pub fn fuer(stil: Stil) -> Self {
        match stil {
            // WinUI 3: 4 px Steuerelemente, 8 px Karten, Body 14 px.
            Stil::Fluent => Self {
                abstand_klein: 4.0,
                abstand: 8.0,
                abstand_gross: 16.0,
                seitenrand: 24.0,
                knopf_padding: Padding::from([7.0, 12.0]),
                eingabe_padding: Padding::from([7.0, 10.0]),
                zeile_padding: Padding::from([12.0, 16.0]),
                radius: 4.0,
                radius_karte: 8.0,
                radius_klein: 4.0,
                knopf_rand_breite: 1.0,
                eingabe_rand_breite: 1.0,
                fokus_breite: 2.0,
                hover_rand_akzent: false,
                schrift_normal: 14.0,
                schrift_klein: 12.0,
                schrift_ueberschrift: 20.0,
                schrift_titel: 28.0,
                kopfleiste_hoehe: 48.0,
                seitenleiste_breite: 260.0,
                fortschritt_dicke: 4.0,
                formular_beschriftung_breite: 0.0,
                titel_zentriert: false,
                formular_beschriftung_rechts: false,
                gruppen: GruppenDarstellung::Karte,
                dialog_knoepfe: DialogKnoepfe::BestaetigenLinksGleichBreit,
            },
            // libadwaita: 6 px Steuerelemente, 12 px Karten, Body 15 px.
            Stil::Adwaita => Self {
                abstand_klein: 6.0,
                abstand: 12.0,
                abstand_gross: 24.0,
                seitenrand: 18.0,
                knopf_padding: Padding::from([7.0, 14.0]),
                eingabe_padding: Padding::from([8.0, 10.0]),
                zeile_padding: Padding::from([12.0, 12.0]),
                radius: 6.0,
                radius_karte: 12.0,
                radius_klein: 4.0,
                knopf_rand_breite: 0.0,
                eingabe_rand_breite: 2.0,
                fokus_breite: 2.0,
                hover_rand_akzent: false,
                schrift_normal: 15.0,
                schrift_klein: 13.0,
                schrift_ueberschrift: 20.0,
                schrift_titel: 27.0,
                kopfleiste_hoehe: 47.0,
                seitenleiste_breite: 240.0,
                fortschritt_dicke: 8.0,
                formular_beschriftung_breite: 0.0,
                titel_zentriert: true,
                formular_beschriftung_rechts: false,
                gruppen: GruppenDarstellung::Karte,
                dialog_knoepfe: DialogKnoepfe::AbbrechenLinksGleichBreit,
            },
            // Breeze (Plasma 6): 5 px Rundung, dichter, Body 13 px (10 pt).
            Stil::Breeze => Self {
                abstand_klein: 4.0,
                abstand: 6.0,
                abstand_gross: 12.0,
                seitenrand: 12.0,
                knopf_padding: Padding::from([7.0, 10.0]),
                eingabe_padding: Padding::from([6.0, 8.0]),
                zeile_padding: Padding::from([6.0, 0.0]),
                radius: 5.0,
                radius_karte: 5.0,
                radius_klein: 3.0,
                knopf_rand_breite: 1.0,
                eingabe_rand_breite: 1.0,
                fokus_breite: 1.0,
                hover_rand_akzent: true,
                schrift_normal: 13.0,
                schrift_klein: 11.0,
                schrift_ueberschrift: 17.0,
                schrift_titel: 22.0,
                kopfleiste_hoehe: 40.0,
                seitenleiste_breite: 220.0,
                fortschritt_dicke: 6.0,
                formular_beschriftung_breite: 180.0,
                titel_zentriert: false,
                formular_beschriftung_rechts: true,
                gruppen: GruppenDarstellung::Linie,
                dialog_knoepfe: DialogKnoepfe::RechtsbuendigBestaetigenLinks,
            },
        }
    }
}
