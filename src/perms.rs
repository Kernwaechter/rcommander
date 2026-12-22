//! Rechte ändern (chmod/chown): Logik ohne Oberfläche, damit sie sich testen lässt.
//!
//! Besitzer und Gruppe werden über `/etc/passwd` und `/etc/group` aufgelöst (Name oder Zahl);
//! das reicht für Alltag und vermeidet eine libc-Abhängigkeit. Ändern darf ein normaler Benutzer
//! nur die Rechte eigener Dateien und die Gruppe auf eine seiner Gruppen – alles andere meldet
//! das System als „Operation not permitted“, und genau diese Meldung zeigen wir an.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Bits der Rechte-Tabelle: (Maske, Beschriftung) für Besitzer, Gruppe, Andere × Lesen, Schreiben, Ausführen.
pub const GRID: [[u32; 3]; 3] = [[0o400, 0o200, 0o100], [0o040, 0o020, 0o010], [0o004, 0o002, 0o001]];
/// Sonderbits: setuid, setgid, Sticky.
pub const SPECIAL: [(u32, &str); 3] = [(0o4000, "SetUID"), (0o2000, "SetGID"), (0o1000, "Sticky")];

/// Rechte als `rwxr-xr-x`-Text (mit s/S/t/T für Sonderbits, wie `ls -l`).
pub fn mode_string(mode: u32) -> String {
    let mut s = String::new();
    for (i, row) in GRID.iter().enumerate() {
        s.push(if mode & row[0] != 0 { 'r' } else { '-' });
        s.push(if mode & row[1] != 0 { 'w' } else { '-' });
        // Sonderbit der Gruppe i: setuid (Besitzer), setgid (Gruppe), sticky (Andere) – ersetzt das x.
        let special = mode & SPECIAL[i].0 != 0;
        let (small, big) = if i == 2 { ('t', 'T') } else { ('s', 'S') };
        s.push(match (mode & row[2] != 0, special) {
            (true, true) => small,
            (false, true) => big,
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    s
}

/// Aktuelle Rechte (nur die unteren 12 Bits) ohne Symlinks zu folgen.
pub fn mode_of(path: &Path) -> Option<u32> {
    fs::symlink_metadata(path).ok().map(|m| m.mode() & 0o7777)
}

/// Besitzer- und Gruppenname (oder die Zahl, wenn es keinen Namen gibt).
pub fn owner_names(path: &Path) -> Option<(String, String)> {
    let m = fs::symlink_metadata(path).ok()?;
    let user = lookup_name(&fs::read_to_string("/etc/passwd").unwrap_or_default(), m.uid()).unwrap_or_else(|| m.uid().to_string());
    let group = lookup_name(&fs::read_to_string("/etc/group").unwrap_or_default(), m.gid()).unwrap_or_else(|| m.gid().to_string());
    Some((user, group))
}

/// Sucht in einer passwd-/group-artigen Datei (`name:x:id:…`) den Namen zu einer ID.
pub fn lookup_name(table: &str, id: u32) -> Option<String> {
    table.lines().find_map(|l| {
        let mut f = l.split(':');
        let name = f.next()?;
        let _ = f.next()?;
        (f.next()?.parse::<u32>().ok()? == id).then(|| name.to_string())
    })
}

/// Sucht die ID zu einem Namen; reine Zahlen gelten als ID.
pub fn lookup_id(table: &str, who: &str) -> Option<u32> {
    if let Ok(n) = who.trim().parse::<u32>() {
        return Some(n);
    }
    table.lines().find_map(|l| {
        let mut f = l.split(':');
        let name = f.next()?;
        let _ = f.next()?;
        let id = f.next()?.parse::<u32>().ok()?;
        (name == who.trim()).then_some(id)
    })
}

/// Auftrag: neue Rechte und/oder neuer Besitzer/Gruppe, optional rekursiv.
pub struct Change {
    /// Neue Rechte (`None` = nicht ändern).
    pub mode: Option<u32>,
    /// Neuer Besitzer (Name oder Zahl), `None` = unverändert.
    pub owner: Option<String>,
    /// Neue Gruppe, `None` = unverändert.
    pub group: Option<String>,
    /// In Ordner hinein wiederholen?
    pub recursive: bool,
}

/// Wendet die Änderung auf alle Pfade an. Rückgabe: Anzahl bearbeiteter Einträge oder die erste Fehlermeldung.
pub fn apply(paths: &[PathBuf], c: &Change) -> Result<usize, String> {
    let uid = match &c.owner {
        Some(o) => Some(lookup_id(&fs::read_to_string("/etc/passwd").unwrap_or_default(), o).ok_or(format!("Benutzer „{o}“ gibt es nicht"))?),
        None => None,
    };
    let gid = match &c.group {
        Some(g) => Some(lookup_id(&fs::read_to_string("/etc/group").unwrap_or_default(), g).ok_or(format!("Gruppe „{g}“ gibt es nicht"))?),
        None => None,
    };
    let mut count = 0;
    for p in paths {
        count += one(p, c, uid, gid)?;
    }
    Ok(count)
}

/// Ein Eintrag (und bei Bedarf alles darunter). Symlinks bekommen nie chmod (es würde das Ziel ändern).
fn one(path: &Path, c: &Change, uid: Option<u32>, gid: Option<u32>) -> Result<usize, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let is_link = meta.file_type().is_symlink();
    if let Some(mode) = c.mode
        && !is_link
    {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if uid.is_some() || gid.is_some() {
        rustix::fs::chown(path, uid.map(rustix::fs::Uid::from_raw), gid.map(rustix::fs::Gid::from_raw)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let mut n = 1;
    if c.recursive && meta.is_dir() && !is_link {
        let rd = fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        for e in rd.flatten() {
            n += one(&e.path(), c, uid, gid)?;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rwx_text() {
        assert_eq!(mode_string(0o755), "rwxr-xr-x");
        assert_eq!(mode_string(0o640), "rw-r-----");
        assert_eq!(mode_string(0o4755), "rwsr-xr-x");
        assert_eq!(mode_string(0o1777), "rwxrwxrwt");
        assert_eq!(mode_string(0o4644), "rwSr--r--");
    }

    #[test]
    fn namen_und_ids() {
        let t = "root:x:0:0:root:/root:/bin/bash\nvolker:x:1000:1000::/home/volker:/bin/bash\n";
        assert_eq!(lookup_name(t, 1000).as_deref(), Some("volker"));
        assert_eq!(lookup_id(t, "volker"), Some(1000));
        assert_eq!(lookup_id(t, "42"), Some(42));
        assert_eq!(lookup_id(t, "gibtsnicht"), None);
    }

    #[test]
    fn chmod_rekursiv() {
        let dir = std::env::temp_dir().join(format!("ic-perm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/a.txt"), "x").unwrap();
        let c = Change { mode: Some(0o750), owner: None, group: None, recursive: true };
        assert_eq!(apply(std::slice::from_ref(&dir), &c).unwrap(), 3);
        assert_eq!(mode_of(&dir.join("sub/a.txt")), Some(0o750));
        assert_eq!(mode_of(&dir), Some(0o750));
        // Nicht rekursiv: nur der Ordner selbst.
        let c2 = Change { mode: Some(0o700), owner: None, group: None, recursive: false };
        assert_eq!(apply(std::slice::from_ref(&dir), &c2).unwrap(), 1);
        assert_eq!(mode_of(&dir.join("sub/a.txt")), Some(0o750));
        // Unbekannter Benutzer wird gemeldet.
        let c3 = Change { mode: None, owner: Some("gibt-es-nicht-xyz".into()), group: None, recursive: false };
        assert!(apply(std::slice::from_ref(&dir), &c3).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
