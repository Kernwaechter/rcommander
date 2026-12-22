//! Favoriten: eine einfache Liste von Ordnern, gespeichert in `~/.config/rcommander/favoriten.txt`
//! (ein Pfad pro Zeile). Absichtlich Klartext, damit man sie von Hand pflegen oder sichern kann.

use std::fs;
use std::path::PathBuf;

/// Pfad der Favoritendatei (im portablen Ordner neben dem Programm oder unter `~/.config/rcommander`).
fn datei() -> Option<PathBuf> {
    Some(crate::look::config_dir()?.join("favoriten.txt"))
}

/// Alter Pfad vor der Umbenennung (Fallback beim Laden).
fn alte_datei() -> Option<PathBuf> {
    Some(crate::look::legacy_config_dir()?.join("favoriten.txt"))
}

/// Lädt die Favoriten; fehlt die Datei, ist die Liste leer.
pub fn laden() -> Vec<PathBuf> {
    let Some(text) = datei()
        .and_then(|p| fs::read_to_string(p).ok())
        .or_else(|| alte_datei().and_then(|p| fs::read_to_string(p).ok()))
    else {
        return Vec::new();
    };
    parse(&text)
}

/// Zerlegt den Dateiinhalt (getrennt, damit testbar): leere Zeilen und Kommentare (`#`) entfallen.
pub fn parse(text: &str) -> Vec<PathBuf> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(PathBuf::from).collect()
}

/// Speichert die Favoriten; Fehler sind nicht kritisch (nächster Start hat dann die alte Liste).
pub fn speichern(liste: &[PathBuf]) {
    let Some(pfad) = datei() else { return };
    if let Some(dir) = pfad.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let text: String = liste.iter().map(|p| format!("{}\n", p.display())).collect();
    let _ = fs::write(pfad, text);
}

/// Kurzname für die Anzeige: letzter Ordnername, für `/` der Schrägstrich.
pub fn kurzname(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ignoriert_leere_und_kommentare() {
        let l = parse("# Favoriten\n/home/a\n\n  /srv/b  \n");
        assert_eq!(l, vec![PathBuf::from("/home/a"), PathBuf::from("/srv/b")]);
    }

    #[test]
    fn kurzname_wurzel() {
        assert_eq!(kurzname(std::path::Path::new("/")), "/");
        assert_eq!(kurzname(std::path::Path::new("/home/a")), "a");
    }
}
