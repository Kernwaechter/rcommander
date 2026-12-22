//! Dateisuche (Alt+F7): Namensmuster mit `*` und `?`, optional Text im Dateiinhalt.
//!
//! Die Suche läuft rekursiv in einem Hintergrund-Thread und folgt keinen Symlinks auf Ordner,
//! damit sie nicht in Schleifen gerät. Die Trefferzahl ist gedeckelt, damit die Oberfläche
//! bei einer Suche in `/` nicht mit hunderttausenden Zeilen erstickt.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Mehr Treffer als das werden nicht gesammelt.
pub const MAX_HITS: usize = 2000;
/// Dateien über dieser Größe werden bei der Inhaltssuche übersprungen.
const MAX_CONTENT_SIZE: u64 = 20 * 1024 * 1024;

/// Ein Treffer.
#[derive(Clone, Debug)]
pub struct Hit {
    /// Vollständiger Pfad.
    pub path: PathBuf,
    /// Ist es ein Ordner?
    pub is_dir: bool,
}

/// Suchauftrag.
#[derive(Clone)]
pub struct Query {
    /// Wurzelordner der Suche.
    pub root: PathBuf,
    /// Namensmuster (leer = alle Namen).
    pub name: String,
    /// Text, der in der Datei vorkommen muss (leer = egal).
    pub content: String,
}

/// Passt `name` auf das Muster? Ohne Joker gilt „enthält“; Groß-/Kleinschreibung ist egal.
pub fn name_matches(pattern: &str, name: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    if !p.iter().any(|c| *c == '*' || *c == '?') {
        let (ps, ns): (String, String) = (p.iter().collect(), n.iter().collect());
        return ns.contains(&ps);
    }
    glob(&p, &n)
}

/// Klassischer Joker-Vergleich (`*` = beliebig viel, `?` = genau ein Zeichen), iterativ mit Rücksprung.
fn glob(p: &[char], n: &[char]) -> bool {
    let (mut pi, mut ni) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Enthält die Datei den Text? Binärdateien (NUL in den ersten 8 KiB) zählen nicht.
fn file_contains(path: &Path, needle_lower: &str) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    if meta.len() > MAX_CONTENT_SIZE {
        return false;
    }
    let Ok(mut f) = fs::File::open(path) else { return false };
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() || buf.iter().take(8192).any(|b| *b == 0) {
        return false;
    }
    String::from_utf8_lossy(&buf).to_lowercase().contains(needle_lower)
}

/// Führt die Suche aus. Rückgabe: Treffer und ob bei `MAX_HITS` abgebrochen wurde.
pub fn run(q: &Query, cancel: &AtomicBool) -> (Vec<Hit>, bool) {
    let mut hits = Vec::new();
    let needle = q.content.to_lowercase();
    let mut stack = vec![q.root.clone()];
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            let Ok(ft) = e.file_type() else { continue };
            let is_dir = ft.is_dir();
            if is_dir {
                stack.push(path.clone());
            }
            let name_ok = name_matches(&q.name, &e.file_name().to_string_lossy());
            // Mit Inhaltssuche kommen nur Dateien in Frage.
            let hit = if needle.is_empty() { name_ok } else { name_ok && ft.is_file() && file_contains(&path, &needle) };
            if hit {
                hits.push(Hit { path, is_dir });
                if hits.len() >= MAX_HITS {
                    return (hits, true);
                }
            }
        }
    }
    (hits, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joker() {
        assert!(name_matches("*.txt", "Notizen.TXT"));
        assert!(name_matches("n?tizen*", "notizen.txt"));
        assert!(name_matches("zen", "notizen.txt"));
        assert!(!name_matches("*.rs", "notizen.txt"));
        assert!(name_matches("", "irgendwas"));
    }

    #[test]
    fn sucht_rekursiv_mit_inhalt() {
        let root = std::env::temp_dir().join(format!("ic-search-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/x.txt"), "Hallo Welt").unwrap();
        fs::write(root.join("a/y.txt"), "nichts").unwrap();
        let cancel = AtomicBool::new(false);
        let (alle, _) = run(&Query { root: root.clone(), name: "*.txt".into(), content: String::new() }, &cancel);
        assert_eq!(alle.len(), 2);
        let (mit, _) = run(&Query { root: root.clone(), name: "*.txt".into(), content: "welt".into() }, &cancel);
        assert_eq!(mit.len(), 1);
        assert!(mit[0].path.ends_with("a/b/x.txt"));
        let _ = fs::remove_dir_all(&root);
    }
}
