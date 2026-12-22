//! Interner Dateibetrachter (F3): Text, Bilder und ein Hex-Dump für alles andere.
//!
//! Gelesen wird höchstens ein Ausschnitt (`MAX_BYTES`), damit F3 auf einer 4-GB-Datei
//! nicht die Oberfläche einfriert. Die Erkennung ist einfach und robust: Bild nach
//! Endung, sonst Text, wenn es gültiges UTF-8 ohne NUL-Bytes ist, sonst Hex.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// So viel wird höchstens von einer Datei gelesen.
pub const MAX_BYTES: usize = 512 * 1024;
/// Hex-Dump zeigt höchstens so viele Bytes (16 pro Zeile).
const MAX_HEX: usize = 64 * 1024;

/// Was der Betrachter anzeigt.
pub enum Content {
    /// Text; `true` heißt: Datei war länger und wurde abgeschnitten.
    Text(String, bool),
    /// Hex-Dump als fertiger Text; `true` = abgeschnitten.
    Hex(String, bool),
    /// Rastergrafik (png, jpg, gif, bmp, webp).
    Image(PathBuf),
    /// Vektorgrafik (svg).
    Svg(PathBuf),
    /// Lesefehler.
    Error(String),
}

/// Ein Textstück einer Zeile mit Farbe und Schnitt (Ergebnis der Syntaxfärbung, ohne Bezug zur Oberfläche).
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    /// `None` = Standardtextfarbe.
    pub rgb: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
}

/// So viele Zeilen werden höchstens gefärbt (danach unformatiert), damit F3 auch auf riesigen Dateien sofort aufgeht.
const MAX_HL_LINES: usize = 6000;

/// Markdown-Datei (nach Endung)?
pub fn is_markdown(path: &Path) -> bool {
    matches!(path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref(), Some("md" | "markdown" | "mdown" | "mkd"))
}

/// Name, nach dem die Grammatik gesucht wird: die Endung (`rs`, `py` …), sonst der Dateiname (`Makefile`, `Dockerfile`).
pub fn highlight_token(path: &Path) -> Option<String> {
    path.extension().map(|e| e.to_string_lossy().into_owned()).or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// Färbt Quelltext zeilenweise. `dark`: Farbschema für dunklen Hintergrund. `None`, wenn die Sprache unbekannt ist
/// (dann kommt kein einziges farbiges Stück heraus) – der Aufrufer zeigt den Text dann schlicht an.
pub fn highlight(text: &str, token: &str, dark: bool) -> Option<Vec<Vec<Span>>> {
    use iced::highlighter::{Settings, Stream, Theme};
    let theme = if dark { Theme::Base16Eighties } else { Theme::InspiredGitHub };
    let mut stream = Stream::new(&Settings { theme, token: token.to_string() });
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut any = false;
    for (i, line) in text.lines().enumerate() {
        if i >= MAX_HL_LINES {
            lines.push(vec![Span { text: line.to_string(), rgb: None, bold: false, italic: false }]);
            continue;
        }
        let mut spans = Vec::new();
        let mut at = 0;
        let ranges: Vec<_> = stream.highlight_line(line).collect();
        for (range, hl) in ranges {
            if range.start > at {
                spans.push(Span { text: line[at..range.start].to_string(), rgb: None, bold: false, italic: false });
            }
            let rgb = hl.color().map(|c| [(c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8]);
            let font = hl.font();
            any |= rgb.is_some();
            spans.push(Span {
                text: line[range.clone()].to_string(),
                rgb,
                bold: font.is_some_and(|f| f.weight == iced::font::Weight::Bold),
                italic: font.is_some_and(|f| f.style == iced::font::Style::Italic),
            });
            at = range.end;
        }
        if at < line.len() {
            spans.push(Span { text: line[at..].to_string(), rgb: None, bold: false, italic: false });
        }
        stream.commit();
        lines.push(spans);
    }
    any.then_some(lines)
}

/// Lädt den Inhalt zur Anzeige.
pub fn load(path: &Path) -> Content {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" => return Content::Image(path.to_path_buf()),
        "svg" => return Content::Svg(path.to_path_buf()),
        _ => {}
    }
    let mut buf = Vec::new();
    let read = File::open(path).and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut buf));
    if let Err(e) = read {
        return Content::Error(e.to_string());
    }
    let truncated = buf.len() > MAX_BYTES;
    buf.truncate(MAX_BYTES);
    classify(&buf, truncated)
}

/// Entscheidet zwischen Text und Hex (getrennt, damit testbar).
pub fn classify(buf: &[u8], truncated: bool) -> Content {
    let binary = buf.iter().take(8192).any(|b| *b == 0);
    // Wurde mitten in einem UTF-8-Zeichen abgeschnitten, ist der Rest trotzdem gültig: nur das Ende kappen.
    let text = if binary { None } else { std::str::from_utf8(buf).ok().or_else(|| utf8_prefix(buf)) };
    match text {
        Some(t) => Content::Text(t.replace('\t', "    "), truncated),
        None => Content::Hex(hex_dump(buf), truncated || buf.len() > MAX_HEX),
    }
}

/// Längster gültiger UTF-8-Anfang, falls nur die letzten 1–3 Bytes eines Zeichens fehlen.
fn utf8_prefix(buf: &[u8]) -> Option<&str> {
    match std::str::from_utf8(buf) {
        Ok(s) => Some(s),
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&buf[..e.valid_up_to()]).ok(),
        Err(_) => None,
    }
}

/// Klassischer Hex-Dump: Offset, 16 Bytes hex, ASCII-Spalte.
pub fn hex_dump(buf: &[u8]) -> String {
    let mut out = String::new();
    for (i, chunk) in buf.iter().take(MAX_HEX).collect::<Vec<_>>().chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", i * 16));
        for j in 0..16 {
            match chunk.get(j) {
                Some(b) => out.push_str(&format!("{b:02x} ")),
                None => out.push_str("   "),
            }
            if j == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        for b in chunk {
            out.push(if (0x20..0x7f).contains(*b) { **b as char } else { '.' });
        }
        out.push_str("|\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_wird_erkannt() {
        assert!(matches!(classify("Grüße\n".as_bytes(), false), Content::Text(..)));
    }

    #[test]
    fn nul_bytes_sind_hex() {
        assert!(matches!(classify(&[0x7f, b'E', b'L', b'F', 0, 1, 2], false), Content::Hex(..)));
    }

    #[test]
    fn abgeschnittenes_utf8_bleibt_text() {
        let s = "aä".as_bytes(); // 'ä' = 2 Bytes
        assert!(matches!(classify(&s[..2], true), Content::Text(t, true) if t == "a"));
    }

    #[test]
    fn quelltext_wird_gefaerbt_und_unbekanntes_nicht() {
        let code = "fn main() {\n    let x = 1; // Kommentar\n    println!(\"hi\");\n}\n";
        let hl = highlight(code, "rs", true).expect("Rust ist bekannt");
        assert_eq!(hl.len(), 4);
        // Text bleibt unverändert: Spans einer Zeile ergeben wieder die Zeile.
        for (spans, line) in hl.iter().zip(code.lines()) {
            assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), line);
        }
        assert!(hl[0].iter().any(|s| s.rgb.is_some()));
        assert!(highlight("nur Text", "gibtsnicht", true).is_none());
        assert!(highlight("# Titel", "md", false).is_some());
    }

    #[test]
    fn markdown_und_token() {
        assert!(is_markdown(Path::new("a/README.MD")) && !is_markdown(Path::new("a.rs")));
        assert_eq!(highlight_token(Path::new("x/main.rs")).as_deref(), Some("rs"));
        assert_eq!(highlight_token(Path::new("x/Makefile")).as_deref(), Some("Makefile"));
    }

    #[test]
    fn grosse_datei_faerbt_schnell_genug() {
        let code = "fn f(a: u32) -> u32 { a + 1 } // x\n".repeat(12_000);
        let t0 = std::time::Instant::now();
        let hl = highlight(&code, "rs", true).unwrap();
        eprintln!("12000 Zeilen gefärbt in {:?}", t0.elapsed());
        assert_eq!(hl.len(), 12_000);
    }

    #[test]
    fn hex_zeile() {
        let d = hex_dump(b"AB");
        assert!(d.starts_with("00000000  41 42 "));
        assert!(d.contains("|AB|"));
    }
}
