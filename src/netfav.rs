//! Gemerkte Netzlaufwerke: Verbindungsdaten ohne Passwort in `~/.config/rcommander/netzlaufwerke.txt`.
//! Ein Eintrag pro Zeile: `proto<TAB>server<TAB>benutzer<TAB>pfad`. Klartext, von Hand pflegbar.
//! Passwörter werden bewusst nie gespeichert (Schlüssel-Login bzw. GVfs/Schlüsselbund übernehmen das).

use std::fs;
use std::path::PathBuf;

use crate::netmount::Proto;

/// Eine gemerkte Verbindung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub proto: Proto,
    pub host: String,
    pub user: String,
    pub path: String,
}

impl Saved {
    /// Anzeigename, z. B. `sftp://volker@server/home`.
    pub fn label(&self) -> String {
        crate::netmount::build_url(self.proto, &self.host, &self.user, &self.path)
    }
}

/// Pfad der Datei mit den gemerkten Netzwerkverbindungen (im Konfigurationsordner).
fn datei() -> Option<PathBuf> {
    Some(crate::look::config_dir()?.join("netzlaufwerke.txt"))
}

/// Liest die gemerkten Verbindungen; fehlende Datei ergibt eine leere Liste.
pub fn laden() -> Vec<Saved> {
    datei().and_then(|p| fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default()
}

/// Parst den Dateiinhalt: pro Zeile `protokoll<TAB>server<TAB>benutzer<TAB>pfad`; leere Zeilen und `#`-Kommentare werden übersprungen.
pub fn parse(text: &str) -> Vec<Saved> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t');
            let key = f.next()?;
            let proto = Proto::ALLE.into_iter().find(|p| p.key() == key)?;
            let host = f.next()?.to_string();
            if host.is_empty() {
                return None;
            }
            Some(Saved { proto, host, user: f.next().unwrap_or("").to_string(), path: f.next().unwrap_or("").to_string() })
        })
        .collect()
}

/// Schreibt die Liste. Passwörter werden bewusst nie gespeichert. Fehler beim Schreiben sind nicht kritisch und werden ignoriert.
pub fn speichern(liste: &[Saved]) {
    let Some(pfad) = datei() else { return };
    if let Some(dir) = pfad.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let text: String = liste.iter().map(|s| format!("{}\t{}\t{}\t{}\n", s.proto.key(), s.host, s.user, s.path)).collect();
    let _ = fs::write(pfad, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rundreise() {
        let s = Saved { proto: Proto::Smb, host: "nas".into(), user: "".into(), path: "freigabe/x".into() };
        let text = format!("{}\t{}\t{}\t{}\n", s.proto.key(), s.host, s.user, s.path);
        assert_eq!(parse(&text), vec![s]);
        assert!(parse("# x\nfoo\tbar\n\nsftp\t\t\t\n").is_empty());
    }
}
