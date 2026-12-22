//! Dateisystem-Zugriff: Ordner einlesen, sortieren, Größen/Datum/Rechte formatieren.
//!
//! Alles hier ist reine Logik ohne Oberfläche und deshalb leicht testbar.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Local};

/// Grobe Dateiart, bestimmt Symbol und Farbe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Archive,
    Document,
    Code,
    Text,
    Binary,
    Other,
}

/// Ein Eintrag in einem Ordner.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Voller Dateiname.
    pub name: String,
    /// Name ohne Endung (für die Namensspalte).
    pub stem: String,
    /// Endung ohne Punkt, bei Ordnern leer.
    pub ext: String,
    /// Voller Pfad.
    pub path: PathBuf,
    /// Ist ein Ordner (auch bei Symlink auf Ordner).
    pub is_dir: bool,
    /// Ist ein symbolischer Link.
    pub is_link: bool,
    /// Größe in Bytes (bei Ordnern 0).
    pub size: u64,
    /// Änderungszeit.
    pub modified: Option<SystemTime>,
    /// Unix-Rechte.
    pub mode: u32,
    /// Dateiart.
    pub kind: Kind,
}

/// Nach welcher Spalte sortiert wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortCol {
    Name,
    Ext,
    Size,
    Date,
}

/// Bestimmt die Dateiart aus der Endung.
fn kind_of(ext: &str, is_dir: bool) -> Kind {
    if is_dir {
        return Kind::Folder;
    }
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff" | "heic" | "avif" => Kind::Image,
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "m4v" => Kind::Video,
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" | "aac" => Kind::Audio,
        "zip" | "tar" | "gz" | "xz" | "bz2" | "zst" | "7z" | "rar" => Kind::Archive,
        "pdf" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "epub" => Kind::Document,
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "dart" | "swift" | "qml" | "sh" | "toml" | "json" | "yaml" | "yml" | "html" | "css" => Kind::Code,
        "txt" | "md" | "log" | "ini" | "conf" | "cfg" | "csv" => Kind::Text,
        "bin" | "exe" | "so" | "o" | "iso" | "img" => Kind::Binary,
        _ => Kind::Other,
    }
}

/// Liest einen Ordner ein. Versteckte Einträge (Punkt am Anfang) nur auf Wunsch.
pub fn read_dir(path: &Path, show_hidden: bool) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let p = item.path();
        let link_meta = fs::symlink_metadata(&p).ok();
        let is_link = link_meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
        // Bei Links zählt das Ziel (Größe, Ordner?); kaputte Links fallen auf den Link selbst zurück.
        let Some(meta) = fs::metadata(&p).ok().or(link_meta) else { continue };
        let is_dir = meta.is_dir();
        let (stem, ext) = if is_dir {
            (name.clone(), String::new())
        } else {
            match name.rfind('.') {
                Some(i) if i > 0 => (name[..i].to_string(), name[i + 1..].to_string()),
                _ => (name.clone(), String::new()),
            }
        };
        out.push(Entry {
            kind: kind_of(&ext, is_dir),
            name,
            stem,
            ext,
            path: p,
            is_dir,
            is_link,
            size: if is_dir { 0 } else { meta.len() },
            modified: meta.modified().ok(),
            mode: meta.permissions().mode(),
        });
    }
    Ok(out)
}

/// Sortiert die Einträge: Ordner immer zuerst, danach nach Spalte.
pub fn sort(entries: &mut [Entry], col: SortCol, ascending: bool) {
    entries.sort_by(|a, b| {
        use std::cmp::Ordering;
        // Ordner stehen immer oben, unabhängig von Richtung.
        match (a.is_dir, b.is_dir) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
        let ord = match col {
            SortCol::Name => by_name(),
            SortCol::Ext => a.ext.to_lowercase().cmp(&b.ext.to_lowercase()).then_with(by_name),
            SortCol::Size => a.size.cmp(&b.size).then_with(by_name),
            SortCol::Date => a.modified.cmp(&b.modified).then_with(by_name),
        };
        if ascending { ord } else { ord.reverse() }
    });
}

/// Zahl mit Tausenderpunkten, z. B. 19968 → "19.968".
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Lesbare Größe mit deutschem Komma, z. B. "19,5 KiB".
pub fn human_size(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u]).replace('.', ",")
    }
}

/// Datum im Format "14.12.26 16:03" (lokale Zeit).
pub fn format_date(t: Option<SystemTime>) -> String {
    match t {
        Some(t) => DateTime::<Local>::from(t).format("%d.%m.%y %H:%M").to_string(),
        None => String::new(),
    }
}

/// Rechte als "drwxr-xr-x".
pub fn attr_string(mode: u32, is_dir: bool, is_link: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_link { 'l' } else if is_dir { 'd' } else { '-' });
    for (bit, ch) in [(0o400, 'r'), (0o200, 'w'), (0o100, 'x'), (0o040, 'r'), (0o020, 'w'), (0o010, 'x'), (0o004, 'r'), (0o002, 'w'), (0o001, 'x')] {
        s.push(if mode & bit != 0 { ch } else { '-' });
    }
    s
}

/// Freier und gesamter Platz des Dateisystems, auf dem `path` liegt.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    let st = rustix::fs::statvfs(path).ok()?;
    let frsize = st.f_frsize;
    Some((st.f_bavail * frsize, st.f_blocks * frsize))
}

/// Ein Ort in der Schnellzugriffsleiste.
#[derive(Clone, Debug)]
pub struct Place {
    /// Anzeigename.
    pub label: String,
    /// Zielordner.
    pub path: PathBuf,
    /// Symbol.
    pub icon: crate::icons::Icon,
}

/// Sammelt die Orte: Home, XDG-Ordner (soweit vorhanden), Wurzel.
pub fn places() -> Vec<Place> {
    use crate::icons::Icon;
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
    let mut out = vec![Place { label: "Home".into(), path: home.clone(), icon: Icon::Home }];
    // ~/.config/user-dirs.dirs enthält die (ggf. übersetzten) Ordnernamen.
    let dirs = fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    let wanted = [
        ("XDG_DESKTOP_DIR", Icon::Desktop),
        ("XDG_DOCUMENTS_DIR", Icon::Doc),
        ("XDG_DOWNLOAD_DIR", Icon::Download),
        ("XDG_PICTURES_DIR", Icon::Image),
        ("XDG_MUSIC_DIR", Icon::Music),
        ("XDG_VIDEOS_DIR", Icon::Video),
    ];
    for (key, icon) in wanted {
        let Some(line) = dirs.lines().find(|l| l.starts_with(key)) else { continue };
        let Some(val) = line.split('=').nth(1) else { continue };
        let val = val.trim().trim_matches('"').replace("$HOME", &home.to_string_lossy());
        let p = PathBuf::from(val);
        if p != home && p.is_dir() {
            let label = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(Place { label, path: p, icon });
        }
    }
    out.push(Place { label: "/".into(), path: PathBuf::from("/"), icon: Icon::Drive });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tausenderpunkte() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(19968), "19.968");
        assert_eq!(thousands(1234567), "1.234.567");
    }

    #[test]
    fn groessen() {
        assert_eq!(human_size(6), "6 B");
        assert_eq!(human_size(19968), "19,5 KiB");
    }

    #[test]
    fn rechte() {
        assert_eq!(attr_string(0o755, true, false), "drwxr-xr-x");
        assert_eq!(attr_string(0o644, false, false), "-rw-r--r--");
    }
}
