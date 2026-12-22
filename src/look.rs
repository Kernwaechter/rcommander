//! Die wählbaren Looks und die Einstellungen dazu (Speichern und Laden).
//!
//! Vier Looks stehen zur Wahl: der eigene **klassische** Commander-Look im Stil des
//! Norton Commander (NC-Style) und die drei Desktop-Stile aus der Crate `iced-stilwahl`
//! (Breeze, Adwaita, Fluent). Alle laufen über denselben Weg: Aus der Einstellung entsteht ein
//! [`iced_stilwahl::Design`], daraus die Oberflächenfarben ([`crate::theme::Palette`]).

use std::fs;
use std::path::PathBuf;

use iced::Color;
use iced_stilwahl::farben::{hex, kontrast, mische};
use iced_stilwahl::{Design, Helligkeit, Stil};

/// Welchen Look die Oberfläche hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Eigener Commander-Look: klassische Norton-Commander-Farben (Blau, Cyan, Gelb).
    Klassisch,
    /// KDE Plasma (Breeze).
    Breeze,
    /// GNOME (libadwaita).
    Adwaita,
    /// Windows 11 (Fluent).
    Fluent,
}

impl Look {
    /// Alle Looks in der Reihenfolge der Auswahl.
    pub const ALLE: [Look; 4] = [Look::Klassisch, Look::Breeze, Look::Adwaita, Look::Fluent];

    /// Name mit Vorbild für die Auswahl.
    pub fn name(self) -> &'static str {
        match self {
            Look::Klassisch => "Klassisch (NC-Style)",
            Look::Breeze => "Breeze (KDE Plasma)",
            Look::Adwaita => "Adwaita (GNOME)",
            Look::Fluent => "Fluent (Windows 11)",
        }
    }

    /// Kurzer Schlüssel für die Einstellungsdatei.
    fn schluessel(self) -> &'static str {
        match self {
            Look::Klassisch => "klassisch",
            Look::Breeze => "breeze",
            Look::Adwaita => "adwaita",
            Look::Fluent => "fluent",
        }
    }

    /// Liest den Schlüssel aus der Einstellungsdatei.
    fn aus_schluessel(s: &str) -> Option<Look> {
        Look::ALLE.into_iter().find(|l| l.schluessel() == s.trim())
    }

    /// Der Stil der Crate, auf dem der Look aufbaut (Klassisch baut auf Breeze auf).
    fn stil(self) -> Stil {
        match self {
            Look::Klassisch | Look::Breeze => Stil::Breeze,
            Look::Adwaita => Stil::Adwaita,
            Look::Fluent => Stil::Fluent,
        }
    }
}

/// Hell, dunkel oder dem System folgen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modus {
    /// Wie das System (beim Start und bei der Auswahl abgefragt).
    System,
    /// Immer hell.
    Hell,
    /// Immer dunkel.
    Dunkel,
}

/// Wie dicht die Dateiliste ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dichte {
    /// Sehr eng, viele Zeilen sichtbar.
    Kompakt,
    /// SpeedCommander-üblich.
    Normal,
    /// Luftig, für Touch und große Bildschirme.
    Luftig,
}

impl Dichte {
    /// Zeilenhöhe in Pixeln.
    pub fn zeilenhoehe(self) -> f32 {
        match self {
            Dichte::Kompakt => 21.0,
            Dichte::Normal => 24.0,
            Dichte::Luftig => 30.0,
        }
    }
}

/// Auswählbare Akzentfarben (Name, Farbe). „Automatisch“ ist keine davon.
pub const AKZENTE: [(&str, u32); 7] = [
    ("Blau", 0x3584e4),
    ("Türkis", 0x2190a4),
    ("Grün", 0x3a944a),
    ("Gelb", 0xc88800),
    ("Orange", 0xed5b00),
    ("Rot", 0xe62d42),
    ("Violett", 0x9141ac),
];

/// Alle Einstellungen zur Darstellung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Einstellungen {
    /// Gewählter Look.
    pub look: Look,
    /// Hell/Dunkel.
    pub modus: Modus,
    /// Index in [`AKZENTE`]; `None` = Standard des Looks bzw. Systemakzent.
    pub akzent: Option<usize>,
    /// Zeilendichte.
    pub dichte: Dichte,
    /// Oberflächensprache; ohne gespeicherte Wahl die des Systems.
    pub sprache: crate::i18n::Lang,
}

impl Default for Einstellungen {
    /// Standardwerte: klassischer Look, Systemhelligkeit, normale Dichte, Systemsprache.
    fn default() -> Self {
        Einstellungen { look: Look::Klassisch, modus: Modus::System, akzent: None, dichte: Dichte::Normal, sprache: crate::i18n::detect() }
    }
}

/// Bestimmt den Konfigurationsordner von RCommander.
///
/// Reihenfolge:
/// 1. Umgebungsvariable `RCOMMANDER_CONFIG_DIR` (wenn gesetzt und nicht leer).
/// 2. Portabler Modus (z. B. auf USB-Stick):
///    - Bei AppImage (`APPIMAGE` gesetzt): `<AppImage>.config`, falls der Ordner existiert, oder `config/` neben dem AppImage,
///      sobald dort eine Marker-Datei `portable` liegt bzw. `RCOMMANDER_PORTABLE=1` gesetzt ist.
///    - Bei normalem Binary: `config/` neben der ausführbaren Datei, sobald dort eine Marker-Datei `portable`,
///      ein Ordner `config/` oder `RCOMMANDER_PORTABLE=1` vorhanden ist.
/// 3. Standard (Installation): `$XDG_CONFIG_HOME/rcommander` bzw. `$HOME/.config/rcommander`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("RCOMMANDER_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let portable_env = std::env::var_os("RCOMMANDER_PORTABLE").is_some_and(|v| !v.is_empty() && v != "0");
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        let ai_path = PathBuf::from(&appimage);
        let mut sidecar = appimage;
        sidecar.push(".config");
        let sidecar = PathBuf::from(sidecar);
        if sidecar.is_dir() {
            return Some(sidecar);
        }
        if let Some(parent) = ai_path.parent()
            && (portable_env || parent.join("portable").exists() || parent.join("config").is_dir())
        {
            return Some(parent.join("config"));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Some(p) = portable_dir_for(dir, portable_env)
    {
        return Some(p);
    }
    let basis = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(basis.join("rcommander"))
}

/// Prüft, ob für das Programmverzeichnis `exe_dir` der portable Modus aktiv ist.
pub(crate) fn portable_dir_for(exe_dir: &std::path::Path, force_env: bool) -> Option<PathBuf> {
    if force_env || exe_dir.join("portable").exists() || exe_dir.join("config").is_dir() {
        Some(exe_dir.join("config"))
    } else {
        None
    }
}

/// Läuft RCommander gerade im portablen Modus (Konfiguration auf dem USB-Stick statt im Heimverzeichnis)?
pub fn is_portable() -> bool {
    if std::env::var_os("RCOMMANDER_CONFIG_DIR").is_some_and(|v| !v.is_empty()) {
        return true;
    }
    let portable_env = std::env::var_os("RCOMMANDER_PORTABLE").is_some_and(|v| !v.is_empty() && v != "0");
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        let ai_path = PathBuf::from(&appimage);
        let mut sidecar = appimage;
        sidecar.push(".config");
        if PathBuf::from(sidecar).is_dir() {
            return true;
        }
        if let Some(parent) = ai_path.parent()
            && (portable_env || parent.join("portable").exists() || parent.join("config").is_dir())
        {
            return true;
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(|d| portable_dir_for(d, portable_env)))
        .is_some()
}

/// Alter Konfigurationsordner vor der Umbenennung (Fallback beim Laden im nicht-portablen Modus).
pub fn legacy_config_dir() -> Option<PathBuf> {
    if is_portable() {
        return None;
    }
    let basis = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(basis.join("icommander"))
}

impl Einstellungen {
    /// Pfad der Einstellungsdatei (`darstellung.conf` im aktiven Konfigurationsordner).
    fn datei() -> Option<PathBuf> {
        Some(config_dir()?.join("darstellung.conf"))
    }

    /// Alter Pfad vor der Umbenennung (Fallback beim Laden).
    fn alte_datei() -> Option<PathBuf> {
        Some(legacy_config_dir()?.join("darstellung.conf"))
    }

    /// Lädt die gespeicherten Einstellungen; fehlende oder kaputte Werte bleiben Standard.
    pub fn laden() -> Self {
        let mut e = Einstellungen::default();
        let Some(text) = Self::datei()
            .and_then(|p| fs::read_to_string(p).ok())
            .or_else(|| Self::alte_datei().and_then(|p| fs::read_to_string(p).ok()))
        else {
            return e;
        };
        for zeile in text.lines() {
            let Some((k, v)) = zeile.split_once('=') else { continue };
            match k.trim() {
                "look" => e.look = Look::aus_schluessel(v).unwrap_or(e.look),
                "modus" => {
                    e.modus = match v.trim() {
                        "hell" => Modus::Hell,
                        "dunkel" => Modus::Dunkel,
                        _ => Modus::System,
                    }
                }
                "akzent" => e.akzent = v.trim().parse::<usize>().ok().filter(|i| *i < AKZENTE.len()),
                "dichte" => {
                    e.dichte = match v.trim() {
                        "kompakt" => Dichte::Kompakt,
                        "luftig" => Dichte::Luftig,
                        _ => Dichte::Normal,
                    }
                }
                "sprache" => e.sprache = crate::i18n::Lang::from_key(v).unwrap_or(e.sprache),
                _ => {}
            }
        }
        e
    }

    /// Speichert die Einstellungen. Fehler sind hier nicht kritisch und werden ignoriert.
    pub fn speichern(&self) {
        let Some(pfad) = Self::datei() else { return };
        if let Some(dir) = pfad.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let modus = match self.modus {
            Modus::System => "system",
            Modus::Hell => "hell",
            Modus::Dunkel => "dunkel",
        };
        let dichte = match self.dichte {
            Dichte::Kompakt => "kompakt",
            Dichte::Normal => "normal",
            Dichte::Luftig => "luftig",
        };
        let akzent = self.akzent.map(|i| i.to_string()).unwrap_or_else(|| "auto".into());
        let text = format!("look={}\nmodus={modus}\nakzent={akzent}\ndichte={dichte}\nsprache={}\n", self.look.schluessel(), self.sprache.key());
        let _ = fs::write(pfad, text);
    }

    /// Hell oder dunkel, mit Systemabfrage falls nötig. `system` ist das beim Start erkannte
    /// Schema, damit nicht bei jedem Neuaufbau Hilfsprogramme starten.
    pub fn helligkeit(&self, system: Helligkeit) -> Helligkeit {
        match self.modus {
            Modus::System => system,
            Modus::Hell => Helligkeit::Hell,
            Modus::Dunkel => Helligkeit::Dunkel,
        }
    }

    /// Baut das `Design` zur Einstellung.
    pub fn design(&self, system: Helligkeit) -> Design {
        let hell = self.helligkeit(system);
        let gewaehlt = self.akzent.map(|i| hex(AKZENTE[i].1));
        if self.look == Look::Klassisch {
            return klassisch(hell, gewaehlt);
        }
        let stil = self.look.stil();
        let d = Design::neu(stil, hell);
        // Ohne eigene Wahl: Akzent des Systems (KDE/GNOME/Windows), falls es einen liefert.
        let akzent = gewaehlt.or_else(|| iced_stilwahl::erkennung::systemakzent(stil));
        match akzent {
            Some(a) => d.mit_akzent(a),
            None => d,
        }
    }
}

/// Der klassische Norton-Commander-Look (NC-Style) als `Design`:
/// tiefes NC-Blau für die Panels, dunkles NC-Cyan für Leisten und Dialoge,
/// klassisches NC-Cyan als Balken-/Akzentfarbe und eckige, dichte Maße.
fn klassisch(hell: Helligkeit, akzent: Option<Color>) -> Design {
    let mut d = Design::neu(Stil::Breeze, hell);
    let dunkel = hell.ist_dunkel();
    let mut f = d.farben;
    // Flächen: Fenster/Zwischenraum, Dateiliste (NC-Blau), Leisten/Dialoge (NC-Teal), Eingaben (DOS-Dunkel).
    // Sowohl im dunklen als auch im hellen Modus bleiben die typischen NC-Blau/Cyan-Farben erhalten;
    // „Hell“ nutzt das etwas leuchtendere originale VGA-NC-Blau, „Dunkel“ eine tiefere, augenfreundliche Variante.
    let (fenster, liste, leiste, feld, linie, text, gedaempft, standard_akzent) = if dunkel {
        (0x000050, 0x000080, 0x00364c, 0x000826, 0x008b9e, 0x8cf4ff, 0x4bc2d4, 0x00a8a8)
    } else {
        (0x000072, 0x0000aa, 0x004c60, 0x000e3d, 0x00b0c4, 0xa8faff, 0x6ce0ee, 0x00b8b8)
    };
    f.fenster = hex(fenster);
    f.flaeche = hex(liste);
    f.karte = hex(leiste);
    f.kopfleiste = hex(leiste);
    f.seitenleiste = hex(leiste);
    f.knopf = hex(feld);
    f.knopf_hover = mische(hex(feld), hex(text), 0.14);
    f.knopf_gedrueckt = mische(hex(feld), hex(text), 0.24);
    f.knopf_rand = hex(linie);
    f.eingabe = hex(feld);
    f.eingabe_hover = mische(hex(feld), hex(text), 0.06);
    f.eingabe_fokus = hex(feld);
    f.eingabe_rand = hex(linie);
    f.text = hex(text);
    f.text_gedaempft = hex(gedaempft);
    f.rand = hex(linie);
    f.rand_betont = mische(hex(linie), hex(text), 0.45);
    f.erfolg = hex(0x55ff55);
    f.warnung = hex(0xffff55);
    f.gefahr = hex(0xd9383a);
    let a = akzent.unwrap_or_else(|| hex(standard_akzent));
    f = f.mit_akzent(Stil::Breeze, a);
    // Auf dem hellen NC-Cyan-Balken sorgt reines Schwarz für den klassischen, gestochen scharfen Kontrast.
    f.akzent_text = if kontrast(Color::BLACK, a) > kontrast(Color::WHITE, a) { Color::BLACK } else { Color::WHITE };
    d.farben = f;
    d.eigener_akzent = Some(a);
    // Maße: klassisch kantig und kompakt.
    d.metriken.radius = 1.0;
    d.metriken.radius_karte = 2.0;
    d.metriken.knopf_padding = iced::Padding::from([6.0, 14.0]);
    d.metriken.eingabe_padding = iced::Padding::from([5.0, 8.0]);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portabler_modus_erkennt_marker_und_config_ordner() {
        let base = std::env::temp_dir().join(format!("rcommander-portable-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        // Ohne Marker und ohne config-Ordner: normaler Modus.
        assert_eq!(portable_dir_for(&base, false), None);
        // Mit Umgebungsvariable: portabel.
        assert_eq!(portable_dir_for(&base, true), Some(base.join("config")));
        // Mit Marker-Datei `portable`: portabel.
        fs::write(base.join("portable"), "").unwrap();
        assert_eq!(portable_dir_for(&base, false), Some(base.join("config")));
        let _ = fs::remove_file(base.join("portable"));
        // Mit bestehendem `config/`-Ordner: portabel.
        fs::create_dir(base.join("config")).unwrap();
        assert_eq!(portable_dir_for(&base, false), Some(base.join("config")));

        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod balken_tests {
    use super::*;
    use iced::Background;

    /// In jedem Look und jeder Helligkeit muss sich der Fortschrittsbalken sichtbar von seiner Spur abheben.
    #[test]
    fn fortschrittsbalken_ist_von_der_spur_unterscheidbar() {
        for look in Look::ALLE {
            for hell in [Helligkeit::Hell, Helligkeit::Dunkel] {
                for akzent in [None, Some(0), Some(AKZENTE.len() - 1)] {
                    let e = Einstellungen { look, akzent, ..Einstellungen::default() };
                    let d = match hell {
                        Helligkeit::Hell => e.design(Helligkeit::Hell),
                        Helligkeit::Dunkel => e.design(Helligkeit::Dunkel),
                    };
                    let st = d.fortschritt_stil()(&iced::Theme::Dark);
                    let (Background::Color(spur), Background::Color(balken)) = (st.background, st.bar) else { panic!("keine Vollfarben") };
                    assert!(kontrast(spur, balken) >= 1.8, "{look:?}/{hell:?}/{akzent:?}: Spur {spur:?} vs. Balken {balken:?} = {}", kontrast(spur, balken));
                }
            }
        }
    }
}
