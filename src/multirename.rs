//! Mehrfach-Umbenennen: Maske mit Platzhaltern, Suchen/Ersetzen, Zähler und Groß-/Kleinschreibung.
//!
//! Die Logik ist bewusst von der Oberfläche getrennt: `preview` rechnet nur Namen um (ohne
//! das Dateisystem anzufassen), `check` findet Kollisionen, und `apply` benennt in zwei Phasen um,
//! damit auch Ketten und Vertauschungen (a→b, b→a) funktionieren.

use std::fs;
use std::path::{Path, PathBuf};

/// Groß-/Kleinschreibung des fertigen Namens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaseMode {
    /// Unverändert.
    Keep,
    /// alles klein.
    Lower,
    /// ALLES GROSS.
    Upper,
}

/// Einstellungen des Dialogs (Texte bleiben Texte, damit Eingabefelder direkt darauf zeigen).
#[derive(Clone)]
pub struct Settings {
    /// Maske: `[N]` = Name ohne Endung, `[E]` = Endung mit Punkt, `[C]` = Zähler.
    pub mask: String,
    /// Suchtext (leer = kein Ersetzen).
    pub find: String,
    /// Ersatztext.
    pub replace: String,
    /// Startwert des Zählers.
    pub start: String,
    /// Mindestanzahl Stellen des Zählers (mit führenden Nullen).
    pub digits: String,
    /// Groß-/Kleinschreibung.
    pub case: CaseMode,
}

impl Default for Settings {
    /// Standard: Maske `[N][E]` (Name und Endung unverändert), Zähler ab 1.
    fn default() -> Self {
        Settings { mask: "[N][E]".into(), find: String::new(), replace: String::new(), start: "1".into(), digits: "1".into(), case: CaseMode::Keep }
    }
}

/// Teilt einen Dateinamen in (Name, Endung mit Punkt). Versteckte Dateien wie `.bashrc` haben keine Endung.
pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Berechnet die neuen Namen in derselben Reihenfolge wie `names`.
pub fn preview(names: &[String], s: &Settings) -> Vec<String> {
    let start: u64 = s.start.trim().parse().unwrap_or(1);
    let digits: usize = s.digits.trim().parse().unwrap_or(1).clamp(1, 12);
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (stem, ext) = split_name(name);
            let counter = format!("{:0width$}", start + i as u64, width = digits);
            let mut out = s.mask.replace("[N]", stem).replace("[E]", ext).replace("[C]", &counter);
            if !s.find.is_empty() {
                out = out.replace(&s.find, &s.replace);
            }
            match s.case {
                CaseMode::Keep => out,
                CaseMode::Lower => out.to_lowercase(),
                CaseMode::Upper => out.to_uppercase(),
            }
        })
        .collect()
}

/// Prüft die neuen Namen. Rückgabe je Eintrag: `None` = in Ordnung, sonst der Grund.
/// Kollision heißt: ungültig, doppelt in der Liste oder ein fremdes Ziel existiert schon.
pub fn check(sources: &[PathBuf], new_names: &[String]) -> Vec<Option<String>> {
    sources
        .iter()
        .zip(new_names)
        .enumerate()
        .map(|(i, (src, new))| {
            if new.is_empty() || new == "." || new == ".." || new.contains('/') {
                return Some("ungültiger Name".to_string());
            }
            if new_names.iter().enumerate().any(|(j, other)| j != i && other == new) {
                return Some("Name kommt doppelt vor".to_string());
            }
            let target = src.with_file_name(new);
            // Existiert das Ziel und gehört es nicht selbst zu den umzubenennenden Dateien, ist es eine Kollision.
            if target != *src && target.symlink_metadata().is_ok() && !sources.contains(&target) {
                return Some("existiert schon".to_string());
            }
            None
        })
        .collect()
}

/// Benennt um. Erst alle geänderten Dateien auf eindeutige Zwischennamen, dann auf die Zielnamen.
/// Gibt die Anzahl umbenannter Dateien zurück.
pub fn apply(sources: &[PathBuf], new_names: &[String]) -> Result<usize, String> {
    let jobs: Vec<(&PathBuf, PathBuf)> = sources
        .iter()
        .zip(new_names)
        .filter(|(src, new)| src.file_name().is_some_and(|n| n.to_string_lossy() != **new))
        .map(|(src, new)| (src, src.with_file_name(new)))
        .collect();
    // Phase 1: Zwischennamen.
    let mut temps: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (n, (src, target)) in jobs.iter().enumerate() {
        let tmp = src.with_file_name(format!(".icren-{}-{n}.tmp", std::process::id()));
        if let Err(e) = fs::rename(src, &tmp) {
            // Zurückrollen, was schon umbenannt wurde.
            for (t, orig) in &temps {
                let _ = fs::rename(t, orig);
            }
            return Err(format!("{}: {e}", display(src)));
        }
        temps.push((tmp, (*src).clone()));
        let _ = target;
    }
    // Phase 2: Zielnamen.
    for ((tmp, _), (_, target)) in temps.iter().zip(&jobs) {
        fs::rename(tmp, target).map_err(|e| format!("{}: {e}", display(target)))?;
    }
    Ok(jobs.len())
}

/// Dateiname für Meldungen.
fn display(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn maske_zaehler_und_endung() {
        let s = Settings { mask: "Urlaub_[C][E]".into(), digits: "3".into(), start: "7".into(), ..Default::default() };
        assert_eq!(preview(&names(&["a.jpg", "b.JPG"]), &s), names(&["Urlaub_007.jpg", "Urlaub_008.JPG"]));
    }

    #[test]
    fn ersetzen_und_gross_klein() {
        let s = Settings { find: " ".into(), replace: "_".into(), case: CaseMode::Lower, ..Default::default() };
        assert_eq!(preview(&names(&["Mein Foto.PNG"]), &s), names(&["mein_foto.png"]));
    }

    #[test]
    fn versteckte_datei_hat_keine_endung() {
        assert_eq!(split_name(".bashrc"), (".bashrc", ""));
        assert_eq!(split_name("a.tar.gz"), ("a.tar", ".gz"));
    }

    #[test]
    fn vertauschen_geht() {
        let dir = std::env::temp_dir().join(format!("ic-ren-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a"), "A").unwrap();
        fs::write(dir.join("b"), "B").unwrap();
        let src = vec![dir.join("a"), dir.join("b")];
        let new = names(&["b", "a"]);
        assert!(check(&src, &new).iter().all(|c| c.is_none()));
        assert_eq!(apply(&src, &new).unwrap(), 2);
        assert_eq!(fs::read_to_string(dir.join("b")).unwrap(), "A");
        assert_eq!(fs::read_to_string(dir.join("a")).unwrap(), "B");
        // Doppelte Zielnamen werden erkannt.
        assert!(check(&src, &names(&["x", "x"])).iter().all(|c| c.is_some()));
        let _ = fs::remove_dir_all(&dir);
    }
}
