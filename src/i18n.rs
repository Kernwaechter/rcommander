//! Oberflächensprache (Deutsch / Englisch).
//!
//! Die Quelltexte bleiben deutsch. Beim **Anzeigen** wird übersetzt: erst
//! per Tabelle (`i18n_en.rs`, Schlüssel = deutscher Text, `{}` für
//! eingesetzte Werte), dann per Mustervergleich für formatierte Texte
//! („12 von 40 Dateien“). Unbekannte Texte bleiben deutsch.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Oberflächensprache.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    De,
    En,
}

impl Lang {
    /// Kurzschlüssel für die Einstellungsdatei (`de` oder `en`).
    pub fn key(self) -> &'static str {
        match self {
            Lang::De => "de",
            Lang::En => "en",
        }
    }
    /// Liest den Kurzschlüssel aus der Einstellungsdatei; unbekannte Werte ergeben `None`.
    pub fn from_key(s: &str) -> Option<Lang> {
        match s.trim() {
            "de" => Some(Lang::De),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

/// Aktuelle Sprache (0 = Deutsch, 1 = Englisch); global, damit auch Style-Code ohne `App` übersetzen kann.
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Setzt die Oberflächensprache für alle folgenden Anzeigen.
pub fn set(l: Lang) {
    CURRENT.store(if l == Lang::En { 1 } else { 0 }, Ordering::Relaxed);
}

/// Liefert die aktuell gesetzte Oberflächensprache.
pub fn get() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == 1 { Lang::En } else { Lang::De }
}

/// Sprache des Systems: Deutsch bei `de…`, sonst Englisch.
pub fn detect() -> Lang {
    detect_from(|k| std::env::var(k).ok())
}

/// Wie [`detect`], aber mit austauschbarer Umgebungsabfrage (für Tests). Der erste gesetzte Wert aus `LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG` zählt; `C`/`POSIX` werden übersprungen.
fn detect_from(var: impl Fn(&str) -> Option<String>) -> Lang {
    for k in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Some(v) = var(k) {
            let v = v.trim().to_lowercase();
            if v.is_empty() || v == "c" || v == "posix" {
                continue;
            }
            // LANGUAGE kann eine Liste sein („de:en“): der erste Eintrag zählt.
            let first = v.split(':').next().unwrap_or("");
            return if first.starts_with("de") { Lang::De } else { Lang::En };
        }
    }
    Lang::En
}

/// Muster für formatierte Texte: die festen Stücke zwischen den `{}` des deutschen Schlüssels plus die englische Vorlage.
struct Pattern {
    pieces: Vec<String>,
    en: String,
    weight: usize,
}

/// Die Übersetzungstabellen: exakte Treffer und Muster (nach Länge der festen Anteile sortiert).
struct Tables {
    exact: HashMap<&'static str, &'static str>,
    patterns: Vec<Pattern>,
}

/// Wird beim ersten Gebrauch aus [`crate::i18n_en::EN`] aufgebaut.
static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let mut exact = HashMap::new();
    let mut patterns = Vec::new();
    for &(de, en) in crate::i18n_en::EN {
        exact.insert(de, en);
        if de.contains("{}") {
            let pieces: Vec<String> = de.split("{}").map(str::to_string).collect();
            let weight: usize = pieces.iter().map(|p| p.chars().count()).sum();
            if weight >= 3 {
                patterns.push(Pattern { pieces, en: en.to_string(), weight });
            }
        }
    }
    patterns.sort_by(|a, b| b.weight.cmp(&a.weight));
    Tables { exact, patterns }
});

/// Prüft, ob `s` zum Muster passt, und liefert die eingesetzten Werte (die Teile für die `{}`).
fn match_pattern<'a>(pat: &Pattern, s: &'a str) -> Option<Vec<&'a str>> {
    let first = &pat.pieces[0];
    let last = pat.pieces.last().unwrap();
    if !s.starts_with(first.as_str()) || s.len() < first.len() + last.len() || !s.ends_with(last.as_str()) {
        return None;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    let mut caps = Vec::new();
    for piece in &pat.pieces[1..pat.pieces.len() - 1] {
        let at = if piece.is_empty() { 0 } else { rest.find(piece.as_str())? };
        caps.push(&rest[..at]);
        rest = &rest[at + piece.len()..];
    }
    caps.push(rest);
    Some(caps)
}

/// Setzt die Werte `caps` in die englische Vorlage ein (`{}` der Reihe nach, `{0}`, `{1}` … nach Index).
fn fill(template: &str, caps: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut i = 0;
    while i < template.len() {
        if template[i..].starts_with("{}") {
            if let Some(c) = caps.get(next) {
                out.push_str(&tr_capture(c));
            }
            next += 1;
            i += 2;
        } else if template[i..].starts_with('{')
            && let Some(close) = template[i..].find('}')
            && let Ok(n) = template[i + 1..i + close].parse::<usize>()
        {
            if let Some(c) = caps.get(n) {
                out.push_str(&tr_capture(c));
            }
            i += close + 1;
        } else {
            let ch = template[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Eingesetzte Werte werden nicht übersetzt (es könnten Dateinamen sein) – bis auf
/// Seitenangaben, feste Kategorienamen der Synchronisation und Zählangaben
/// („3 Dateien + 1 Ordner“, die mit einer Ziffer beginnen).
fn tr_capture(c: &str) -> Cow<'_, str> {
    const WORDS: [(&str, &str); 6] = [
        ("links", "left"),
        ("rechts", "right"),
        ("Nur links", "Left only"),
        ("Links neuer", "Left newer"),
        ("Rechts neuer", "Right newer"),
        ("Nur rechts", "Right only"),
    ];
    if let Some((_, en)) = WORDS.iter().find(|(de, _)| *de == c) {
        return Cow::Borrowed(en);
    }
    match c {
        "Konflikte" => return Cow::Borrowed("Conflicts"),
        "Identisch" => return Cow::Borrowed("Identical"),
        _ => {}
    }
    if c.starts_with(|ch: char| ch.is_ascii_digit()) && let Some(en) = translate_en(c) {
        return Cow::Owned(en);
    }
    Cow::Borrowed(c)
}

/// Übersetzt Tastennamen in Kürzeln („Strg+A“ → „Ctrl+A“), wenn sonst nichts passt.
fn shortcuts(s: &str) -> Option<String> {
    const MAP: [(&str, &str); 4] = [("Strg", "Ctrl"), ("Rücktaste", "Backspace"), ("Entf", "Del"), ("Leertaste", "Space")];
    if MAP.iter().any(|(de, _)| s.contains(de)) {
        let mut o = s.to_string();
        for (de, en) in MAP {
            o = o.replace(de, en);
        }
        Some(o)
    } else {
        None
    }
}

/// Übersetzt einen deutschen Anzeigetext ins Englische: erst exakter Treffer, dann Muster, dann zeilenweise, dann Tastennamen. `None` = unverändert lassen.
fn translate_en(s: &str) -> Option<String> {
    if s.trim().is_empty() {
        return None;
    }
    let t = &*TABLES;
    if let Some(en) = t.exact.get(s) {
        return Some((*en).to_string());
    }
    for p in &t.patterns {
        if let Some(caps) = match_pattern(p, s) {
            return Some(fill(&p.en, &caps));
        }
    }
    // Mehrzeilige Texte zeilenweise übersetzen.
    if s.contains('\n') {
        let mut changed = false;
        let parts: Vec<String> = s
            .split('\n')
            .map(|l| match translate_en(l) {
                Some(x) => {
                    changed = true;
                    x
                }
                None => l.to_string(),
            })
            .collect();
        return changed.then(|| parts.join("\n"));
    }
    shortcuts(s)
}

/// Für `iced_stilwahl::set_uebersetzer`: `None` = unverändert.
pub fn hook(s: &str) -> Option<String> {
    if get() == Lang::De { None } else { translate_en(s) }
}

/// Übersetzt einen Anzeigetext in die gewählte Sprache.
pub fn tr<'a>(s: impl Into<Cow<'a, str>>) -> Cow<'a, str> {
    let s = s.into();
    if get() == Lang::De {
        return s;
    }
    match translate_en(&s) {
        Some(en) => Cow::Owned(en),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|(a, _)| *a == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn erkennung_deutsch_und_sonst_englisch() {
        assert_eq!(detect_from(env(&[("LANG", "de_DE.UTF-8")])), Lang::De);
        assert_eq!(detect_from(env(&[("LANG", "en_US.UTF-8")])), Lang::En);
        assert_eq!(detect_from(env(&[("LANG", "fr_FR.UTF-8")])), Lang::En);
        assert_eq!(detect_from(env(&[])), Lang::En);
        assert_eq!(detect_from(env(&[("LC_ALL", "de_AT.UTF-8"), ("LANG", "en_US")])), Lang::De);
        assert_eq!(detect_from(env(&[("LC_ALL", "C"), ("LANG", "de_DE")])), Lang::De);
        assert_eq!(detect_from(env(&[("LANGUAGE", "de:en")])), Lang::De);
    }

    #[test]
    fn tabelle_und_muster() {
        assert_eq!(translate_en("Abbrechen").as_deref(), Some("Cancel"));
        assert_eq!(translate_en("Strg+A").as_deref(), Some("Ctrl+A"));
        assert_eq!(translate_en("12 Treffer – Klick springt zur Datei.").as_deref(), Some("12 matches – click jumps to the file."));
        assert!(translate_en("völlig unbekannt").is_none());
        assert_eq!(translate_en("Nur links (11)").as_deref(), Some("Left only (11)"));
        assert_eq!(translate_en("3 von 10 fehlen").as_deref(), Some("3 of 10 missing"));
        assert_eq!(translate_en("Dateien löschen, die nur rechts existieren (Papierkorb)").as_deref(), Some("Delete files that exist only on the right (trash)"));
        assert_eq!(translate_en("Rechte: rwxr-xr-x").as_deref(), Some("Permissions: rwxr-xr-x"));
        assert_eq!(translate_en("Links:   /a\nRechts:  /b\nModus:   Spiegeln").as_deref(), Some("Left:    /a\nRight:   /b\nMode:    Spiegeln"));
    }

    #[test]
    fn tabelle_hat_keine_doppelten_schluessel() {
        let mut seen = std::collections::HashSet::new();
        for (de, en) in crate::i18n_en::EN {
            assert!(seen.insert(*de), "doppelt: {de}");
            assert_eq!(de.matches("{}").count(), en.matches("{}").count(), "Platzhalter passen nicht: {de}");
        }
    }
}
