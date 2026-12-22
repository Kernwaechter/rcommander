//! Sync-Zubehör ohne Oberfläche: Ausschlussmuster (z. B. Rusts `target/`), gemerkte Einstellungen
//! pro Ordnerpaar, Verlauf der Läufe und Export des Plans als Textdatei.
//!
//! Alles liegt als Klartext unter `~/.config/rcommander/` bzw. `~/.local/state/rcommander/`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::sync::{Action, Entry, Mode, Reason};

/// Fertige Ausschlüsse zum Anklicken: (Anzeigename, Beschreibung). Die Position ist das Bit in [`Excludes::presets`].
pub const PRESETS: [(&str, &str); 3] = [
    ("Rust target/", "Ordner „target“, in dessen Elternordner eine Cargo.toml liegt"),
    ("node_modules/", "Ordner „node_modules“"),
    (".git/", "Git-Verzeichnisse"),
];

/// Ausschlüsse: ausgewählte Fertig-Muster plus freie Muster.
///
/// Freie Muster stehen getrennt durch Komma oder Zeilenumbruch. Ein Muster ohne `/` passt auf den
/// Namen in jeder Tiefe (`*.tmp`, `build`), mit `/` am Ende nur auf Ordner (`cache/`), mit `/` in der
/// Mitte oder am Anfang auf den Pfad ab der Wurzel (`src/gen`, `/dist`). `*` und `?` sind Platzhalter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Excludes {
    pub presets: u8,
    pub custom: String,
}

impl Excludes {
    /// Ob die Vorlage Nummer `i` (Index in [`PRESETS`]) eingeschaltet ist.
    pub fn preset(&self, i: usize) -> bool {
        self.presets & (1 << i) != 0
    }

    /// Schaltet die Vorlage Nummer `i` um.
    pub fn toggle_preset(&mut self, i: usize) {
        self.presets ^= 1 << i;
    }

    /// Kompiliert die Muster für den Scan.
    pub fn compile(&self) -> Matcher {
        let pats = self
            .custom
            .split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(|s| {
                let dir_only = s.ends_with('/');
                let body = s.trim_end_matches('/');
                let anchored = body.starts_with('/') || body.contains('/');
                Pat { glob: body.trim_start_matches('/').to_string(), dir_only, anchored }
            })
            .filter(|p| !p.glob.is_empty())
            .collect();
        Matcher { rust_target: self.preset(0), node_modules: self.preset(1), git: self.preset(2), pats }
    }

    /// Kurzbeschreibung für Plan-Export und Verlauf.
    pub fn describe(&self) -> String {
        let mut v: Vec<String> = PRESETS.iter().enumerate().filter(|(i, _)| self.preset(*i)).map(|(_, (n, _))| n.to_string()).collect();
        v.extend(self.custom.split([',', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(String::from));
        if v.is_empty() { "keine".into() } else { v.join(", ") }
    }
}

/// Ein einzelnes Ausschlussmuster: Glob, ob es nur Ordner betrifft (`name/`) und ob es am Ordnerstamm verankert ist (`/name`).
#[derive(Clone, Debug)]
struct Pat {
    glob: String,
    dir_only: bool,
    anchored: bool,
}

/// Kompilierte Ausschlüsse.
#[derive(Clone, Debug, Default)]
pub struct Matcher {
    rust_target: bool,
    node_modules: bool,
    git: bool,
    pats: Vec<Pat>,
}

impl Matcher {
    /// Ist der Eintrag ausgeschlossen? `rel` ist der Pfad ab der Wurzel, `parent_abs` der Elternordner auf der Platte.
    pub fn excluded(&self, rel: &Path, is_dir: bool, parent_abs: &Path) -> bool {
        let Some(name) = rel.file_name().and_then(|n| n.to_str()) else { return false };
        if is_dir {
            if self.rust_target && name == "target" && parent_abs.join("Cargo.toml").is_file() {
                return true;
            }
            if self.node_modules && name == "node_modules" {
                return true;
            }
            if self.git && name == ".git" {
                return true;
            }
        }
        if self.pats.is_empty() {
            return false;
        }
        let rel_str = rel.to_string_lossy();
        self.pats.iter().any(|p| {
            if p.dir_only && !is_dir {
                return false;
            }
            if p.anchored { wildcard(&p.glob, &rel_str) } else { wildcard(&p.glob, name) }
        })
    }
}

/// Einfacher Platzhaltervergleich: `*` = beliebig viele Zeichen (auch `/` bei Pfadmustern), `?` = genau eines.
fn wildcard(pat: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pat.chars().collect(), text.chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Optionen für den Scan.
#[derive(Clone, Debug, Default)]
pub struct ScanOpts {
    pub include_hidden: bool,
    /// Gründlich: auch bei gleicher Größe und Zeit den Inhalt vergleichen (findet stille Beschädigungen, dauert länger).
    pub deep: bool,
    pub excludes: Excludes,
}

// ---------------------------------------------------------------------------------------------
// Profile pro Ordnerpaar

/// Gemerkte Einstellungen eines Ordnerpaars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub mode: Mode,
    pub delete_extra: bool,
    pub hidden: bool,
    pub deep: bool,
    pub excludes: Excludes,
}

/// Ordner für Profile (zentrale Konfiguration, siehe [`crate::look::config_dir`]).
fn config_dir() -> Option<PathBuf> {
    crate::look::config_dir()
}

/// Ordner für den Verlauf: im portablen Modus `config/state`, sonst `$XDG_STATE_HOME/rcommander` (Standard `~/.local/state/rcommander`).
fn state_dir() -> Option<PathBuf> {
    if crate::look::is_portable() {
        return Some(crate::look::config_dir()?.join("state"));
    }
    let basis = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(basis.join("rcommander"))
}

/// Kurzschlüssel des Sync-Modus für die Profildatei.
fn mode_key(m: Mode) -> &'static str {
    match m {
        Mode::Both => "both",
        Mode::LeftToRight => "ltr",
        Mode::RightToLeft => "rtl",
    }
}

/// Entfernt Tabulatoren und Zeilenumbrüche, damit ein Wert in eine Tabellenzeile passt.
fn clean(s: &str) -> String {
    s.replace(['\t', '\r'], " ").replace('\n', ",")
}

/// Kodiert ein Profil als eine tabulatorgetrennte Zeile der Profildatei.
fn encode_line(key: &str, p: &Profile) -> String {
    format!("{}\t{}\t{}\t{}\t{}\t{}\n", clean(key), mode_key(p.mode), u8::from(p.delete_extra) | u8::from(p.hidden) << 1 | u8::from(p.deep) << 2, p.excludes.presets, clean(&p.excludes.custom), "")
}

/// Gegenstück zu [`encode_line`]; fehlerhafte Zeilen ergeben `None` und werden übersprungen.
fn decode_line(line: &str) -> Option<(String, Profile)> {
    let mut f = line.split('\t');
    let key = f.next()?.to_string();
    let mode = match f.next()? {
        "both" => Mode::Both,
        "ltr" => Mode::LeftToRight,
        "rtl" => Mode::RightToLeft,
        _ => return None,
    };
    let flags: u8 = f.next()?.parse().ok()?;
    let presets: u8 = f.next()?.parse().ok()?;
    let custom = f.next().unwrap_or("").to_string();
    Some((key, Profile { mode, delete_extra: flags & 1 != 0, hidden: flags & 2 != 0, deep: flags & 4 != 0, excludes: Excludes { presets, custom } }))
}

/// Schlüssel für ein Ordnerpaar (links, rechts), getrennt durch das Unit-Separator-Zeichen.
fn pair_key(left: &Path, right: &Path) -> String {
    format!("{}\u{1f}{}", left.display(), right.display())
}

/// Schlüssel für die zuletzt benutzten Ausschlüsse (Vorgabe für neue Paare).
const LAST: &str = "*";

/// Liest alle gespeicherten Profile (Schlüssel, Profil).
fn read_all() -> Vec<(String, Profile)> {
    config_dir()
        .and_then(|d| fs::read_to_string(d.join("sync-profile.txt")).ok())
        .map(|t| t.lines().filter_map(decode_line).collect())
        .unwrap_or_default()
}

/// Gemerkte Einstellungen für genau dieses Ordnerpaar; sonst die zuletzt benutzten Ausschlüsse als Vorgabe.
pub fn laden(left: &Path, right: &Path) -> Profile {
    let all = read_all();
    let key = pair_key(left, right);
    if let Some((_, p)) = all.iter().find(|(k, _)| *k == key) {
        return p.clone();
    }
    let last = all.into_iter().find(|(k, _)| k == LAST).map(|(_, p)| p);
    Profile {
        mode: Mode::Both,
        delete_extra: false,
        hidden: last.as_ref().is_some_and(|p| p.hidden),
        deep: false,
        excludes: last.map(|p| p.excludes).unwrap_or_else(|| Excludes { presets: 1, custom: String::new() }),
    }
}

/// Merkt die Einstellungen für das Ordnerpaar (und die Ausschlüsse als Vorgabe für neue Paare).
pub fn speichern(left: &Path, right: &Path, p: &Profile) {
    let Some(dir) = config_dir() else { return };
    let key = pair_key(left, right);
    let mut all = read_all();
    all.retain(|(k, _)| *k != key && k != LAST);
    all.push((key, p.clone()));
    all.push((LAST.into(), p.clone()));
    // Älteste Paare verwerfen, damit die Datei nicht endlos wächst.
    if all.len() > 200 {
        let drop = all.len() - 200;
        all.drain(..drop);
    }
    let text: String = all.iter().map(|(k, p)| encode_line(k, p)).collect();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("sync-profile.txt"), text);
}

// ---------------------------------------------------------------------------------------------
// Verlauf und Plan-Export

/// Hängt eine Zeile an den Verlauf an (jeweils mit Zeitstempel).
pub fn verlauf_anhaengen(zeile: &str) {
    use std::io::Write;
    let Some(dir) = state_dir() else { return };
    let _ = fs::create_dir_all(&dir);
    let stamp = chrono::Local::now().format("%d.%m.%Y %H:%M:%S");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("sync-verlauf.txt")) {
        let _ = writeln!(f, "{stamp}  {}", zeile.replace('\n', " "));
    }
}

/// Die letzten `max` Verlaufszeilen, neueste zuerst.
pub fn verlauf_laden(max: usize) -> Vec<String> {
    let text = state_dir().and_then(|d| fs::read_to_string(d.join("sync-verlauf.txt")).ok()).unwrap_or_default();
    text.lines().rev().take(max).map(String::from).collect()
}

/// Der Plan als lesbarer Text: Kopf, Zusammenfassung, dann eine Zeile je geplanter Aktion.
pub fn plan_text(left: &Path, right: &Path, mode: Mode, opts: &ScanOpts, entries: &[Entry]) -> String {
    use std::fmt::Write;
    let sum = crate::sync::summarize(entries);
    let mut s = String::new();
    let _ = writeln!(s, "Sync-Plan vom {}", chrono::Local::now().format("%d.%m.%Y %H:%M:%S"));
    let _ = writeln!(s, "Links:   {}\nRechts:  {}\nModus:   {}", left.display(), right.display(), mode.name());
    let _ = writeln!(s, "Ausgeschlossen: {}\nGründlicher Vergleich: {}", opts.excludes.describe(), if opts.deep { "ja" } else { "nein" });
    let _ = writeln!(
        s,
        "\nLinks → Rechts: {}   Rechts → Links: {}   Papierkorb: {}\n",
        sum.to_right,
        sum.to_left,
        sum.delete_right + sum.delete_left
    );
    for e in entries {
        let (mark, note) = match (e.action, e.reason) {
            (_, Reason::Equal) => continue,
            (Action::CopyRight, _) => ("→ kopieren nach rechts ", ""),
            (Action::CopyLeft, _) => ("← kopieren nach links  ", ""),
            (Action::DeleteRight, _) => ("✕ rechts löschen      ", ""),
            (Action::DeleteLeft, _) => ("✕ links löschen       ", ""),
            (Action::Skip, Reason::RightNewer | Reason::LeftNewer) => ("⊘ Ziel neuer, bleibt  ", ""),
            (Action::Skip, Reason::DifferentSize | Reason::DifferentContent | Reason::TypeMismatch) => ("⚠ Konflikt            ", ""),
            (Action::Skip, Reason::NameClash) => ("⚠ Namenskollision FAT ", ""),
            (Action::Skip, Reason::NameInvalid) => ("⚠ Name auf FAT unzulässig", ""),
            (Action::Skip, _) => ("⊘ ignoriert           ", ""),
        };
        let _ = writeln!(s, "{mark}{}{}{note}", e.rel.display(), if e.is_dir { "/" } else { "" });
    }
    s
}

/// Schreibt den Plan in den Zustandsordner und gibt den Pfad zurück.
pub fn plan_speichern(text: &str) -> Result<PathBuf, String> {
    let dir = state_dir().ok_or("Kein Zustandsordner gefunden.")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("sync-plan-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let path = dir.join(name);
    fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platzhalter() {
        assert!(wildcard("*.tmp", "a.tmp"));
        assert!(!wildcard("*.tmp", "a.tmp.x"));
        assert!(wildcard("a?c", "abc"));
        assert!(wildcard("src/*/gen", "src/x/y/gen"));
        assert!(!wildcard("build", "rebuild"));
    }

    #[test]
    fn rust_target_nur_neben_cargo_toml() {
        let base = std::env::temp_dir().join(format!("rc-excl-{}", std::process::id()));
        let proj = base.join("proj");
        let other = base.join("other");
        fs::create_dir_all(&proj).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(proj.join("Cargo.toml"), "").unwrap();
        let m = Excludes { presets: 1, custom: String::new() }.compile();
        assert!(m.excluded(Path::new("proj/target"), true, &proj));
        assert!(!m.excluded(Path::new("other/target"), true, &other));
        assert!(!m.excluded(Path::new("proj/target"), false, &proj));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn freie_muster() {
        let m = Excludes { presets: 0, custom: "*.tmp, cache/\n/dist, src/gen".into() }.compile();
        let p = Path::new("/x");
        assert!(m.excluded(Path::new("a/b.tmp"), false, p));
        assert!(m.excluded(Path::new("a/cache"), true, p));
        assert!(!m.excluded(Path::new("a/cache"), false, p));
        assert!(m.excluded(Path::new("dist"), true, p));
        assert!(!m.excluded(Path::new("a/dist"), true, p));
        assert!(m.excluded(Path::new("src/gen"), true, p));
        assert!(!m.excluded(Path::new("lib/gen"), true, p));
    }

    #[test]
    fn profil_rundreise() {
        let p = Profile { mode: Mode::LeftToRight, delete_extra: true, hidden: false, deep: true, excludes: Excludes { presets: 5, custom: "*.tmp,x/".into() } };
        let (k, q) = decode_line(encode_line("a\u{1f}b", &p).trim_end_matches('\n')).unwrap();
        assert_eq!(k, "a\u{1f}b");
        assert_eq!(q, p);
    }
}
