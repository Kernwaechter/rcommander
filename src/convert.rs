//! Dateien konvertieren (Audio, Bild, Video) über `ffmpeg`.
//!
//! Wie bei den Netzlaufwerken (`gio`) wird kein eigener Codec-Stack gebaut: `ffmpeg` kann alles
//! Gängige und ist überall installierbar. Dieses Modul kennt Formate, Qualitätsstufen und den Ablauf
//! (Temp-Datei → fertig umbenennen, Fortschritt, Pause, Abbruch, Original behalten oder in den Papierkorb),
//! aber keine Oberfläche.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::ops::Progress;

/// Art der Datei.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Audio,
    Image,
    Video,
}

impl Category {
    /// Alle Kategorien in Anzeigereihenfolge.
    pub const ALLE: [Category; 3] = [Category::Audio, Category::Image, Category::Video];

    /// Anzeigename der Kategorie (wird beim Anzeigen übersetzt).
    pub fn name(self) -> &'static str {
        match self {
            Category::Audio => "Audio",
            Category::Image => "Bild",
            Category::Video => "Video",
        }
    }

    /// Erkennt die Art an der Dateiendung; `None` = nicht konvertierbar.
    pub fn of(path: &Path) -> Option<Category> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "m4a" | "mp3" | "flac" | "wav" | "ogg" | "oga" | "opus" | "aac" | "wma" | "aif" | "aiff" | "alac" | "ape" | "mka" => Some(Category::Audio),
            "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "gif" | "avif" | "heic" => Some(Category::Image),
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "flv" | "wmv" | "mpg" | "mpeg" | "ts" | "3gp" => Some(Category::Video),
            _ => None,
        }
    }
}

/// Zielformat (ein Eintrag je Zeile in [`FORMATS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mp3,
    Flac,
    Wav,
    Ogg,
    Opus,
    M4a,
    Jpg,
    Png,
    Webp,
    Mp4,
    MkvCopy,
    Webm,
    VideoToMp3,
}

/// Ein wählbares Zielformat mit Dateiendung, Kategorie der Quellen und ffmpeg-Parametern je Qualitätsstufe.
pub struct Format {
    pub kind: Kind,
    pub name: &'static str,
    pub ext: &'static str,
    /// Für welche Quellart das Format angeboten wird.
    pub cat: Category,
    /// Verlustfrei, unabhängig von der Qualitätsstufe.
    pub lossless: bool,
}

/// Alle Zielformate in Anzeigereihenfolge. Das erste je Kategorie ist die Vorauswahl.
pub const FORMATS: &[Format] = &[
    Format { kind: Kind::Mp3, name: "MP3", ext: "mp3", cat: Category::Audio, lossless: false },
    Format { kind: Kind::Flac, name: "FLAC (verlustfrei)", ext: "flac", cat: Category::Audio, lossless: true },
    Format { kind: Kind::M4a, name: "M4A (AAC)", ext: "m4a", cat: Category::Audio, lossless: false },
    Format { kind: Kind::Ogg, name: "OGG Vorbis", ext: "ogg", cat: Category::Audio, lossless: false },
    Format { kind: Kind::Opus, name: "Opus", ext: "opus", cat: Category::Audio, lossless: false },
    Format { kind: Kind::Wav, name: "WAV (unkomprimiert)", ext: "wav", cat: Category::Audio, lossless: true },
    Format { kind: Kind::Jpg, name: "JPG", ext: "jpg", cat: Category::Image, lossless: false },
    Format { kind: Kind::Png, name: "PNG (verlustfrei)", ext: "png", cat: Category::Image, lossless: true },
    Format { kind: Kind::Webp, name: "WebP", ext: "webp", cat: Category::Image, lossless: false },
    Format { kind: Kind::Mp4, name: "MP4 (H.264)", ext: "mp4", cat: Category::Video, lossless: false },
    Format { kind: Kind::Webm, name: "WebM (VP9)", ext: "webm", cat: Category::Video, lossless: false },
    Format { kind: Kind::MkvCopy, name: "MKV (nur umpacken, verlustfrei)", ext: "mkv", cat: Category::Video, lossless: true },
    Format { kind: Kind::VideoToMp3, name: "Nur Ton als MP3", ext: "mp3", cat: Category::Video, lossless: false },
];

/// Indizes der Formate einer Kategorie.
pub fn formats_of(cat: Category) -> Vec<usize> {
    FORMATS.iter().enumerate().filter(|(_, f)| f.cat == cat).map(|(i, _)| i).collect()
}

/// Die drei Qualitätsstufen: Maximal, Hoch, Kompakt (Index 0–2).
pub const LEVELS: [&str; 3] = ["Maximal – kaum Verlust", "Hoch", "Kompakt"];

/// Was eine Qualitätsstufe für das Format konkret bedeutet.
pub fn level_hint(kind: Kind, level: usize) -> &'static str {
    let l = level.min(2);
    match kind {
        Kind::Mp3 | Kind::VideoToMp3 => ["VBR V0, ca. 245 kbit/s – höchste VBR-Qualität von LAME", "VBR V2, ca. 190 kbit/s", "VBR V5, ca. 130 kbit/s"][l],
        Kind::M4a => ["AAC 256 kbit/s", "AAC 192 kbit/s", "AAC 128 kbit/s"][l],
        Kind::Ogg => ["Vorbis Qualität 8 (ca. 256 kbit/s)", "Vorbis Qualität 6 (ca. 192 kbit/s)", "Vorbis Qualität 4 (ca. 128 kbit/s)"][l],
        Kind::Opus => ["Opus 192 kbit/s", "Opus 128 kbit/s", "Opus 96 kbit/s"][l],
        Kind::Flac | Kind::Wav | Kind::Png | Kind::MkvCopy => "verlustfrei – die Stufe hat keinen Einfluss",
        Kind::Jpg => ["JPG Qualität ca. 98 %", "JPG Qualität ca. 92 %", "JPG Qualität ca. 80 %"][l],
        Kind::Webp => ["WebP verlustfrei (lossless)", "WebP Qualität 92", "WebP Qualität 80"][l],
        Kind::Mp4 => ["H.264 CRF 16 (visuell praktisch verlustfrei), Ton AAC 256 kbit/s", "H.264 CRF 20, Ton AAC 192 kbit/s", "H.264 CRF 24, Ton AAC 128 kbit/s"][l],
        Kind::Webm => ["VP9 CRF 24, Ton Opus 192 kbit/s", "VP9 CRF 31, Ton Opus 128 kbit/s", "VP9 CRF 36, Ton Opus 96 kbit/s"][l],
    }
}

/// Erzeugt dabei wieder verlustbehaftete Daten?
pub fn is_lossy_target(kind: Kind, level: usize) -> bool {
    match kind {
        Kind::Flac | Kind::Wav | Kind::Png | Kind::MkvCopy => false,
        Kind::Webp => level != 0,
        _ => true,
    }
}

/// Ist ein Codec verlustbehaftet (nach `ffprobe`-Namen)?
pub fn codec_is_lossy(codec: &str) -> bool {
    !(codec.starts_with("pcm_") || matches!(codec, "flac" | "alac" | "ape" | "wavpack" | "tta" | "png" | "bmp" | "tiff"))
}

/// Die Argumente zwischen Eingabe und Ausgabe. `cover`: Titelbild mitnehmen (nur wo es das Format kann).
fn args(kind: Kind, level: usize, cover: bool) -> Vec<String> {
    let l = level.min(2);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    // Audio: erste Tonspur, optional Titelbild unverändert übernehmen, Tags (inkl. Titel/Künstler) kopieren.
    let audio = |codec: &[&str], with_cover: bool| {
        let mut a = s(&["-map_metadata", "0", "-map", "0:a:0"]);
        if with_cover && cover {
            a.extend(s(&["-map", "0:v:0?", "-c:v", "copy", "-disposition:v", "attached_pic"]));
        } else {
            a.push("-vn".into());
        }
        a.extend(s(codec));
        a
    };
    match kind {
        Kind::Mp3 | Kind::VideoToMp3 => {
            let q = ["0", "2", "5"][l];
            let mut a = audio(&["-c:a", "libmp3lame", "-q:a", q], kind == Kind::Mp3);
            a.extend(s(&["-id3v2_version", "3"]));
            a
        }
        Kind::Flac => audio(&["-c:a", "flac", "-compression_level", "8"], true),
        Kind::Wav => audio(&["-c:a", if l == 0 { "pcm_s24le" } else { "pcm_s16le" }], false),
        Kind::M4a => audio(&["-c:a", "aac", "-b:a", ["256k", "192k", "128k"][l]], true),
        Kind::Ogg => audio(&["-c:a", "libvorbis", "-q:a", ["8", "6", "4"][l]], false),
        Kind::Opus => audio(&["-c:a", "libopus", "-b:a", ["192k", "128k", "96k"][l]], false),
        Kind::Jpg => s(&["-map_metadata", "0", "-frames:v", "1", "-c:v", "mjpeg", "-q:v", ["1", "3", "6"][l]]),
        Kind::Png => s(&["-map_metadata", "0", "-frames:v", "1", "-c:v", "png", "-compression_level", "9"]),
        Kind::Webp => {
            let mut a = s(&["-map_metadata", "0", "-frames:v", "1", "-c:v", "libwebp"]);
            a.extend(s(if l == 0 { &["-lossless", "1", "-quality", "100"] } else if l == 1 { &["-quality", "92"] } else { &["-quality", "80"] }));
            a
        }
        Kind::Mp4 => {
            let mut a = s(&["-map_metadata", "0", "-map", "0:v:0", "-map", "0:a?", "-c:v", "libx264", "-preset", "slow", "-pix_fmt", "yuv420p", "-crf", ["16", "20", "24"][l]]);
            a.extend(s(&["-c:a", "aac", "-b:a", ["256k", "192k", "128k"][l], "-movflags", "+faststart"]));
            a
        }
        Kind::Webm => {
            let mut a = s(&["-map_metadata", "0", "-map", "0:v:0", "-map", "0:a?", "-c:v", "libvpx-vp9", "-b:v", "0", "-crf", ["24", "31", "36"][l], "-row-mt", "1"]);
            a.extend(s(&["-c:a", "libopus", "-b:a", ["192k", "128k", "96k"][l]]));
            a
        }
        Kind::MkvCopy => s(&["-map", "0", "-c", "copy"]),
    }
}

/// Ob Titelbilder bei diesem Format überhaupt versucht werden (dann gibt es einen zweiten Versuch ohne).
fn tries_cover(kind: Kind) -> bool {
    matches!(kind, Kind::Mp3 | Kind::Flac | Kind::M4a)
}

/// Ob `ffmpeg` aufrufbar ist.
pub fn have_ffmpeg() -> bool {
    Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Codec der ersten Tonspur bzw. des ersten Videostreams (für den Verlust-Hinweis); braucht `ffprobe`.
pub fn probe_codec(path: &Path, cat: Category) -> Option<String> {
    let stream = if cat == Category::Audio { "a:0" } else { "v:0" };
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", stream, "-show_entries", "stream=codec_name", "-of", "csv=p=0"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Dauer einer Mediendatei in Sekunden (über `ffprobe`); `None`, wenn sie sich nicht bestimmen lässt. Dient der Prozentanzeige.
fn probe_duration(path: &Path) -> Option<f64> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().filter(|d| *d > 0.0)
}

/// Ein Konvertierungsauftrag.
#[derive(Clone, Debug)]
pub struct ConvertJob {
    pub items: Vec<PathBuf>,
    /// Index in [`FORMATS`].
    pub format: usize,
    pub level: usize,
    /// Zielordner; `None` = neben der Quelldatei.
    pub dest: Option<PathBuf>,
    /// Original nach erfolgreicher Umwandlung in den Papierkorb verschieben.
    pub delete_original: bool,
}

/// Zieldatei für eine Quelle.
pub fn target_path(src: &Path, dest: Option<&Path>, ext: &str) -> PathBuf {
    let dir = dest.map(Path::to_path_buf).unwrap_or_else(|| src.parent().map(Path::to_path_buf).unwrap_or_default());
    let stem = src.file_stem().map(|s| s.to_os_string()).unwrap_or_default();
    let mut name = stem;
    name.push(".");
    name.push(ext);
    dir.join(name)
}

/// Sendet ein Signal (`-STOP`/`-CONT`) an einen Prozess – so werden laufende ffmpeg-Läufe pausiert und fortgesetzt.
fn send_signal(pid: u32, sig: &str) {
    let _ = Command::new("kill").arg(sig).arg(pid.to_string()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Führt `ffmpeg` für eine Datei aus. `on_frac` meldet 0.0..1.0. Ok(()) = fertige Datei liegt bei `tmp`.
fn run_ffmpeg(src: &Path, tmp: &Path, extra: &[String], duration: Option<f64>, cancel: &AtomicBool, pause: &AtomicBool, on_frac: &mut dyn FnMut(f32)) -> Result<(), String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-progress", "pipe:1", "-nostats", "-y", "-i"]);
    cmd.arg(src);
    cmd.args(extra);
    // Das Format ergibt sich aus der Endung der Temp-Datei (`….rcconv.mp3`).
    cmd.arg(tmp);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("ffmpeg ließ sich nicht starten: {e}"))?;
    let pid = child.id();
    let stdout = child.stdout.take().ok_or("keine Ausgabe von ffmpeg")?;
    let mut stderr = child.stderr.take().ok_or("keine Fehlerausgabe von ffmpeg")?;
    let done = AtomicBool::new(false);
    let mut err_text = String::new();
    let status = std::thread::scope(|s| {
        // Wächter: setzt Abbruch und Pause per Signal um, auch wenn ffmpeg gerade keine Ausgabe liefert.
        s.spawn(|| {
            let mut stopped = false;
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    send_signal(pid, "-CONT");
                    send_signal(pid, "-KILL");
                    return;
                }
                let want = pause.load(Ordering::Relaxed);
                if want != stopped {
                    send_signal(pid, if want { "-STOP" } else { "-CONT" });
                    stopped = want;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        });
        let err_reader = s.spawn(|| {
            let mut t = String::new();
            let _ = stderr.read_to_string(&mut t);
            t
        });
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            // `out_time_us` (und das gleichnamig falsch benannte `out_time_ms`) sind Mikrosekunden.
            if let Some(us) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")).and_then(|v| v.trim().parse::<i64>().ok())
                && let Some(d) = duration
            {
                on_frac(((us as f64 / 1e6) / d).clamp(0.0, 1.0) as f32);
            }
        }
        let st = child.wait();
        done.store(true, Ordering::Relaxed);
        err_text = err_reader.join().unwrap_or_default();
        st
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("Abgebrochen".into());
    }
    match status {
        Ok(st) if st.success() => Ok(()),
        Ok(_) => Err(err_text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg ist fehlgeschlagen").trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Führt den Auftrag aus (im Arbeits-Thread). Fortschritt: `items_done`/`items_total` und `fraction` über alle Dateien.
pub fn run(job: ConvertJob, cancel: &AtomicBool, pause: &AtomicBool, report: &mut dyn FnMut(&Progress)) -> Result<String, String> {
    if !have_ffmpeg() {
        return Err("ffmpeg wurde nicht gefunden. Bitte installieren (z. B. „sudo apt install ffmpeg“).".into());
    }
    let fmt = FORMATS.get(job.format).ok_or("Unbekanntes Zielformat")?;
    let n = job.items.len();
    let mut p = Progress { items_total: n, fraction: Some(0.0), ..Default::default() };
    let (mut ok, mut skipped, mut errors) = (0usize, 0usize, Vec::<String>::new());
    if let Some(d) = &job.dest {
        fs::create_dir_all(d).map_err(|e| format!("Zielordner „{}“: {e}", d.display()))?;
    }
    for (i, src) in job.items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Abgebrochen".into());
        }
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        p.current = name.clone();
        p.items_done = i;
        p.fraction = Some(i as f32 / n as f32);
        report(&p);
        let out = target_path(src, job.dest.as_deref(), fmt.ext);
        // Nie die Quelle selbst oder eine vorhandene Datei überschreiben.
        if out == *src || out.exists() {
            skipped += 1;
            continue;
        }
        let mut tmp_name: OsString = ".".into();
        tmp_name.push(out.file_name().unwrap_or_default());
        tmp_name.push(".rcconv.");
        tmp_name.push(fmt.ext);
        let tmp = out.with_file_name(tmp_name);
        let duration = probe_duration(src);
        let mut frac_cb = |f: f32| {
            p.fraction = Some((i as f32 + f) / n as f32);
            report(&p);
        };
        let mut result = run_ffmpeg(src, &tmp, &args(fmt.kind, job.level, true), duration, cancel, pause, &mut frac_cb);
        // Manche Titelbilder passen nicht ins Zielformat: dann ohne Bild nochmal versuchen.
        if result.is_err() && tries_cover(fmt.kind) && !cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&tmp);
            result = run_ffmpeg(src, &tmp, &args(fmt.kind, job.level, false), duration, cancel, pause, &mut frac_cb);
        }
        match result {
            Ok(()) if fs::metadata(&tmp).map(|m| m.len() > 0).unwrap_or(false) => {
                if let Err(e) = fs::rename(&tmp, &out) {
                    let _ = fs::remove_file(&tmp);
                    errors.push(format!("{name}: {e}"));
                    continue;
                }
                // Änderungszeit der Quelle übernehmen, damit die Sortierung nach Datum stimmt.
                if let Ok(mtime) = fs::metadata(src).and_then(|m| m.modified())
                    && let Ok(f) = fs::File::options().write(true).open(&out)
                {
                    let _ = f.set_modified(mtime);
                }
                ok += 1;
                if job.delete_original
                    && let Err(e) = trash::delete(src)
                {
                    errors.push(format!("{name}: Original konnte nicht in den Papierkorb: {e}"));
                }
            }
            Ok(()) => {
                let _ = fs::remove_file(&tmp);
                errors.push(format!("{name}: leere Ausgabedatei"));
            }
            Err(e) if e.contains("Abgebrochen") => {
                let _ = fs::remove_file(&tmp);
                return Err("Abgebrochen".into());
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                errors.push(format!("{name}: {e}"));
            }
        }
    }
    p.items_done = n;
    p.fraction = Some(1.0);
    report(&p);
    let mut msg = format!("{ok} von {n} Datei(en) nach {} konvertiert", fmt.name);
    if skipped > 0 {
        msg.push_str(&format!(", {skipped} übersprungen (Ziel existiert schon)"));
    }
    if errors.is_empty() {
        Ok(msg)
    } else {
        let shown: Vec<_> = errors.iter().take(4).cloned().collect();
        let more = if errors.len() > 4 { format!("\n… und {} weitere", errors.len() - 4) } else { String::new() };
        Err(format!("{msg}.\nFehlgeschlagen:\n{}{more}", shown.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("rc-conv-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn ffmpeg(args: &[&str]) -> bool {
        Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).stdin(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
    }

    fn quiet(_: &Progress) {}

    #[test]
    fn kategorien_und_zielpfade() {
        assert_eq!(Category::of(Path::new("a/B.M4A")), Some(Category::Audio));
        assert_eq!(Category::of(Path::new("x.PNG")), Some(Category::Image));
        assert_eq!(Category::of(Path::new("x.mkv")), Some(Category::Video));
        assert_eq!(Category::of(Path::new("x.txt")), None);
        assert_eq!(target_path(Path::new("/m/a.b.m4a"), None, "mp3"), PathBuf::from("/m/a.b.mp3"));
        assert_eq!(target_path(Path::new("/m/a.m4a"), Some(Path::new("/o")), "flac"), PathBuf::from("/o/a.flac"));
        assert!(codec_is_lossy("aac") && codec_is_lossy("mp3") && !codec_is_lossy("alac") && !codec_is_lossy("pcm_s16le"));
        // Jede Kategorie hat mindestens ein Format.
        for c in Category::ALLE {
            assert!(!formats_of(c).is_empty());
        }
    }

    #[test]
    fn audio_nach_mp3_in_anderen_ordner_original_bleibt() {
        if !have_ffmpeg() {
            return;
        }
        let base = scratch("mp3");
        let src = base.join("ton.m4a");
        assert!(ffmpeg(&["-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-c:a", "aac", src.to_str().unwrap()]));
        let mp3 = FORMATS.iter().position(|f| f.kind == Kind::Mp3).unwrap();
        let job = ConvertJob { items: vec![src.clone()], format: mp3, level: 0, dest: Some(base.join("out")), delete_original: false };
        let mut last = 0.0;
        let msg = run(job.clone(), &AtomicBool::new(false), &AtomicBool::new(false), &mut |p| last = p.fraction.unwrap_or(0.0)).unwrap();
        assert!(msg.starts_with("1 von 1"), "{msg}");
        assert!(base.join("out/ton.mp3").metadata().unwrap().len() > 1000);
        assert!(src.exists());
        assert_eq!(last, 1.0);
        assert_eq!(probe_codec(&base.join("out/ton.mp3"), Category::Audio).as_deref(), Some("mp3"));
        // Zweiter Lauf: Ziel existiert → übersprungen, nichts überschrieben.
        let msg = run(job, &AtomicBool::new(false), &AtomicBool::new(false), &mut quiet).unwrap();
        assert!(msg.contains("1 übersprungen"), "{msg}");
        // Keine Temp-Reste.
        assert!(fs::read_dir(base.join("out")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("rcconv")));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn tags_und_titelbild_bleiben_erhalten() {
        if !have_ffmpeg() {
            return;
        }
        let base = scratch("tags");
        let (cover, src) = (base.join("c.png"), base.join("lied.m4a"));
        assert!(ffmpeg(&["-f", "lavfi", "-i", "color=c=blue:s=64x64", "-frames:v", "1", cover.to_str().unwrap()]));
        assert!(ffmpeg(&[
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-i", cover.to_str().unwrap(), "-map", "0:a", "-map", "1:v", "-c:a", "aac", "-c:v", "copy",
            "-disposition:v", "attached_pic", "-metadata", "title=Mein Lied", "-metadata", "artist=Ich", src.to_str().unwrap()
        ]));
        let mp3 = FORMATS.iter().position(|f| f.kind == Kind::Mp3).unwrap();
        let job = ConvertJob { items: vec![src], format: mp3, level: 0, dest: None, delete_original: false };
        run(job, &AtomicBool::new(false), &AtomicBool::new(false), &mut quiet).unwrap();
        let out = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format_tags=title,artist:stream=codec_type", "-of", "default=nw=1"]).arg(base.join("lied.mp3")).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(text.contains("TAG:title=Mein Lied") && text.contains("TAG:artist=Ich"), "{text}");
        assert!(text.contains("codec_type=video"), "Titelbild fehlt: {text}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn bild_verlustfrei_und_fehler_werden_gemeldet() {
        if !have_ffmpeg() {
            return;
        }
        let base = scratch("img");
        let src = base.join("bild.png");
        assert!(ffmpeg(&["-f", "lavfi", "-i", "color=c=red:s=64x64", "-frames:v", "1", src.to_str().unwrap()]));
        let webp = FORMATS.iter().position(|f| f.kind == Kind::Webp).unwrap();
        let job = ConvertJob { items: vec![src.clone()], format: webp, level: 0, dest: None, delete_original: false };
        run(job, &AtomicBool::new(false), &AtomicBool::new(false), &mut quiet).unwrap();
        assert!(base.join("bild.webp").exists());
        // Kaputte Quelle: Fehler mit Dateiname, keine Zieldatei, keine Temp-Reste.
        let kaputt = base.join("kaputt.png");
        fs::write(&kaputt, "kein bild").unwrap();
        let jpg = FORMATS.iter().position(|f| f.kind == Kind::Jpg).unwrap();
        let job = ConvertJob { items: vec![kaputt], format: jpg, level: 0, dest: None, delete_original: true };
        let e = run(job, &AtomicBool::new(false), &AtomicBool::new(false), &mut quiet).unwrap_err();
        assert!(e.contains("kaputt.png"), "{e}");
        assert!(!base.join("kaputt.jpg").exists());
        assert!(base.join("kaputt.png").exists(), "Original darf bei Fehler nie gelöscht werden");
        assert!(fs::read_dir(&base).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("rcconv")));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn abbruch_raeumt_auf() {
        if !have_ffmpeg() {
            return;
        }
        let base = scratch("cancel");
        let src = base.join("lang.wav");
        assert!(ffmpeg(&["-f", "lavfi", "-i", "sine=frequency=440:duration=1", src.to_str().unwrap()]));
        let flac = FORMATS.iter().position(|f| f.kind == Kind::Flac).unwrap();
        let job = ConvertJob { items: vec![src], format: flac, level: 0, dest: None, delete_original: false };
        let e = run(job, &AtomicBool::new(true), &AtomicBool::new(false), &mut quiet).unwrap_err();
        assert!(e.contains("Abgebrochen"));
        assert!(!base.join("lang.flac").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
