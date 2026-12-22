//! Erkennung von Desktop-Stil, Hell/Dunkel, Akzentfarbe und Systemschrift.
//!
//! Alles läuft ohne zusätzliche Abhängigkeiten über Umgebungsvariablen,
//! Konfigurationsdateien und kleine Hilfsprogramme (`gdbus`, `gsettings`,
//! `fc-match`, unter Windows `reg`). Fehlt eines davon oder schlägt ein Aufruf
//! fehl, greift die nächste Quelle und am Ende ein fester Standardwert. Die
//! Erkennung wirft deshalb nie einen Fehler und stürzt nie ab.
//!
//! Alles lässt sich per Umgebungsvariable überschreiben, praktisch zum
//! Testen und für Screenshots:
//!
//! | Variable                      | Werte                                  |
//! |-------------------------------|----------------------------------------|
//! | `ICED_STILWAHL`               | `fluent`, `adwaita`/`gnome`, `breeze`/`kde` |
//! | `ICED_STILWAHL_HELLIGKEIT`    | `hell` oder `dunkel`                   |
//! | `ICED_STILWAHL_AKZENT`        | `#rrggbb`                              |

use std::fmt;
use std::process::Command;
use std::{env, fs};

use iced::Color;

use crate::farben::{hex, luminanz};

/// Der Look, den die Oberfläche annehmen soll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stil {
    /// Fluent Design (Windows 11, WinUI 3).
    Fluent,
    /// Adwaita (GNOME, libadwaita).
    Adwaita,
    /// Breeze (KDE Plasma).
    Breeze,
}

impl Stil {
    /// Alle Stile, praktisch für eine Auswahlliste.
    pub const ALLE: [Stil; 3] = [Stil::Fluent, Stil::Adwaita, Stil::Breeze];

    /// Anzeigename mit Desktop, z. B. für eine `pick_list`.
    pub fn name(self) -> &'static str {
        match self {
            Stil::Fluent => "Fluent (Windows 11)",
            Stil::Adwaita => "Adwaita (GNOME)",
            Stil::Breeze => "Breeze (KDE Plasma)",
        }
    }

    /// Kurzer Name ohne Klammern.
    pub fn kurzname(self) -> &'static str {
        match self {
            Stil::Fluent => "Fluent",
            Stil::Adwaita => "Adwaita",
            Stil::Breeze => "Breeze",
        }
    }

    /// Liest einen Stil aus Text (`"gnome"`, `"KDE"`, `"fluent"` …).
    pub fn aus_text(text: &str) -> Option<Stil> {
        match text.trim().to_lowercase().as_str() {
            "fluent" | "windows" | "win11" => Some(Stil::Fluent),
            "adwaita" | "gnome" | "gtk" | "libadwaita" => Some(Stil::Adwaita),
            "breeze" | "kde" | "plasma" | "qt" => Some(Stil::Breeze),
            _ => None,
        }
    }

    /// Erkennt den Stil des laufenden Desktops.
    ///
    /// Reihenfolge: Umgebungsvariable `ICED_STILWAHL`, dann Windows → Fluent,
    /// dann `XDG_CURRENT_DESKTOP` und Verwandte (KDE/Plasma → Breeze). Alles
    /// andere, auch GNOME, COSMIC und unbekannte Desktops, ergibt Adwaita.
    pub fn automatisch() -> Stil {
        if let Some(stil) = env::var("ICED_STILWAHL").ok().as_deref().and_then(Stil::aus_text) {
            return stil;
        }
        if cfg!(windows) {
            return Stil::Fluent;
        }
        let desktop = [
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_DESKTOP",
            "DESKTOP_SESSION",
        ]
        .iter()
        .filter_map(|name| env::var(name).ok())
        .collect::<Vec<_>>()
        .join(":");
        let kde_sitzung = env::var_os("KDE_FULL_SESSION").is_some();
        stil_aus_desktop(&desktop, kde_sitzung)
    }
}

impl fmt::Display for Stil {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Reine Funktion hinter [`Stil::automatisch`], damit sie testbar bleibt.
fn stil_aus_desktop(desktop: &str, kde_sitzung: bool) -> Stil {
    let klein = desktop.to_lowercase();
    let ist_kde = kde_sitzung
        || klein
            .split([':', ';', ' ', ','])
            .any(|teil| teil.contains("kde") || teil.contains("plasma"));
    if ist_kde { Stil::Breeze } else { Stil::Adwaita }
}

/// Hell oder dunkel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Helligkeit {
    /// Helles Farbschema.
    Hell,
    /// Dunkles Farbschema.
    Dunkel,
}

impl Helligkeit {
    /// Das jeweils andere Schema.
    pub fn umgekehrt(self) -> Self {
        match self {
            Helligkeit::Hell => Helligkeit::Dunkel,
            Helligkeit::Dunkel => Helligkeit::Hell,
        }
    }

    /// `true` bei [`Helligkeit::Dunkel`].
    pub fn ist_dunkel(self) -> bool {
        self == Helligkeit::Dunkel
    }

    /// Liest `"hell"`, `"dunkel"`, `"light"`, `"dark"`.
    pub fn aus_text(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "hell" | "light" => Some(Helligkeit::Hell),
            "dunkel" | "dark" => Some(Helligkeit::Dunkel),
            _ => None,
        }
    }

    /// Fragt das System, ob es hell oder dunkel eingestellt ist.
    ///
    /// Quellen in dieser Reihenfolge: `ICED_STILWAHL_HELLIGKEIT`; unter Windows
    /// die Registry; sonst das XDG-Desktop-Portal (`gdbus`), danach
    /// `gsettings` (GNOME) und zuletzt `~/.config/kdeglobals` (KDE). Ohne
    /// Treffer: hell.
    pub fn automatisch() -> Self {
        if let Some(h) = env::var("ICED_STILWAHL_HELLIGKEIT")
            .ok()
            .as_deref()
            .and_then(Helligkeit::aus_text)
        {
            return h;
        }
        let ergebnis = if cfg!(windows) {
            helligkeit_windows()
        } else {
            helligkeit_portal()
                .or_else(helligkeit_gsettings)
                .or_else(helligkeit_kdeglobals)
        };
        ergebnis.unwrap_or(Helligkeit::Hell)
    }
}

/// Akzentfarbe des Systems, falls es eine liefert.
///
/// `None` heißt: Es gibt keine erkennbare Nutzerwahl, dann gilt der
/// Standardakzent des Stils. Quellen: `ICED_STILWAHL_AKZENT`; unter Windows
/// die Registry; unter KDE `AccentColor` in `kdeglobals` (Plasma 6);
/// unter GNOME die Einstellung `accent-color` (GNOME 47 und neuer).
pub fn systemakzent(stil: Stil) -> Option<Color> {
    if let Some(farbe) = env::var("ICED_STILWAHL_AKZENT")
        .ok()
        .as_deref()
        .and_then(parse_hex_farbe)
    {
        return Some(farbe);
    }
    if cfg!(windows) {
        return akzent_windows();
    }
    match stil {
        Stil::Breeze => kdeglobals()
            .and_then(|inhalt| ini_wert(&inhalt, "General", "AccentColor"))
            .and_then(|wert| parse_rgb_liste(&wert)),
        Stil::Adwaita => befehl(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "accent-color"],
        )
        .and_then(|ausgabe| gnome_akzent_zu_farbe(&text_aus_gsettings(&ausgabe))),
        Stil::Fluent => None,
    }
}

/// Wählt die erste installierte Systemschrift aus den Kandidaten des Stils.
///
/// `None` bedeutet: iced soll seine Standardschrift benutzen. Unter Linux
/// fragt die Funktion `fc-match`; unter Windows nimmt sie ungeprüft den
/// ersten Kandidaten (Segoe UI gehört zum System).
pub fn systemschrift(stil: Stil) -> Option<&'static str> {
    let kandidaten: &[&'static str] = match stil {
        Stil::Fluent => &["Segoe UI Variable", "Segoe UI"],
        Stil::Adwaita => &["Adwaita Sans", "Cantarell", "Inter"],
        Stil::Breeze => &["Noto Sans", "Oxygen"],
    };
    if cfg!(windows) {
        return kandidaten.first().copied();
    }
    kandidaten
        .iter()
        .copied()
        .find(|name| schrift_installiert(name))
}

/// Prüft über `fc-match`, ob die Schriftfamilie wirklich installiert ist.
///
/// `fc-match` liefert immer *irgendeine* Schrift. Die Familie ist nur dann
/// installiert, wenn der gelieferte Name dem angefragten entspricht.
fn schrift_installiert(familie: &str) -> bool {
    befehl("fc-match", &["-f", "%{family}", familie])
        .map(|ausgabe| {
            ausgabe
                .split(',')
                .any(|name| name.trim().eq_ignore_ascii_case(familie))
        })
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Quellen für Hell/Dunkel
// ---------------------------------------------------------------------------

/// XDG-Desktop-Portal: `org.freedesktop.appearance color-scheme`.
/// 1 = dunkel, 2 = hell, 0 = keine Vorgabe.
fn helligkeit_portal() -> Option<Helligkeit> {
    let ausgabe = befehl(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    )?;
    match parse_portal_zahl(&ausgabe)? {
        1 => Some(Helligkeit::Dunkel),
        2 => Some(Helligkeit::Hell),
        _ => None,
    }
}

/// GNOME: `color-scheme`, ersatzweise der GTK-Themenname.
fn helligkeit_gsettings() -> Option<Helligkeit> {
    let schema = text_aus_gsettings(&befehl(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "color-scheme"],
    )?);
    match schema.as_str() {
        "prefer-dark" => return Some(Helligkeit::Dunkel),
        "prefer-light" => return Some(Helligkeit::Hell),
        _ => {}
    }
    let thema = text_aus_gsettings(&befehl(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "gtk-theme"],
    )?);
    Some(if thema.to_lowercase().contains("dark") {
        Helligkeit::Dunkel
    } else {
        Helligkeit::Hell
    })
}

/// KDE: Hintergrundfarbe des Fensters in `kdeglobals`; ist sie dunkel, ist
/// das Schema dunkel.
fn helligkeit_kdeglobals() -> Option<Helligkeit> {
    let inhalt = kdeglobals()?;
    let fenster = ini_wert(&inhalt, "Colors:Window", "BackgroundNormal")
        .and_then(|wert| parse_rgb_liste(&wert))?;
    Some(if luminanz(fenster) < 0.2 {
        Helligkeit::Dunkel
    } else {
        Helligkeit::Hell
    })
}

/// Windows: `AppsUseLightTheme` in der Registry (0 = dunkel).
fn helligkeit_windows() -> Option<Helligkeit> {
    let ausgabe = befehl(
        "reg",
        &[
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ],
    )?;
    let wert = parse_reg_dword(&ausgabe, "AppsUseLightTheme")?;
    Some(if wert == 0 { Helligkeit::Dunkel } else { Helligkeit::Hell })
}

fn akzent_windows() -> Option<Color> {
    let ausgabe = befehl(
        "reg",
        &[
            "query",
            r"HKCU\Software\Microsoft\Windows\DWM",
            "/v",
            "AccentColor",
        ],
    )?;
    let wert = parse_reg_dword(&ausgabe, "AccentColor")?;
    // Windows speichert 0xAABBGGRR.
    let (r, g, b) = (wert & 0xff, (wert >> 8) & 0xff, (wert >> 16) & 0xff);
    Some(hex((r << 16) | (g << 8) | b))
}

// ---------------------------------------------------------------------------
// Hilfen: Programme und Dateien
// ---------------------------------------------------------------------------

/// Führt ein Programm aus und liefert seine Standardausgabe, nur bei Erfolg.
fn befehl(programm: &str, argumente: &[&str]) -> Option<String> {
    let ausgabe = Command::new(programm).args(argumente).output().ok()?;
    if !ausgabe.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&ausgabe.stdout).into_owned())
}

/// Liest `kdeglobals` aus `$XDG_CONFIG_HOME` oder `~/.config`.
fn kdeglobals() -> Option<String> {
    let basis = env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    fs::read_to_string(basis.join("kdeglobals")).ok()
}

// ---------------------------------------------------------------------------
// Reine Parser (ohne Ein-/Ausgabe, deshalb testbar)
// ---------------------------------------------------------------------------

/// Zieht die Zahl aus `(<<uint32 1>>,)` (Ausgabe von `gdbus call`).
fn parse_portal_zahl(ausgabe: &str) -> Option<u32> {
    let rest = ausgabe.split("uint32").nth(1)?;
    let ziffern: String = rest
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    ziffern.parse().ok()
}

/// Entfernt Hochkommas und Leerraum aus `'prefer-dark'\n`.
fn text_aus_gsettings(ausgabe: &str) -> String {
    ausgabe.trim().trim_matches('\'').to_string()
}

/// Liest `"61,174,233"` als Farbe.
fn parse_rgb_liste(text: &str) -> Option<Color> {
    let mut teile = text.split(',').map(|t| t.trim().parse::<u8>());
    let (r, g, b) = (teile.next()?.ok()?, teile.next()?.ok()?, teile.next()?.ok()?);
    Some(Color::from_rgb8(r, g, b))
}

/// Liest `#rrggbb` oder `rrggbb`.
fn parse_hex_farbe(text: &str) -> Option<Color> {
    let ziffern = text.trim().trim_start_matches('#');
    if ziffern.len() != 6 {
        return None;
    }
    u32::from_str_radix(ziffern, 16).ok().map(hex)
}

/// Sucht in einer INI-Datei (`kdeglobals`) den Wert zu Gruppe und Schlüssel.
fn ini_wert(inhalt: &str, gruppe: &str, schluessel: &str) -> Option<String> {
    let kopf = format!("[{gruppe}]");
    let mut in_gruppe = false;
    for zeile in inhalt.lines() {
        let zeile = zeile.trim();
        if zeile.starts_with('[') {
            in_gruppe = zeile == kopf;
        } else if in_gruppe {
            if let Some((k, v)) = zeile.split_once('=') {
                if k.trim() == schluessel {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// Liest einen DWORD-Wert aus der Ausgabe von `reg query`.
fn parse_reg_dword(ausgabe: &str, name: &str) -> Option<u32> {
    let zeile = ausgabe.lines().find(|z| z.contains(name))?;
    let wert = zeile.split_whitespace().last()?;
    u32::from_str_radix(wert.trim_start_matches("0x"), 16).ok()
}

/// Die neun Akzentnamen von GNOME 47+ als libadwaita-Farben.
fn gnome_akzent_zu_farbe(name: &str) -> Option<Color> {
    let rgb = match name {
        "blue" => 0x3584e4,
        "teal" => 0x2190a4,
        "green" => 0x3a944a,
        "yellow" => 0xc88800,
        "orange" => 0xed5b00,
        "red" => 0xe62d42,
        "pink" => 0xd56199,
        "purple" => 0x9141ac,
        "slate" => 0x6f8396,
        _ => return None,
    };
    Some(hex(rgb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_wird_erkannt() {
        assert_eq!(stil_aus_desktop("KDE", false), Stil::Breeze);
        assert_eq!(stil_aus_desktop("plasma", false), Stil::Breeze);
        assert_eq!(stil_aus_desktop("ubuntu:GNOME", false), Stil::Adwaita);
        assert_eq!(stil_aus_desktop("COSMIC", false), Stil::Adwaita);
        assert_eq!(stil_aus_desktop("", false), Stil::Adwaita);
        assert_eq!(stil_aus_desktop("", true), Stil::Breeze);
    }

    #[test]
    fn stilnamen_werden_gelesen() {
        assert_eq!(Stil::aus_text(" GNOME "), Some(Stil::Adwaita));
        assert_eq!(Stil::aus_text("kde"), Some(Stil::Breeze));
        assert_eq!(Stil::aus_text("Fluent"), Some(Stil::Fluent));
        assert_eq!(Stil::aus_text("quatsch"), None);
    }

    #[test]
    fn portal_ausgabe() {
        assert_eq!(parse_portal_zahl("(<<uint32 1>>,)\n"), Some(1));
        assert_eq!(parse_portal_zahl("(<<uint32 2>>,)"), Some(2));
        assert_eq!(parse_portal_zahl("Fehler"), None);
    }

    #[test]
    fn kdeglobals_parser() {
        let ini = "[General]\nAccentColor=61,174,233\n\n[Colors:Window]\nBackgroundNormal=42,46,50\n";
        let akzent = ini_wert(ini, "General", "AccentColor").and_then(|w| parse_rgb_liste(&w));
        assert_eq!(akzent, Some(Color::from_rgb8(61, 174, 233)));
        let fenster = ini_wert(ini, "Colors:Window", "BackgroundNormal")
            .and_then(|w| parse_rgb_liste(&w))
            .unwrap();
        assert!(luminanz(fenster) < 0.2);
        assert_eq!(ini_wert(ini, "General", "Gibtsnicht"), None);
    }

    #[test]
    fn registry_ausgabe() {
        let reg = "\r\nHKEY_CURRENT_USER\\...\\DWM\r\n    AccentColor    REG_DWORD    0xffd47800\r\n";
        assert_eq!(parse_reg_dword(reg, "AccentColor"), Some(0xffd47800));
    }

    #[test]
    fn hex_und_gnome_akzent() {
        assert_eq!(parse_hex_farbe("#3584e4"), Some(hex(0x3584e4)));
        assert_eq!(parse_hex_farbe("zzz"), None);
        assert_eq!(gnome_akzent_zu_farbe("blue"), Some(hex(0x3584e4)));
        assert_eq!(gnome_akzent_zu_farbe("'x'"), None);
        assert_eq!(text_aus_gsettings("'purple'\n"), "purple");
    }

    #[test]
    fn helligkeit_text() {
        assert_eq!(Helligkeit::aus_text("Dark"), Some(Helligkeit::Dunkel));
        assert_eq!(Helligkeit::aus_text("hell"), Some(Helligkeit::Hell));
        assert_eq!(Helligkeit::Hell.umgekehrt(), Helligkeit::Dunkel);
    }
}
