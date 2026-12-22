//! Verzeichnisse synchronisieren: rekursiver Vergleich und Abgleich zweier Ordnerbäume
//! (bidirektional oder als Spiegelung Links → Rechts bzw. Rechts → Links).
//!
//! Reine Logik ohne Oberfläche, damit Scannen, Aktionsplanung, Ausführung, Konflikte und
//! Abbruch vollständig per Unit-Test prüfbar bleiben.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

pub use crate::syncprofile::ScanOpts;
use crate::syncprofile::Matcher;

/// 2 Sekunden Toleranz beim Zeitvergleich (FAT/exFAT/SMB runden Änderungszeiten auf 2 s).
const MTIME_TOLERANCE: Duration = Duration::from_secs(2);

/// Kopierblockgröße in Bytes für Fortschrittsmeldungen und Abbruchprüfung.
const CHUNK: usize = 1024 * 1024;

/// Synchronisationsmodus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Beide Ordner angleichen: fehlende und jeweils neuere Dateien werden in beide Richtungen übertragen.
    Both,
    /// Links nach rechts spiegeln (links ist die maßgebliche Quelle).
    LeftToRight,
    /// Rechts nach links spiegeln (rechts ist die maßgebliche Quelle).
    RightToLeft,
}

impl Mode {
    /// Alle Modi für die Auswahl im Dialog.
    pub const ALLE: [Mode; 3] = [Mode::Both, Mode::LeftToRight, Mode::RightToLeft];

    /// Lesbare Bezeichnung im Dialog.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Both => "Beide Seiten angleichen",
            Mode::LeftToRight => "Links → Rechts spiegeln",
            Mode::RightToLeft => "Rechts → Links spiegeln",
        }
    }
}

/// Geplante Aktion für einen relativen Eintrag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Von links nach rechts kopieren (Datei oder neuer Ordner).
    CopyRight,
    /// Von rechts nach links kopieren (Datei oder neuer Ordner).
    CopyLeft,
    /// Rechts in den Papierkorb löschen (nur im Spiegelmodus Links → Rechts).
    DeleteRight,
    /// Links in den Papierkorb löschen (nur im Spiegelmodus Rechts → Links).
    DeleteLeft,
    /// Überspringen (nichts tun).
    Skip,
}

/// Vergleichsbefund für einen relativen Pfad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Existiert nur links.
    OnlyLeft,
    /// Existiert nur rechts.
    OnlyRight,
    /// Auf beiden Seiten vorhanden, links ist neuer.
    LeftNewer,
    /// Auf beiden Seiten vorhanden, rechts ist neuer.
    RightNewer,
    /// Gleiche Änderungszeit (innerhalb Toleranz), aber unterschiedliche Größe (Konflikt).
    DifferentSize,
    /// Typkonflikt (auf einer Seite Datei, auf der anderen Ordner).
    TypeMismatch,
    /// Gleiche Größe und Zeit, aber unterschiedlicher Inhalt (nur beim gründlichen Vergleich gefunden).
    DifferentContent,
    /// Identisch.
    Equal,
    /// Namenskollision: Auf einem Dateisystem ohne Groß-/Kleinschreibung (FAT) würden Einträge zusammenfallen,
    /// die sich nur darin unterscheiden (z. B. `Rebirth` und `rebirth`). Wird nie automatisch angefasst.
    NameClash,
    /// Der Name ist auf dem FAT-Ziel nicht erlaubt (z. B. `:`, `?`, `*` oder zu lang) und lässt sich dort nicht anlegen.
    NameInvalid,
}

/// Ein Eintrag im Synchronisationsplan.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Relativer Pfad ab beiden Wurzelordnern.
    pub rel: PathBuf,
    /// `true`, wenn es sich um einen Ordner handelt.
    pub is_dir: bool,
    /// Größe links (bei Dateien).
    pub left_size: Option<u64>,
    /// Größe rechts (bei Dateien).
    pub right_size: Option<u64>,
    /// Änderungszeit links.
    pub left_mtime: Option<SystemTime>,
    /// Änderungszeit rechts.
    pub right_mtime: Option<SystemTime>,
    /// Vergleichsbefund.
    pub reason: Reason,
    /// Gewählte Aktion (kann vom Benutzer pro Zeile umgeschaltet werden).
    pub action: Action,
}

impl Entry {
    /// Existiert der Eintrag auf der linken Seite?
    pub fn has_left(&self) -> bool {
        self.reason == Reason::TypeMismatch
            || self.left_size.is_some()
            || (self.is_dir && self.reason != Reason::OnlyRight)
    }

    /// Existiert der Eintrag auf der rechten Seite?
    pub fn has_right(&self) -> bool {
        self.reason == Reason::TypeMismatch
            || self.right_size.is_some()
            || (self.is_dir && self.reason != Reason::OnlyLeft)
    }

    /// Ist diese Aktion für den Eintrag zulässig? `allow_delete` ist in den Spiegelmodi gesetzt;
    /// nur dort darf ein Typkonflikt (Datei ↔ Ordner) aufgelöst werden, indem die Gegenseite ersetzt wird.
    pub fn can_action(&self, action: Action, allow_delete: bool) -> bool {
        if self.reason == Reason::Equal {
            return action == Action::Skip;
        }
        if matches!(self.reason, Reason::NameClash | Reason::NameInvalid) {
            return action == Action::Skip;
        }
        if self.reason == Reason::TypeMismatch {
            return action == Action::Skip || (allow_delete && matches!(action, Action::CopyRight | Action::CopyLeft));
        }
        match action {
            Action::CopyRight => self.has_left(),
            Action::CopyLeft => self.has_right(),
            Action::DeleteRight => allow_delete && !self.has_left() && self.has_right(),
            Action::DeleteLeft => allow_delete && self.has_left() && !self.has_right(),
            Action::Skip => true,
        }
    }

    /// Setzt gezielt eine Aktion (z. B. per Klick auf `→`, `←`, Verbotsschild `⊘` oder Papierkorb),
    /// sofern sie für diesen Eintrag zulässig ist.
    pub fn set_action(&mut self, action: Action, allow_delete: bool) {
        if self.can_action(action, allow_delete) {
            self.action = action;
        }
    }

    /// Kompakter Zeitvorsprung der neueren Datei gegenüber der älteren (z. B. `+3 Std.`, `+2 T.`).
    pub fn newer_diff_label(&self) -> Option<String> {
        let (newer, older) = match self.reason {
            Reason::LeftNewer => (self.left_mtime?, self.right_mtime?),
            Reason::RightNewer => (self.right_mtime?, self.left_mtime?),
            _ => return None,
        };
        let secs = newer.duration_since(older).ok()?.as_secs();
        Some(format_delta(secs))
    }

    /// Schaltet die Aktion einer Zeile sinnvoll weiter (z. B. `→` → `←` → `Skip` → `→`).
    #[cfg(test)]
    pub fn cycle_action(&mut self, allow_delete: bool) {
        if self.reason == Reason::Equal {
            return;
        }
        let mut choices = Vec::new();
        for a in [Action::CopyRight, Action::CopyLeft, Action::DeleteRight, Action::DeleteLeft, Action::Skip] {
            if self.can_action(a, allow_delete) {
                choices.push(a);
            }
        }
        let pos = choices.iter().position(|&a| a == self.action).unwrap_or(0);
        self.action = choices[(pos + 1) % choices.len()];
    }
}

/// Formatiert eine Zeitdifferenz kompakt für das „NEUER“-Badge.
pub fn format_delta(secs: u64) -> String {
    if secs < 60 {
        format!("+{secs} s")
    } else if secs < 3600 {
        format!("+{} Min.", secs / 60)
    } else if secs < 86_400 {
        format!("+{} Std.", secs / 3600)
    } else if secs < 86_400 * 365 {
        format!("+{} T.", secs / 86_400)
    } else {
        format!("+{} J.", secs / (86_400 * 365))
    }
}

/// Sichtbarkeitsfilter für die Kategorie-Leiste im FreeFileSync-Stil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    pub only_left: bool,
    pub left_newer: bool,
    pub right_newer: bool,
    pub only_right: bool,
    pub conflicts: bool,
    pub equal: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Filter { only_left: true, left_newer: true, right_newer: true, only_right: true, conflicts: true, equal: false }
    }
}

impl Filter {
    /// Prüft, ob ein Eintrag beim aktuellen Filter angezeigt wird.
    pub fn matches(&self, e: &Entry) -> bool {
        match e.reason {
            Reason::OnlyLeft => self.only_left,
            Reason::LeftNewer => self.left_newer,
            Reason::RightNewer => self.right_newer,
            Reason::OnlyRight => self.only_right,
            Reason::DifferentSize | Reason::DifferentContent | Reason::TypeMismatch | Reason::NameClash | Reason::NameInvalid => self.conflicts,
            Reason::Equal => self.equal,
        }
    }
}

/// Zusammenfassung eines Synchronisationsplans (für Kategorie-Leiste und Startknopf).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub to_right: usize,
    pub to_right_bytes: u64,
    pub to_left: usize,
    pub to_left_bytes: u64,
    /// Davon Ordner (die übrigen sind Dateien).
    pub to_right_dirs: usize,
    pub to_left_dirs: usize,
    pub delete_right_dirs: usize,
    pub delete_left_dirs: usize,
    pub delete_right: usize,
    pub delete_left: usize,
    pub only_left: usize,
    pub only_right: usize,
    pub left_newer: usize,
    pub right_newer: usize,
    pub equal: usize,
    pub conflicts: usize,
    pub ignored: usize,
}

impl Summary {
    /// Gesamtzahl aktiver Änderungen.
    pub fn active_actions(self) -> usize {
        self.to_right + self.to_left + self.delete_right + self.delete_left
    }
}

/// Berechnet die Kennzahlen eines Plans (alle Einträge zählen).
pub fn summarize(entries: &[Entry]) -> Summary {
    summarize_filtered(entries, None)
}

/// Wie [`summarize`], aber mit Filter: Die Kategorie-Zähler (`only_left` …) zählen immer alle Einträge,
/// die Aktions-Zähler (`to_right`, `delete_*`, `ignored` …) nur Einträge, die der Filter durchlässt –
/// also genau das, was [`plan_for_run`] auch ausführt.
pub fn summarize_filtered(entries: &[Entry], filter: Option<&Filter>) -> Summary {
    let mut s = Summary::default();
    for e in entries {
        match e.reason {
            Reason::OnlyLeft => s.only_left += 1,
            Reason::OnlyRight => s.only_right += 1,
            Reason::LeftNewer => s.left_newer += 1,
            Reason::RightNewer => s.right_newer += 1,
            Reason::DifferentSize | Reason::DifferentContent | Reason::TypeMismatch | Reason::NameClash | Reason::NameInvalid => s.conflicts += 1,
            Reason::Equal => s.equal += 1,
        }
        if filter.is_some_and(|f| !f.matches(e)) {
            continue;
        }
        if e.reason != Reason::Equal && e.action == Action::Skip {
            s.ignored += 1;
        }
        let dir = usize::from(e.is_dir);
        match e.action {
            Action::CopyRight => {
                s.to_right += 1;
                s.to_right_dirs += dir;
                s.to_right_bytes += e.left_size.unwrap_or(0);
            }
            Action::CopyLeft => {
                s.to_left += 1;
                s.to_left_dirs += dir;
                s.to_left_bytes += e.right_size.unwrap_or(0);
            }
            Action::DeleteRight => {
                s.delete_right += 1;
                s.delete_right_dirs += dir;
            }
            Action::DeleteLeft => {
                s.delete_left += 1;
                s.delete_left_dirs += dir;
            }
            Action::Skip => {}
        }
    }
    s
}

/// Der tatsächlich auszuführende Plan: Einträge, die der Filter ausblendet, werden übersprungen.
/// So gilt immer: Was in der Liste steht, wird synchronisiert – und nur das.
pub fn plan_for_run(entries: &[Entry], filter: &Filter) -> Vec<Entry> {
    entries
        .iter()
        .map(|e| {
            let mut e = e.clone();
            if !filter.matches(&e) {
                e.action = Action::Skip;
            }
            e
        })
        .collect()
}

/// Fortschrittsmeldung während der Ausführung.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub current: String,
    pub done_items: usize,
    pub total_items: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

/// Zähler für die Fortschrittsanzeige beim Einlesen (wird vom Scan-Thread hochgezählt, von der Oberfläche gelesen).
#[derive(Debug, Default)]
pub struct ScanCounts {
    pub left: std::sync::atomic::AtomicUsize,
    pub right: std::sync::atomic::AtomicUsize,
    /// Anzahl der Einträge, die im zweiten Schritt (Vergleich) zu prüfen sind; 0 = noch im Einlesen.
    pub total: std::sync::atomic::AtomicUsize,
    /// Davon bereits verglichen.
    pub compared: std::sync::atomic::AtomicUsize,
}

/// Momentaufnahme von [`ScanCounts`] für die Oberfläche.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanSnapshot {
    pub left: usize,
    pub right: usize,
    pub total: usize,
    pub compared: usize,
}

impl ScanCounts {
    pub fn snapshot(&self) -> ScanSnapshot {
        ScanSnapshot {
            left: self.left.load(Ordering::Relaxed),
            right: self.right.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
            compared: self.compared.load(Ordering::Relaxed),
        }
    }
}

/// Prüft, ob zwei Ordner überhaupt synchronisiert werden dürfen.
pub fn validate_roots(left: &Path, right: &Path) -> Result<(), String> {
    if !left.is_dir() {
        return Err(format!("Linker Ordner existiert nicht: {}", left.display()));
    }
    if !right.is_dir() {
        return Err(format!("Rechter Ordner existiert nicht: {}", right.display()));
    }
    let lc = fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let rc = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    if lc == rc {
        return Err("Linker und rechter Ordner sind identisch.".into());
    }
    if lc.starts_with(&rc) || rc.starts_with(&lc) {
        return Err("Ein Ordner liegt innerhalb des anderen – Synchronisation nicht möglich.".into());
    }
    Ok(())
}

/// Eingelesene Metadaten eines einzelnen Baumeintrags.
struct Meta {
    is_dir: bool,
    size: u64,
    mtime: Option<SystemTime>,
}

/// Liest einen Ordnerbaum rekursiv ein (folgt keinen Ordner-Symlinks).
fn scan_tree(root: &Path, include_hidden: bool, matcher: &Matcher, cancel: &AtomicBool, count: &std::sync::atomic::AtomicUsize) -> Result<BTreeMap<PathBuf, Meta>, String> {
    let mut map = BTreeMap::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel_dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Abgebrochen".into());
        }
        let abs = if rel_dir.as_os_str().is_empty() { root.to_path_buf() } else { root.join(&rel_dir) };
        let Ok(rd) = fs::read_dir(&abs) else { continue };
        for item in rd.flatten() {
            let name = item.file_name();
            if !include_hidden && name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(item.path()) else { continue };
            // Symlinks nicht verfolgen, um Zyklen zu vermeiden.
            if meta.file_type().is_symlink() {
                continue;
            }
            let rel = if rel_dir.as_os_str().is_empty() { PathBuf::from(&name) } else { rel_dir.join(&name) };
            let is_dir = meta.is_dir();
            // Ausgeschlossene Einträge (z. B. `target/`) werden weder gelistet noch betreten.
            if matcher.excluded(&rel, is_dir, &abs) {
                continue;
            }
            count.fetch_add(1, Ordering::Relaxed);
            map.insert(
                rel.clone(),
                Meta {
                    is_dir,
                    size: if is_dir { 0 } else { meta.len() },
                    mtime: meta.modified().ok(),
                },
            );
            if is_dir {
                stack.push(rel);
            }
        }
    }
    Ok(map)
}

/// Dateisystemtypen, die Groß-/Kleinschreibung nicht unterscheiden und die Windows-Namensregeln erzwingen.
const FAT_TYPES: [&str; 4] = ["vfat", "msdos", "fat", "exfat"];

/// Liest aus dem Text von `/proc/self/mountinfo` den Dateisystemtyp des Einhängepunkts, der `path` am längsten umschließt.
fn fs_type_from_mountinfo(mountinfo: &str, path: &Path) -> Option<String> {
    fn unescape(s: &str) -> String {
        let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
        while i < b.len() {
            if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 4], 8) {
                    out.push(v);
                    i += 4;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    let mut best: Option<(usize, String)> = None;
    for line in mountinfo.lines() {
        let Some((pre, post)) = line.split_once(" - ") else { continue };
        let Some(mount) = pre.split(' ').nth(4) else { continue };
        let Some(fstype) = post.split(' ').next() else { continue };
        let mount = PathBuf::from(unescape(mount));
        if path.starts_with(&mount) {
            let len = mount.components().count();
            if best.as_ref().is_none_or(|(l, _)| len >= *l) {
                best = Some((len, fstype.to_string()));
            }
        }
    }
    best.map(|(_, t)| t)
}

/// Liegt der Ordner auf einem FAT-artigen Dateisystem (vfat, exFAT …)? Nur dort gelten die Sonderprüfungen.
fn is_fat(path: &Path) -> bool {
    let Ok(info) = fs::read_to_string("/proc/self/mountinfo") else { return false };
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    fs_type_from_mountinfo(&info, &abs).is_some_and(|t| FAT_TYPES.contains(&t.as_str()))
}

/// Ist ein einzelner Namensbestandteil auf FAT nicht erlaubt?
fn fat_invalid_component(name: &str) -> bool {
    name.chars().any(|c| (c as u32) < 0x20 || matches!(c, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*'))
        || name.ends_with(' ')
        || name.ends_with('.')
        || name.encode_utf16().count() > 255
}

/// Enthält der relative Pfad einen auf FAT unzulässigen Namen?
fn fat_invalid_path(rel: &Path) -> bool {
    rel.components().any(|c| fat_invalid_component(&c.as_os_str().to_string_lossy()))
}

/// Faltet einen Pfad auf Kleinbuchstaben (so vergleicht FAT Namen).
fn fold(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// Gleicht die Einträge beider Seiten für FAT-Seiten ab. Liefert die gefalteten Pfade der Namenskollisionen.
///
/// * Auf der FAT-Seite heißt ein Eintrag oft anders geschrieben (`rebirth`) als gegenüber (`Rebirth`); er wird
///   dem Namen der Gegenseite zugeordnet, damit beide als derselbe Eintrag gelten.
/// * Unterscheiden sich auf der Nicht-FAT-Seite mehrere Einträge nur durch die Schreibweise, fallen sie auf FAT
///   zusammen. Solche Pfade werden zurückgegeben und später als Kollision gesperrt.
fn reconcile_case(left: &mut BTreeMap<PathBuf, Meta>, right: &mut BTreeMap<PathBuf, Meta>, fat_left: bool, fat_right: bool) -> Vec<String> {
    use std::collections::{HashMap, HashSet};
    if !fat_left && !fat_right {
        return Vec::new();
    }
    let mut clashes: HashSet<String> = HashSet::new();
    let mut collect = |map: &BTreeMap<PathBuf, Meta>| {
        let mut seen: HashMap<String, &PathBuf> = HashMap::new();
        for k in map.keys() {
            if let Some(other) = seen.insert(fold(k), k)
                && other != k
            {
                clashes.insert(fold(k));
            }
        }
    };
    if fat_right {
        collect(left);
    }
    if fat_left {
        collect(right);
    }
    // Die FAT-Seite übernimmt die Schreibweise der Gegenseite (bei zwei FAT-Seiten: links).
    let (fat, other) = if fat_right { (right, &*left) } else { (left, &*right) };
    let names: HashMap<String, &PathBuf> = other.keys().map(|k| (fold(k), k)).collect();
    let renames: Vec<(PathBuf, PathBuf)> = fat
        .keys()
        .filter_map(|k| {
            let f = fold(k);
            let o = names.get(&f)?;
            (*o != k && !clashes.contains(&f)).then(|| (k.clone(), (*o).clone()))
        })
        .collect();
    for (from, to) in renames {
        if let Some(m) = fat.remove(&from) {
            fat.insert(to, m);
        }
    }
    clashes.into_iter().collect()
}

/// Standardaktion für einen Befund abhängig von Modus und Lösch-Option.
pub fn default_action(reason: Reason, mode: Mode, delete_extra: bool) -> Action {
    match (mode, reason) {
        (_, Reason::Equal | Reason::NameClash | Reason::NameInvalid) => Action::Skip,
        // Typkonflikt: nur ein Spiegel kann ihn lösen (die Gegenseite wandert in den Papierkorb).
        (Mode::Both, Reason::TypeMismatch) => Action::Skip,
        (Mode::LeftToRight, Reason::TypeMismatch) => if delete_extra { Action::CopyRight } else { Action::Skip },
        (Mode::RightToLeft, Reason::TypeMismatch) => if delete_extra { Action::CopyLeft } else { Action::Skip },
        (Mode::Both, Reason::OnlyLeft | Reason::LeftNewer) => Action::CopyRight,
        (Mode::Both, Reason::OnlyRight | Reason::RightNewer) => Action::CopyLeft,
        (Mode::Both, Reason::DifferentSize | Reason::DifferentContent) => Action::Skip,
        // Spiegeln kopiert nur, was auf dem Ziel fehlt oder dort älter ist. Ist das Ziel neuer
        // oder die Größe bei gleichem Datum abweichend, wird nichts überschrieben (bleibt als Hinweis/Konflikt sichtbar).
        (Mode::LeftToRight, Reason::OnlyLeft | Reason::LeftNewer) => Action::CopyRight,
        (Mode::LeftToRight, Reason::RightNewer | Reason::DifferentSize | Reason::DifferentContent) => Action::Skip,
        (Mode::LeftToRight, Reason::OnlyRight) => if delete_extra { Action::DeleteRight } else { Action::Skip },
        (Mode::RightToLeft, Reason::OnlyRight | Reason::RightNewer) => Action::CopyLeft,
        (Mode::RightToLeft, Reason::LeftNewer | Reason::DifferentSize | Reason::DifferentContent) => Action::Skip,
        (Mode::RightToLeft, Reason::OnlyLeft) => if delete_extra { Action::DeleteLeft } else { Action::Skip },
    }
}

/// Wendet Modus und Lösch-Option neu auf eine bestehende Eintragsliste an (ohne neu zu scannen!).
pub fn apply_mode(entries: &mut [Entry], mode: Mode, delete_extra: bool) {
    for e in entries {
        e.action = default_action(e.reason, mode, delete_extra);
    }
}

/// Vergleicht zwei Änderungszeiten mit 2-Sekunden-Toleranz:
/// `Some(true)` = links neuer, `Some(false)` = rechts neuer, `None` = gleich alt.
fn compare_mtime(a: Option<SystemTime>, b: Option<SystemTime>) -> Option<bool> {
    let (Some(a), Some(b)) = (a, b) else { return None };
    if let Ok(d) = a.duration_since(b)
        && d > MTIME_TOLERANCE
    {
        return Some(true);
    }
    if let Ok(d) = b.duration_since(a)
        && d > MTIME_TOLERANCE
    {
        return Some(false);
    }
    None
}

/// Vergleicht den Inhalt zweier gleich großer Dateien; bricht bei Abbruch mit `None` ab.
fn same_content(a: &Path, b: &Path, cancel: &AtomicBool) -> Option<bool> {
    let (mut fa, mut fb) = (fs::File::open(a).ok()?, fs::File::open(b).ok()?);
    let (mut ba, mut bb) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let na = read_full(&mut fa, &mut ba).ok()?;
        let nb = read_full(&mut fb, &mut bb).ok()?;
        if na != nb || ba[..na] != bb[..nb] {
            return Some(false);
        }
        if na == 0 {
            return Some(true);
        }
    }
}

/// Liest bis der Puffer voll oder das Ende erreicht ist.
fn read_full(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Vergleicht zwei Ordnerbäume rekursiv und erstellt den Synchronisationsplan.
#[cfg(test)]
pub fn scan(left: &Path, right: &Path, mode: Mode, include_hidden: bool, delete_extra: bool, cancel: &AtomicBool) -> Result<Vec<Entry>, String> {
    let opts = ScanOpts { include_hidden, ..Default::default() };
    scan_with_counts(left, right, mode, &opts, delete_extra, cancel, &ScanCounts::default())
}

/// Wie `scan`, zählt aber die gefundenen Einträge pro Seite mit; beide Seiten werden parallel gelesen.
pub fn scan_with_counts(left: &Path, right: &Path, mode: Mode, opts: &ScanOpts, delete_extra: bool, cancel: &AtomicBool, counts: &ScanCounts) -> Result<Vec<Entry>, String> {
    validate_roots(left, right)?;
    let matcher = opts.excludes.compile();
    let (lres, rres) = std::thread::scope(|s| {
        let h = s.spawn(|| scan_tree(left, opts.include_hidden, &matcher, cancel, &counts.left));
        let r = scan_tree(right, opts.include_hidden, &matcher, cancel, &counts.right);
        (h.join().unwrap_or_else(|_| Err("Abgebrochen".into())), r)
    });
    let (mut left_map, mut right_map) = (lres?, rres?);
    // Sonderprüfungen nur, wenn eine Seite auf FAT liegt (dort: keine Groß-/Kleinschreibung, eingeschränkte Zeichen).
    let (fat_left, fat_right) = (is_fat(left), is_fat(right));
    let clashes = reconcile_case(&mut left_map, &mut right_map, fat_left, fat_right);

    let mut all_keys: Vec<PathBuf> = left_map.keys().chain(right_map.keys()).cloned().collect();
    all_keys.sort();
    all_keys.dedup();

    counts.total.store(all_keys.len().max(1), Ordering::Relaxed);
    let mut entries = Vec::with_capacity(all_keys.len());
    for rel in all_keys {
        if cancel.load(Ordering::Relaxed) {
            return Err("Abgebrochen".into());
        }
        counts.compared.fetch_add(1, Ordering::Relaxed);
        let l = left_map.get(&rel);
        let r = right_map.get(&rel);
        let entry = match (l, r) {
            (Some(lm), None) => {
                let reason = Reason::OnlyLeft;
                Entry {
                    rel,
                    is_dir: lm.is_dir,
                    left_size: (!lm.is_dir).then_some(lm.size),
                    right_size: None,
                    left_mtime: lm.mtime,
                    right_mtime: None,
                    reason,
                    action: default_action(reason, mode, delete_extra),
                }
            }
            (None, Some(rm)) => {
                let reason = Reason::OnlyRight;
                Entry {
                    rel,
                    is_dir: rm.is_dir,
                    left_size: None,
                    right_size: (!rm.is_dir).then_some(rm.size),
                    left_mtime: None,
                    right_mtime: rm.mtime,
                    reason,
                    action: default_action(reason, mode, delete_extra),
                }
            }
            (Some(lm), Some(rm)) if lm.is_dir && rm.is_dir => Entry {
                rel,
                is_dir: true,
                left_size: None,
                right_size: None,
                left_mtime: lm.mtime,
                right_mtime: rm.mtime,
                reason: Reason::Equal,
                action: Action::Skip,
            },
            (Some(lm), Some(rm)) if lm.is_dir != rm.is_dir => Entry {
                rel,
                is_dir: lm.is_dir,
                left_size: (!lm.is_dir).then_some(lm.size),
                right_size: (!rm.is_dir).then_some(rm.size),
                left_mtime: lm.mtime,
                right_mtime: rm.mtime,
                reason: Reason::TypeMismatch,
                action: default_action(Reason::TypeMismatch, mode, delete_extra),
            },
            (Some(lm), Some(rm)) => {
                let mut reason = match compare_mtime(lm.mtime, rm.mtime) {
                    Some(true) => Reason::LeftNewer,
                    Some(false) => Reason::RightNewer,
                    None if lm.size != rm.size => Reason::DifferentSize,
                    None => Reason::Equal,
                };
                // Gründlich: Auch scheinbar gleiche Dateien byteweise vergleichen (findet stille Beschädigungen).
                if opts.deep
                    && reason == Reason::Equal
                    && same_content(&left.join(&rel), &right.join(&rel), cancel) == Some(false)
                {
                    reason = Reason::DifferentContent;
                }
                // Unterschiedliche Zeit, aber gleiche Größe: Inhalt prüfen. Ist er identisch (z. B. weil das
                // Dateisystem die Zeit beim Kopieren nicht übernimmt), ist die Datei gleich – sonst bliebe
                // sie nach jedem Abgleich ewig als Unterschied stehen.
                if matches!(reason, Reason::LeftNewer | Reason::RightNewer)
                    && lm.size == rm.size
                    && same_content(&left.join(&rel), &right.join(&rel), cancel) == Some(true)
                {
                    reason = Reason::Equal;
                }
                Entry {
                    rel,
                    is_dir: false,
                    left_size: Some(lm.size),
                    right_size: Some(rm.size),
                    left_mtime: lm.mtime,
                    right_mtime: rm.mtime,
                    reason,
                    action: default_action(reason, mode, delete_extra),
                }
            }
            (None, None) => continue,
        };
        let mut entry = entry;
        if !clashes.is_empty() {
            let f = fold(&entry.rel);
            if clashes.iter().any(|c| f == *c || f.strip_prefix(c.as_str()).is_some_and(|r| r.starts_with('/'))) {
                entry.reason = Reason::NameClash;
                entry.action = Action::Skip;
            }
        }
        // Was nur auf der anderen Seite liegt, muss auf FAT neu angelegt werden: unzulässige Namen scheitern dort.
        if entry.reason != Reason::NameClash
            && ((fat_right && entry.reason == Reason::OnlyLeft) || (fat_left && entry.reason == Reason::OnlyRight))
            && fat_invalid_path(&entry.rel)
        {
            entry.reason = Reason::NameInvalid;
            entry.action = Action::Skip;
        }
        entries.push(entry);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Abgebrochen".into());
    }
    Ok(entries)
}

/// Kopiert eine einzelne Datei in Chunks, erhält `mtime` und Berechtigungen und prüft Abbruch.
fn copy_file(src: &Path, dst: &Path, cancel: &AtomicBool, prog: &mut Progress, report: &mut dyn FnMut(&Progress)) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let meta = fs::metadata(src)?;
    let mut input = fs::File::open(src)?;
    let mut output = fs::File::create(dst)?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(output);
            let _ = fs::remove_file(dst);
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Abgebrochen"));
        }
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        output.write_all(&buf[..n])?;
        prog.done_bytes += n as u64;
        report(prog);
    }
    if let Ok(mtime) = meta.modified() {
        let _ = output.set_modified(mtime);
    }
    let _ = fs::set_permissions(dst, meta.permissions());
    Ok(())
}

/// Führt alle geplanten Aktionen aus. Blockiert → im Hintergrund-Thread aufrufen.
///
/// Einzelne Fehler (z. B. eine gesperrte Datei) stoppen den Abgleich nicht: alle übrigen Einträge
/// werden trotzdem bearbeitet und die Fehler am Ende gesammelt gemeldet.
pub fn execute(
    left: &Path,
    right: &Path,
    entries: &[Entry],
    cancel: &AtomicBool,
    report: &mut dyn FnMut(&Progress),
) -> Result<String, String> {
    validate_roots(left, right)?;
    let summary = summarize(entries);
    let total_items = summary.active_actions();
    let total_bytes = summary.to_right_bytes + summary.to_left_bytes;
    let mut prog = Progress { current: "Starte …".into(), done_items: 0, total_items, done_bytes: 0, total_bytes };
    report(&prog);

    let mut copied_right = 0usize;
    let mut copied_left = 0usize;
    let mut deleted = 0usize;
    let mut errors: Vec<String> = Vec::new();
    let aborted = || Err::<String, String>("Abgebrochen".into());

    let paths = |e: &Entry| match e.action {
        Action::CopyRight => Some((left.join(&e.rel), right.join(&e.rel))),
        Action::CopyLeft => Some((right.join(&e.rel), left.join(&e.rel))),
        _ => None,
    };

    // 0. Typkonflikte (Datei ↔ Ordner): Das Ziel wandert zuerst in den Papierkorb.
    for e in entries.iter().filter(|e| e.reason == Reason::TypeMismatch) {
        let Some((_, dst)) = paths(e) else { continue };
        if cancel.load(Ordering::Relaxed) {
            return aborted();
        }
        prog.current = e.rel.display().to_string();
        report(&prog);
        if dst.symlink_metadata().is_ok()
            && let Err(err) = trash::delete(&dst)
        {
            errors.push(format!("{}: {err}", e.rel.display()));
        }
    }

    // 1. Fehlende Ordner anlegen (flache Pfade zuerst). Ob ein Ordner entsteht, bestimmt die Quelle.
    let mut dirs: Vec<(&Entry, PathBuf, PathBuf)> = entries
        .iter()
        .filter_map(|e| paths(e).map(|(s, d)| (e, s, d)))
        .filter(|(_, src, _)| src.is_dir())
        .collect();
    dirs.sort_by_key(|(e, ..)| e.rel.components().count());
    for (e, src, dst) in dirs {
        if cancel.load(Ordering::Relaxed) {
            return aborted();
        }
        prog.current = e.rel.display().to_string();
        report(&prog);
        match fs::create_dir_all(&dst) {
            Ok(()) => {
                if let Ok(meta) = fs::metadata(&src) {
                    let _ = fs::set_permissions(&dst, meta.permissions());
                }
                if e.action == Action::CopyRight {
                    copied_right += 1;
                } else {
                    copied_left += 1;
                }
            }
            Err(err) => errors.push(format!("{}: {err}", e.rel.display())),
        }
        prog.done_items += 1;
        report(&prog);
    }

    // 2. Dateien kopieren.
    for e in entries {
        let Some((src, dst)) = paths(e) else { continue };
        if src.is_dir() {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            return aborted();
        }
        prog.current = e.rel.display().to_string();
        report(&prog);
        let before = prog.done_bytes;
        match copy_file(&src, &dst, cancel, &mut prog, report) {
            Ok(()) => {
                if e.action == Action::CopyRight {
                    copied_right += 1;
                } else {
                    copied_left += 1;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => return aborted(),
            Err(err) => {
                errors.push(format!("{}: {err}", e.rel.display()));
                // Bytebalken trotzdem auf den Sollwert der Datei bringen.
                prog.done_bytes = before + e.left_size.or(e.right_size).unwrap_or(0);
            }
        }
        prog.done_items += 1;
        report(&prog);
    }

    // 3. Überzählige Einträge in den Papierkorb verschieben (tiefste Pfade zuerst).
    let mut dels: Vec<&Entry> = entries
        .iter()
        .filter(|e| matches!(e.action, Action::DeleteRight | Action::DeleteLeft))
        .collect();
    dels.sort_by(|a, b| b.rel.components().count().cmp(&a.rel.components().count()).then_with(|| a.is_dir.cmp(&b.is_dir)));
    for e in dels {
        if cancel.load(Ordering::Relaxed) {
            return aborted();
        }
        let target = if e.action == Action::DeleteRight { right.join(&e.rel) } else { left.join(&e.rel) };
        prog.current = e.rel.display().to_string();
        report(&prog);
        if target.symlink_metadata().is_ok() {
            match trash::delete(&target) {
                Ok(()) => deleted += 1,
                Err(err) => errors.push(format!("{}: {err}", e.rel.display())),
            }
        }
        prog.done_items += 1;
        report(&prog);
    }

    let mut parts = Vec::new();
    if copied_right > 0 {
        parts.push(format!("{copied_right} nach rechts"));
    }
    if copied_left > 0 {
        parts.push(format!("{copied_left} nach links"));
    }
    if deleted > 0 {
        parts.push(format!("{deleted} in den Papierkorb"));
    }
    let done = if parts.is_empty() {
        "Keine Änderungen erforderlich.".to_string()
    } else {
        format!("Fertig: {}.", parts.join(", "))
    };
    if !errors.is_empty() {
        let shown: Vec<&str> = errors.iter().take(3).map(String::as_str).collect();
        let more = if errors.len() > 3 { format!(" … und {} weitere", errors.len() - 3) } else { String::new() };
        return Err(format!("{done} {} Fehler: {}{more}", errors.len(), shown.join(" | ")));
    }
    if parts.is_empty() { Ok("Keine Änderungen erforderlich – beide Verzeichnisse sind identisch.".into()) } else { Ok(done) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("rcommander-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn write_timed(path: &Path, content: &str, t: SystemTime) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        f.set_modified(t).unwrap();
    }

    fn quiet(_: &Progress) {}

    #[test]
    fn bidirektional_gleicht_ordner_inkl_unterordner_identisch_ab() {
        let base = scratch("both");
        let left = base.join("links");
        let right = base.join("rechts");
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();

        let alt = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let neu = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_010_000);

        // Nur links (im Unterordner), nur rechts, links neuer, rechts neuer, leerer Unterordner.
        write_timed(&left.join("sub/nur_links.txt"), "L", neu);
        write_timed(&right.join("sub2/nur_rechts.txt"), "R", neu);
        write_timed(&left.join("gemeinsam/a.txt"), "A-neu-links", neu);
        write_timed(&right.join("gemeinsam/a.txt"), "A-alt", alt);
        write_timed(&left.join("gemeinsam/b.txt"), "B-alt", alt);
        write_timed(&right.join("gemeinsam/b.txt"), "B-neu-rechts", neu);
        fs::create_dir_all(left.join("leer_links")).unwrap();
        fs::create_dir_all(right.join("leer_rechts")).unwrap();

        let cancel = AtomicBool::new(false);
        let plan = scan(&left, &right, Mode::Both, false, false, &cancel).unwrap();
        let sum = summarize(&plan);
        assert!(sum.to_right >= 3);
        assert!(sum.to_left >= 3);

        let msg = execute(&left, &right, &plan, &cancel, &mut quiet).unwrap();
        assert!(msg.starts_with("Fertig:"));

        // Inhalte beider Seiten sind nun identisch – inkl. leerer Unterordner.
        assert_eq!(fs::read_to_string(right.join("sub/nur_links.txt")).unwrap(), "L");
        assert_eq!(fs::read_to_string(left.join("sub2/nur_rechts.txt")).unwrap(), "R");
        assert_eq!(fs::read_to_string(right.join("gemeinsam/a.txt")).unwrap(), "A-neu-links");
        assert_eq!(fs::read_to_string(left.join("gemeinsam/b.txt")).unwrap(), "B-neu-rechts");
        assert!(right.join("leer_links").is_dir());
        assert!(left.join("leer_rechts").is_dir());

        // Zweiter Scan muss 0 offene Aktionen liefern!
        let plan2 = scan(&left, &right, Mode::Both, false, false, &cancel).unwrap();
        assert_eq!(summarize(&plan2).active_actions(), 0);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn lehnt_gleiche_und_verschachtelte_ordner_ab() {
        let base = scratch("nest");
        let sub = base.join("unter");
        fs::create_dir_all(&sub).unwrap();
        assert!(validate_roots(&base, &base).is_err());
        assert!(validate_roots(&base, &sub).is_err());
        assert!(validate_roots(&sub, &base).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn konflikte_und_richtungswechsel_funktionieren() {
        let base = scratch("conflict");
        let left = base.join("l");
        let right = base.join("r");
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        // Gleiche Zeit, unterschiedliche Größe -> Konflikt (standardmäßig Skip im Modus Both).
        write_timed(&left.join("c.txt"), "kurz", t);
        write_timed(&right.join("c.txt"), "deutlich laenger", t);

        let cancel = AtomicBool::new(false);
        let mut plan = scan(&left, &right, Mode::Both, false, false, &cancel).unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].reason, Reason::DifferentSize);
        assert_eq!(plan[0].action, Action::Skip);

        // Benutzer klickt Richtung um -> CopyRight -> CopyLeft -> Skip.
        plan[0].cycle_action(false);
        assert_eq!(plan[0].action, Action::CopyRight);
        plan[0].cycle_action(false);
        assert_eq!(plan[0].action, Action::CopyLeft);
        plan[0].cycle_action(false);
        assert_eq!(plan[0].action, Action::Skip);

        // Spiegelmodus: Konflikt (gleiche Zeit, andere Größe) wird nicht automatisch überschrieben,
        // lässt sich aber per Klick auswählen.
        apply_mode(&mut plan, Mode::LeftToRight, false);
        assert_eq!(plan[0].action, Action::Skip);
        plan[0].set_action(Action::CopyRight, true);
        assert_eq!(plan[0].action, Action::CopyRight);

        // Direkte Aktionswahl (Pfeil links, Verbotsschild -> Skip) und unzulässige Aktion.
        plan[0].set_action(Action::CopyLeft, false);
        assert_eq!(plan[0].action, Action::CopyLeft);
        plan[0].set_action(Action::Skip, false);
        assert_eq!(plan[0].action, Action::Skip);
        assert_eq!(summarize(&plan).ignored, 1);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn zeitdifferenz_und_filter_arbeiten_korrekt() {
        assert_eq!(format_delta(45), "+45 s");
        assert_eq!(format_delta(300), "+5 Min.");
        assert_eq!(format_delta(7200), "+2 Std.");
        assert_eq!(format_delta(86_400 * 3), "+3 T.");

        let f = Filter::default();
        let mk = |reason| Entry {
            rel: PathBuf::from("x"),
            is_dir: false,
            left_size: Some(1),
            right_size: Some(1),
            left_mtime: None,
            right_mtime: None,
            reason,
            action: Action::Skip,
        };
        assert!(f.matches(&mk(Reason::LeftNewer)));
        assert!(f.matches(&mk(Reason::RightNewer)));
        assert!(!f.matches(&mk(Reason::Equal)));
    }

    #[test]
    fn spiegeln_links_nach_rechts_macht_beide_seiten_identisch() {
        let base = scratch("mirror");
        let (left, right) = (base.join("l"), base.join("r"));
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();
        let alt = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let neu = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_010_000);

        write_timed(&left.join("neu.txt"), "neu", neu);
        write_timed(&left.join("ordner/tief/x.txt"), "x", neu);
        // Links neuer: wird überschrieben. Rechts neuer: bleibt unangetastet.
        write_timed(&left.join("aelter.txt"), "links", neu);
        write_timed(&right.join("aelter.txt"), "rechts!", alt);
        write_timed(&left.join("alt.txt"), "links", alt);
        write_timed(&right.join("alt.txt"), "rechts!", neu);
        // Nur rechts: wird gelöscht (landet im Papierkorb) bzw. bleibt ohne Löschoption.
        write_timed(&right.join("extra.txt"), "weg", neu);
        // Typkonflikt: links Datei, rechts Ordner mit Inhalt.
        write_timed(&left.join("tm"), "datei", neu);
        write_timed(&right.join("tm/inhalt.txt"), "i", neu);

        let cancel = AtomicBool::new(false);
        // Ohne Löschoption bleibt Überzähliges stehen, der Rest wird gespiegelt.
        let plan = scan(&left, &right, Mode::LeftToRight, false, false, &cancel).unwrap();
        execute(&left, &right, &plan, &cancel, &mut quiet).unwrap();
        assert_eq!(fs::read_to_string(right.join("aelter.txt")).unwrap(), "links");
        assert_eq!(fs::read_to_string(right.join("alt.txt")).unwrap(), "rechts!");
        assert!(right.join("extra.txt").exists());

        // Mit Löschoption wird auch der Rest angeglichen; danach ist ein Neuvergleich leer.
        let plan = scan(&left, &right, Mode::LeftToRight, false, true, &cancel).unwrap();
        let res = execute(&left, &right, &plan, &cancel, &mut quiet);
        if let Err(e) = &res {
            // Ohne Papierkorb-Dienst (Testumgebung) ist nur das Löschen betroffen.
            assert!(e.contains("Fehler"), "{e}");
            return;
        }
        assert!(!right.join("extra.txt").exists());
        assert_eq!(fs::read_to_string(right.join("tm")).unwrap(), "datei");
        assert_eq!(fs::read_to_string(right.join("ordner/tief/x.txt")).unwrap(), "x");
        let again = scan(&left, &right, Mode::LeftToRight, false, true, &cancel).unwrap();
        assert_eq!(summarize(&again).active_actions(), 0, "{again:?}");
        // Das neuere Ziel wurde nie überschrieben.
        assert_eq!(fs::read_to_string(right.join("alt.txt")).unwrap(), "rechts!");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn gleicher_inhalt_mit_anderer_zeit_gilt_als_identisch() {
        let base = scratch("content");
        let (left, right) = (base.join("l"), base.join("r"));
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();
        let alt = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let neu = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_010_000);
        write_timed(&left.join("a.txt"), "gleich", neu);
        write_timed(&right.join("a.txt"), "gleich", alt);
        write_timed(&left.join("b.txt"), "aaaaaa", neu);
        write_timed(&right.join("b.txt"), "bbbbbb", alt);
        let cancel = AtomicBool::new(false);
        let plan = scan(&left, &right, Mode::Both, false, false, &cancel).unwrap();
        let by = |n: &str| plan.iter().find(|e| e.rel == Path::new(n)).unwrap().reason;
        assert_eq!(by("a.txt"), Reason::Equal);
        assert_eq!(by("b.txt"), Reason::LeftNewer);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn einzelne_fehler_stoppen_den_abgleich_nicht() {
        let base = scratch("errors");
        let (left, right) = (base.join("l"), base.join("r"));
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write_timed(&left.join("a.txt"), "a", t);
        write_timed(&left.join("z.txt"), "z", t);
        let cancel = AtomicBool::new(false);
        let plan = scan(&left, &right, Mode::LeftToRight, false, false, &cancel).unwrap();
        // Quelle von a.txt verschwindet nach dem Scan -> Fehler, z.txt wird trotzdem kopiert.
        fs::remove_file(left.join("a.txt")).unwrap();
        let res = execute(&left, &right, &plan, &cancel, &mut quiet);
        assert!(res.unwrap_err().contains("1 Fehler"));
        assert!(right.join("z.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn mountinfo_findet_fat_und_den_laengsten_einhaengepunkt() {
        let info = "22 1 8:2 / / rw - ext4 /dev/sda2 rw\n40 22 8:17 / /run/media/volker/USB\\040STICK rw - vfat /dev/sdb1 rw\n41 22 8:18 / /mnt rw - exfat /dev/sdc1 rw\n";
        let t = |p: &str| fs_type_from_mountinfo(info, Path::new(p));
        assert_eq!(t("/run/media/volker/USB STICK/Backup").as_deref(), Some("vfat"));
        assert_eq!(t("/home/volker").as_deref(), Some("ext4"));
        assert_eq!(t("/mnt/x").as_deref(), Some("exfat"));
    }

    #[test]
    fn fat_namen_werden_geprueft() {
        assert!(fat_invalid_path(Path::new("Heat/https:www.x.desktop")));
        assert!(fat_invalid_path(Path::new("a/frage?.txt")));
        assert!(fat_invalid_path(Path::new("endet.")));
        assert!(!fat_invalid_path(Path::new("Ordner/Übung ä ö ü.txt")));
        // Der Bruchstrich U+2044 ist erlaubt, nur das echte `:` nicht.
        assert!(!fat_invalid_path(Path::new("Heat/a\u{2044}b.desktop")));
    }

    fn meta(dir: bool) -> Meta {
        Meta { is_dir: dir, size: 0, mtime: None }
    }

    #[test]
    fn schreibweisen_werden_nur_bei_fat_abgeglichen() {
        let mk = |names: &[&str]| names.iter().map(|n| (PathBuf::from(n), meta(false))).collect::<BTreeMap<_, _>>();
        // Ohne FAT bleibt alles unverändert.
        let (mut l, mut r) = (mk(&["Rebirth/a", "rebirth/a"]), mk(&["rebirth/a"]));
        assert!(reconcile_case(&mut l, &mut r, false, false).is_empty());
        assert_eq!(r.keys().next().unwrap(), Path::new("rebirth/a"));
        // Mit FAT rechts: Kollision links erkannt, Schreibweise rechts wird nicht umgebogen.
        let (mut l, mut r) = (mk(&["Rebirth/a", "rebirth/a"]), mk(&["rebirth/a"]));
        assert_eq!(reconcile_case(&mut l, &mut r, false, true), vec!["rebirth/a".to_string()]);
        // Ohne Kollision übernimmt FAT die Schreibweise der Gegenseite.
        let (mut l, mut r) = (mk(&["Doku/Foto.JPG"]), mk(&["doku/foto.jpg"]));
        assert!(reconcile_case(&mut l, &mut r, false, true).is_empty());
        assert_eq!(r.keys().next().unwrap(), Path::new("Doku/Foto.JPG"));
    }

    #[test]
    fn scan_markiert_nur_bei_fat_ziel_und_nicht_auf_normalem_dateisystem() {
        // Auf dem normalen Dateisystem (tmp) bleibt ein Name mit ':' ein ganz normaler Eintrag.
        let base = scratch("fatnormal");
        let (l, r) = (base.join("l"), base.join("r"));
        fs::create_dir_all(&r).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write_timed(&l.join("a:b.txt"), "x", t);
        let cancel = AtomicBool::new(false);
        let plan = scan(&l, &r, Mode::LeftToRight, false, false, &cancel).unwrap();
        assert_eq!(plan[0].reason, Reason::OnlyLeft);
        assert_eq!(plan[0].action, Action::CopyRight);
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod filter_tests {
    use super::*;

    fn entry(reason: Reason, action: Action) -> Entry {
        Entry { rel: "x".into(), is_dir: false, left_size: Some(5), right_size: Some(5), left_mtime: None, right_mtime: None, reason, action }
    }

    #[test]
    fn ausgeblendete_kategorien_werden_nicht_ausgefuehrt() {
        let entries = vec![
            entry(Reason::LeftNewer, Action::CopyRight),
            entry(Reason::OnlyLeft, Action::CopyRight),
            entry(Reason::OnlyLeft, Action::CopyRight),
            entry(Reason::RightNewer, Action::CopyLeft),
        ];
        let f = Filter { only_left: false, right_newer: false, only_right: false, ..Filter::default() };
        let sum = summarize_filtered(&entries, Some(&f));
        assert_eq!((sum.to_right, sum.to_left), (1, 0));
        // Kategorie-Zähler bleiben vollständig.
        assert_eq!((sum.only_left, sum.left_newer, sum.right_newer), (2, 1, 1));
        let plan = plan_for_run(&entries, &f);
        assert_eq!(summarize(&plan).active_actions(), 1);
        assert_eq!(plan.len(), 4);
    }
}

#[cfg(test)]
mod spiegel_tests {
    use super::*;

    #[test]
    fn spiegeln_kopiert_nur_fehlendes_und_aelteres() {
        let m = Mode::LeftToRight;
        assert_eq!(default_action(Reason::OnlyLeft, m, true), Action::CopyRight);
        assert_eq!(default_action(Reason::LeftNewer, m, true), Action::CopyRight);
        assert_eq!(default_action(Reason::RightNewer, m, true), Action::Skip);
        assert_eq!(default_action(Reason::DifferentSize, m, true), Action::Skip);
        assert_eq!(default_action(Reason::Equal, m, true), Action::Skip);
        assert_eq!(default_action(Reason::OnlyRight, m, true), Action::DeleteRight);
        assert_eq!(default_action(Reason::OnlyRight, m, false), Action::Skip);
        let m = Mode::RightToLeft;
        assert_eq!(default_action(Reason::OnlyRight, m, true), Action::CopyLeft);
        assert_eq!(default_action(Reason::RightNewer, m, true), Action::CopyLeft);
        assert_eq!(default_action(Reason::LeftNewer, m, true), Action::Skip);
        assert_eq!(default_action(Reason::OnlyLeft, m, true), Action::DeleteLeft);
    }
}

#[cfg(test)]
mod ausschluss_tests {
    use super::*;
    use crate::syncprofile::Excludes;

    fn write(p: &Path, c: &str, t: SystemTime) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, c).unwrap();
        fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }

    #[test]
    fn rust_target_wird_nicht_gescannt_und_nicht_geloescht() {
        let base = std::env::temp_dir().join(format!("rc-sync-excl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (l, r) = (base.join("l"), base.join("r"));
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write(&l.join("Cargo.toml"), "x", t);
        write(&l.join("src/main.rs"), "fn main(){}", t);
        write(&l.join("target/debug/big.o"), "obj", t);
        write(&r.join("Cargo.toml"), "x", t);
        write(&r.join("target/old.o"), "alt", t);
        fs::create_dir_all(&r).unwrap();
        let cancel = AtomicBool::new(false);
        let opts = ScanOpts { excludes: Excludes { presets: 1, custom: String::new() }, ..Default::default() };
        let plan = scan_with_counts(&l, &r, Mode::LeftToRight, &opts, true, &cancel, &ScanCounts::default()).unwrap();
        assert!(plan.iter().all(|e| !e.rel.starts_with("target")), "{plan:?}");
        assert_eq!(summarize(&plan).delete_right, 0);
        // Ohne Ausschluss sind sie dabei.
        let plan = scan_with_counts(&l, &r, Mode::LeftToRight, &ScanOpts::default(), true, &cancel, &ScanCounts::default()).unwrap();
        assert!(plan.iter().any(|e| e.rel.starts_with("target")));
    }

    #[test]
    fn gruendlich_findet_gleiche_groesse_und_zeit_mit_anderem_inhalt() {
        let base = std::env::temp_dir().join(format!("rc-sync-deep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (l, r) = (base.join("l"), base.join("r"));
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write(&l.join("a.bin"), "AAAA", t);
        write(&r.join("a.bin"), "BBBB", t);
        let cancel = AtomicBool::new(false);
        let normal = scan_with_counts(&l, &r, Mode::Both, &ScanOpts::default(), false, &cancel, &ScanCounts::default()).unwrap();
        assert_eq!(normal[0].reason, Reason::Equal);
        let deep = ScanOpts { deep: true, ..Default::default() };
        let plan = scan_with_counts(&l, &r, Mode::Both, &deep, false, &cancel, &ScanCounts::default()).unwrap();
        assert_eq!(plan[0].reason, Reason::DifferentContent);
        assert_eq!(plan[0].action, Action::Skip);
    }
}
