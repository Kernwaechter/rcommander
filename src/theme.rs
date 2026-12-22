//! Oberflächenfarben und Maße, abgeleitet aus dem gewählten [`iced_stilwahl::Design`].
//!
//! Die Dateiliste, Leisten und Zeilen zeichnet RCommander selbst. Damit sie zu jedem Look passen,
//! entsteht die [`Palette`] immer aus dem `Design` (Farben des Stils) plus Commander-Eigenheiten
//! wie der roten Markierung und der Ordnerfarbe.

use iced::Color;
use iced_stilwahl::Design;
use iced_stilwahl::farben::{hex, mische};

use crate::look::Look;

/// Eine vollständige Farbpalette für die selbst gezeichnete Oberfläche.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// `true` bei dunklem Schema.
    pub dark: bool,
    /// Fensterhintergrund hinter allem (zwischen den Panels).
    pub canvas: Color,
    /// Hintergrund der Dateiliste.
    pub list: Color,
    /// Leisten (Menü, Werkzeug, Tabs, Kopfzeilen, Statuszeilen).
    pub bar: Color,
    /// Etwas hellere Fläche für Eingabefelder.
    pub field: Color,
    /// Dünne Trennlinien.
    pub line: Color,
    /// Normaler Text.
    pub text: Color,
    /// Gedämpfter Text (Größe, Datum).
    pub dim: Color,
    /// Sehr schwacher Text (Attribute, deaktivierte Knöpfe).
    pub faint: Color,
    /// Akzentfarbe (aktive Panels, aktuelle Zeile).
    pub accent: Color,
    /// Zeilenhintergrund der aktuellen Zeile im aktiven Panel.
    pub row_active: Color,
    /// Zeilenhintergrund der aktuellen Zeile im aktiven Panel, wenn sie zusätzlich markiert ist.
    pub row_active_marked: Color,
    /// Optionaler Textkontrast auf der aktiven Zeile (im NC-Style Schwarz auf dem Cyan-Balken).
    pub row_active_text: Option<Color>,
    /// Optionaler gedämpfter Text auf der aktiven Zeile (Größe/Datum/Attr im NC-Style).
    pub row_active_dim: Option<Color>,
    /// Zeilenhintergrund der aktuellen Zeile im inaktiven Panel.
    pub row_inactive: Color,
    /// Textfarbe für Ordnernamen in der Dateiliste (im NC-Style Weiß, sonst wie normaler Text).
    pub dir_text: Color,
    /// Farbe markierter Einträge (im NC-Style klassisches Gelb, sonst Rot).
    pub marked: Color,
    /// Ordnerfarbe.
    pub folder: Color,
    /// Eckenradius kleiner Elemente (Knöpfe in Leisten, Tabs).
    pub radius: f32,
    /// Eckenradius der Panels. Beim klassischen Look 0 (eckig).
    pub radius_panel: f32,
    /// Abstand zwischen den Panels.
    pub gap: f32,
}

/// Eine Farbe mit anderer Deckkraft.
pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

impl Palette {
    /// Leitet die Palette aus dem Design ab.
    pub fn aus_design(d: &Design, look: Look) -> Palette {
        let f = &d.farben;
        let dark = d.helligkeit.ist_dunkel();
        let klassisch = look == Look::Klassisch;
        // Im NC-Style ist die aktive Zeile ein voller Cyan-Balken mit kontrastreichem Text;
        // bei den Desktop-Looks wird der Akzent sanft in die Listenfarbe gemischt.
        let (row_active, row_active_marked, row_active_text, row_active_dim, row_inactive) = if klassisch {
            let active_bg = f.akzent;
            let active_fg = f.akzent_text;
            let active_dim = mische(active_fg, active_bg, 0.22);
            // Ist der Cursor auf einer markierten (gelben) Datei, dunkleres Teal hinterlegen,
            // damit das klassische NC-Gelb gestochen scharf lesbar bleibt.
            let active_marked_bg = mische(f.akzent, f.flaeche, 0.58);
            let inactive_bg = mische(f.flaeche, f.akzent, 0.24);
            (active_bg, active_marked_bg, Some(active_fg), Some(active_dim), inactive_bg)
        } else {
            let active_bg = mische(f.flaeche, f.akzent, if dark { 0.38 } else { 0.22 });
            let inactive_bg = mische(f.flaeche, f.text, if dark { 0.10 } else { 0.08 });
            (active_bg, active_bg, None, None, inactive_bg)
        };
        let folder = match look {
            Look::Klassisch => hex(0xffff55),
            Look::Breeze => hex(0x3daee9),
            Look::Adwaita => if dark { hex(0x78aeed) } else { hex(0x62a0ea) },
            Look::Fluent => hex(0xf2c14e),
        };
        let dir_text = if klassisch { Color::WHITE } else { f.text };
        let marked = if klassisch { hex(0xffff55) } else { f.gefahr };
        let faint = if klassisch {
            mische(f.text_gedaempft, f.flaeche, 0.25)
        } else {
            mische(f.text_gedaempft, f.flaeche, 0.45)
        };
        Palette {
            dark: dark || klassisch,
            canvas: f.fenster,
            list: f.flaeche,
            bar: f.kopfleiste,
            field: f.eingabe,
            line: f.rand,
            text: f.text,
            dim: f.text_gedaempft,
            faint,
            accent: f.akzent,
            row_active,
            row_active_marked,
            row_active_text,
            row_active_dim,
            row_inactive,
            dir_text,
            marked,
            folder,
            radius: d.metriken.radius,
            radius_panel: if klassisch { 0.0 } else { d.metriken.radius_karte },
            gap: if klassisch { 4.0 } else { d.metriken.abstand },
        }
    }

    /// Farbe zur Dateiart (für Symbole).
    pub fn kind_color(&self, kind: crate::fsops::Kind) -> Color {
        use crate::fsops::Kind::*;
        match kind {
            Folder => self.folder,
            Image => hex(0x3fb27f),
            Video => hex(0xe2689d),
            Audio => hex(0xa77bf0),
            Archive => hex(0xe8a23b),
            Document => hex(0xe5584f),
            Code => hex(0x4d9be6),
            Text => self.dim,
            Binary => hex(0x7d8590),
            Other => self.dim,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Dichte, Einstellungen, Modus};
    use iced_stilwahl::Helligkeit;
    use iced_stilwahl::farben::kontrast;

    #[test]
    fn nc_style_name_und_kontraste() {
        assert_eq!(Look::Klassisch.name(), "Klassisch (NC-Style)");
        for modus in [Modus::Dunkel, Modus::Hell] {
            let e = Einstellungen { look: Look::Klassisch, modus, akzent: None, dichte: Dichte::Normal, ..Einstellungen::default() };
            let d = e.design(Helligkeit::Dunkel);
            let p = Palette::aus_design(&d, Look::Klassisch);
            // Klassisches NC-Blau dominiert den Listen-Hintergrund.
            assert!(p.list.b > 0.45 && p.list.r == 0.0 && p.list.g == 0.0);
            // Ordner weiß, Markierung NC-Gelb.
            assert_eq!(p.dir_text, Color::WHITE);
            assert_eq!(p.marked, hex(0xffff55));
            // Lesbare Kontraste nach WCAG AA (>= 4.5) auf Liste, Leisten, Eingaben und aktivem Balken.
            assert!(kontrast(p.text, p.list) >= 7.0, "Text auf Liste: {}", kontrast(p.text, p.list));
            assert!(kontrast(p.dir_text, p.list) >= 7.0, "Ordner auf Liste: {}", kontrast(p.dir_text, p.list));
            assert!(kontrast(p.marked, p.list) >= 7.0, "Markiert auf Liste: {}", kontrast(p.marked, p.list));
            assert!(kontrast(p.dim, p.list) >= 4.5, "Dim auf Liste: {}", kontrast(p.dim, p.list));
            assert!(kontrast(p.text, p.bar) >= 7.0, "Text auf Leiste: {}", kontrast(p.text, p.bar));
            assert!(kontrast(p.text, p.field) >= 7.0, "Text auf Eingabe: {}", kontrast(p.text, p.field));
            let active_fg = p.row_active_text.expect("NC-Style setzt aktive Textfarbe");
            assert!(kontrast(active_fg, p.row_active) >= 7.0, "Aktiv-Text auf Balken: {}", kontrast(active_fg, p.row_active));
            assert!(kontrast(p.marked, p.row_active_marked) >= 7.0, "Markiert auf aktivem Balken: {}", kontrast(p.marked, p.row_active_marked));
        }
    }
}
