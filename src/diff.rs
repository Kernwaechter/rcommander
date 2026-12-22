//! Datei-Vergleich: zeilenweiser Diff zweier Textdateien für die Zwei-Spalten-Ansicht.
//!
//! Die eigentliche Differenzberechnung macht die Bibliothek `similar` (Myers-Algorithmus).
//! Dieses Modul macht daraus eine Tabelle aus Zeilenpaaren, wie man sie nebeneinander zeichnet:
//! links die alte, rechts die neue Datei, Änderungen als Paar, reine Einfügungen/Löschungen
//! mit leerer Gegenseite.

use similar::{DiffTag, TextDiff};
use std::path::Path;

/// Größte Datei, die wir vergleichen. Der Diff ist quadratisch im Worst Case, und die Ansicht
/// soll flüssig bleiben.
const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Art einer Zeile im Vergleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Zeile ist auf beiden Seiten gleich.
    Same,
    /// Zeile wurde geändert (links alt, rechts neu).
    Changed,
    /// Zeile gibt es nur links.
    Removed,
    /// Zeile gibt es nur rechts.
    Added,
}

/// Eine Zeile der Gegenüberstellung. `Some((Zeilennummer ab 1, Text))` je Seite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Art der Zeile.
    pub mark: Mark,
    /// Linke Seite.
    pub left: Option<(usize, String)>,
    /// Rechte Seite.
    pub right: Option<(usize, String)>,
}

/// Ergebnis eines Vergleichs.
#[derive(Clone, Debug, Default)]
pub struct Diff {
    /// Alle Zeilen in Anzeigereihenfolge.
    pub rows: Vec<Row>,
    /// Index der ersten Zeile jedes Änderungsblocks (für „nächster Unterschied“).
    pub starts: Vec<usize>,
    /// Anzahl links gelöschter Zeilen.
    pub removed: usize,
    /// Anzahl rechts neuer Zeilen.
    pub added: usize,
    /// Anzahl geänderter Zeilenpaare.
    pub changed: usize,
}

impl Diff {
    /// Sind beide Seiten identisch?
    pub fn identical(&self) -> bool {
        self.starts.is_empty()
    }
}

/// Tabs werden zu Leerzeichen und Zeilenende entfernt, damit die Spalten sauber ausgerichtet sind.
fn clean(s: &str) -> String {
    s.trim_end_matches(['\n', '\r']).replace('\t', "    ")
}

/// Vergleicht zwei Texte zeilenweise.
pub fn compare_text(old: &str, new: &str) -> Diff {
    let td = TextDiff::from_lines(old, new);
    // Zeilen selbst zerlegen – gleiche Aufteilung wie `from_lines`, aber mit direktem Indexzugriff.
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let mut d = Diff::default();
    for op in td.ops() {
        let (tag, or, nr) = op.as_tag_tuple();
        let start = d.rows.len();
        match tag {
            DiffTag::Equal => {
                for (i, j) in or.clone().zip(nr.clone()) {
                    d.rows.push(Row { mark: Mark::Same, left: Some((i + 1, clean(a[i]))), right: Some((j + 1, clean(b[j]))) });
                }
            }
            DiffTag::Delete => {
                for i in or {
                    d.rows.push(Row { mark: Mark::Removed, left: Some((i + 1, clean(a[i]))), right: None });
                    d.removed += 1;
                }
            }
            DiffTag::Insert => {
                for j in nr {
                    d.rows.push(Row { mark: Mark::Added, left: None, right: Some((j + 1, clean(b[j]))) });
                    d.added += 1;
                }
            }
            DiffTag::Replace => {
                // Gleich lange Anteile als Änderungspaare, der Rest als Löschung bzw. Einfügung.
                let n = or.len().max(nr.len());
                for k in 0..n {
                    let l = (k < or.len()).then(|| (or.start + k + 1, clean(a[or.start + k])));
                    let r = (k < nr.len()).then(|| (nr.start + k + 1, clean(b[nr.start + k])));
                    let mark = match (&l, &r) {
                        (Some(_), Some(_)) => {
                            d.changed += 1;
                            Mark::Changed
                        }
                        (Some(_), None) => {
                            d.removed += 1;
                            Mark::Removed
                        }
                        _ => {
                            d.added += 1;
                            Mark::Added
                        }
                    };
                    d.rows.push(Row { mark, left: l, right: r });
                }
            }
        }
        if tag != DiffTag::Equal && d.rows.len() > start {
            d.starts.push(start);
        }
    }
    d
}

/// Liest eine Textdatei für den Vergleich; Binärdateien und Riesendateien werden abgelehnt.
fn read(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("„{}“ ist keine Datei.", path.display()));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("„{}“ ist größer als 2 MiB – zu groß für den Vergleich.", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // NUL-Byte in den ersten 8 KiB ist das übliche Erkennungsmerkmal für Binärdaten.
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Err(format!("„{}“ ist keine Textdatei (Binärdaten).", path.display()));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Vergleicht zwei Dateien auf der Platte.
pub fn compare_files(left: &Path, right: &Path) -> Result<Diff, String> {
    Ok(compare_text(&read(left)?, &read(right)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gleich() {
        let d = compare_text("a\nb\n", "a\nb\n");
        assert!(d.identical());
        assert_eq!(d.rows.len(), 2);
    }

    #[test]
    fn aenderung_einfuegung_loeschung() {
        let d = compare_text("eins\nzwei\ndrei\nvier\n", "eins\nZWEI\ndrei\nvier\nfünf\n");
        assert_eq!(d.changed, 1);
        assert_eq!(d.added, 1);
        assert_eq!(d.removed, 0);
        assert_eq!(d.starts.len(), 2);
        assert_eq!(d.rows[1].mark, Mark::Changed);
        assert_eq!(d.rows[1].left, Some((2, "zwei".into())));
        assert_eq!(d.rows[1].right, Some((2, "ZWEI".into())));
        assert_eq!(d.rows[4].mark, Mark::Added);
        assert_eq!(d.rows[4].right, Some((5, "fünf".into())));
    }

    #[test]
    fn replace_mit_ungleicher_laenge() {
        let d = compare_text("a\nx\ny\nz\nb\n", "a\nq\nb\n");
        assert_eq!((d.changed, d.removed, d.added), (1, 2, 0));
    }

    #[test]
    fn binaer_wird_abgelehnt() {
        let p = std::env::temp_dir().join(format!("ic-diff-bin-{}", std::process::id()));
        std::fs::write(&p, [1u8, 0, 2]).unwrap();
        assert!(compare_files(&p, &p).is_err());
        let _ = std::fs::remove_file(&p);
    }
}
