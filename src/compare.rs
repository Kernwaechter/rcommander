//! Verzeichnisvergleich: Welche Einträge der beiden Panels unterscheiden sich?
//!
//! Regeln (wie im klassischen Commander, ohne Inhaltsvergleich):
//! - Nur auf einer Seite vorhanden → dort markieren.
//! - Auf beiden Seiten Dateien mit verschiedener Änderungszeit → die neuere markieren;
//!   bei gleicher Zeit, aber anderer Größe → beide.
//! - Ordner auf beiden Seiten gelten als gleich; Ordner gegen Datei → beide.

use std::collections::{HashMap, HashSet};

use crate::fsops::Entry;

/// Liefert die zu markierenden Namen für (links, rechts).
pub fn diff(left: &[Entry], right: &[Entry]) -> (HashSet<String>, HashSet<String>) {
    let r_by: HashMap<&str, &Entry> = right.iter().map(|e| (e.name.as_str(), e)).collect();
    let l_by: HashMap<&str, &Entry> = left.iter().map(|e| (e.name.as_str(), e)).collect();
    let (mut ml, mut mr) = (HashSet::new(), HashSet::new());
    for l in left {
        match r_by.get(l.name.as_str()) {
            None => {
                ml.insert(l.name.clone());
            }
            Some(r) => {
                if l.is_dir != r.is_dir {
                    ml.insert(l.name.clone());
                    mr.insert(r.name.clone());
                } else if !l.is_dir {
                    match (l.modified, r.modified) {
                        (Some(a), Some(b)) if a > b => {
                            ml.insert(l.name.clone());
                        }
                        (Some(a), Some(b)) if a < b => {
                            mr.insert(r.name.clone());
                        }
                        _ if l.size != r.size => {
                            ml.insert(l.name.clone());
                            mr.insert(r.name.clone());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    for r in right {
        if !l_by.contains_key(r.name.as_str()) {
            mr.insert(r.name.clone());
        }
    }
    (ml, mr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsops::Kind;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    fn e(name: &str, size: u64, secs: u64, dir: bool) -> Entry {
        Entry {
            name: name.into(),
            stem: name.into(),
            ext: String::new(),
            path: PathBuf::from(name),
            is_dir: dir,
            is_link: false,
            size,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)),
            mode: 0,
            kind: Kind::Folder,
        }
    }

    #[test]
    fn einzel_neuer_und_groesse() {
        let l = vec![e("nur_links", 1, 1, false), e("neu_links", 5, 20, false), e("alt_links", 5, 10, false), e("gleichzeit", 3, 5, false), e("ordner", 0, 1, true)];
        let r = vec![e("neu_links", 5, 10, false), e("alt_links", 5, 20, false), e("gleichzeit", 4, 5, false), e("ordner", 0, 9, true), e("nur_rechts", 1, 1, false)];
        let (ml, mr) = diff(&l, &r);
        let mut a: Vec<_> = ml.into_iter().collect();
        a.sort();
        let mut b: Vec<_> = mr.into_iter().collect();
        b.sort();
        assert_eq!(a, vec!["gleichzeit", "neu_links", "nur_links"]);
        assert_eq!(b, vec!["alt_links", "gleichzeit", "nur_rechts"]);
    }
}
