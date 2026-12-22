//! Dateioperationen: Kopieren, Verschieben, Löschen (Papierkorb oder endgültig).
//!
//! Die Funktionen laufen in einem eigenen Thread (die Oberfläche bleibt flüssig), melden
//! ihren Fortschritt über einen Rückruf und lassen sich über ein Abbruch-Flag stoppen.
//! Alles hier ist oberflächenfrei und deshalb per Unit-Test prüfbar.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Größe eines Kopierblocks in Bytes; danach wird Fortschritt gemeldet und Abbruch geprüft.
const CHUNK: usize = 1024 * 1024;

/// Verhalten bei bereits vorhandenen Zieldateien beim Kopieren und Verschieben.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// Nichts überschreiben (vorhandene Ziele überspringen).
    Skip,
    /// Nur ältere Zieldateien überschreiben (Quelle muss neuer als Ziel sein).
    IfNewer,
    /// Alles überschreiben.
    All,
}

/// Eine Aufgabe für den Arbeits-Thread.
#[derive(Clone, Debug)]
pub enum Job {
    /// Elemente in den Zielordner kopieren.
    Copy { items: Vec<PathBuf>, dest: PathBuf, overwrite: Overwrite },
    /// Elemente in den Zielordner verschieben.
    Move { items: Vec<PathBuf>, dest: PathBuf, overwrite: Overwrite },
    /// Elemente löschen, entweder in den Papierkorb oder endgültig.
    Delete { items: Vec<PathBuf>, permanent: bool },
    /// Dateien mit `ffmpeg` in ein anderes Format umwandeln.
    Convert(crate::convert::ConvertJob),
}

/// Fortschrittsmeldung für die Anzeige.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// Name der Datei, die gerade bearbeitet wird.
    pub current: String,
    /// Bereits verarbeitete Bytes.
    pub done: u64,
    /// Gesamtzahl der Bytes (bei Löschen: 0).
    pub total: u64,
    /// Bereits fertige Elemente.
    pub items_done: usize,
    /// Alle Elemente der obersten Ebene.
    pub items_total: usize,
    /// Gesamtfortschritt 0.0..=1.0, wenn Bytes nicht aussagekräftig sind (Konvertieren).
    pub fraction: Option<f32>,
}

/// Interner Zustand während eines Laufs.
struct Ctx<'a> {
    /// Abbruch-Flag der Oberfläche.
    cancel: &'a AtomicBool,
    /// Pause-Flag der Oberfläche: solange gesetzt, wartet der Lauf zwischen zwei Blöcken.
    pause: &'a AtomicBool,
    /// Laufende Fortschrittswerte.
    progress: Progress,
    /// Rückruf zur Oberfläche.
    report: &'a mut dyn FnMut(&Progress),
    /// Verhalten bei bereits vorhandenen Zielen.
    overwrite: Overwrite,
    /// Wegen Konflikt übersprungene Einträge.
    skipped: usize,
}

/// Entscheidet anhand der gewählten Regel, ob ein vorhandenes Ziel überschrieben wird.
fn should_overwrite(policy: Overwrite, src_meta: &fs::Metadata, dst_meta: &fs::Metadata) -> bool {
    match policy {
        Overwrite::All => true,
        Overwrite::Skip => false,
        Overwrite::IfNewer => match (src_meta.modified(), dst_meta.modified()) {
            (Ok(s), Ok(d)) => s > d,
            _ => false,
        },
    }
}

/// Wartet, solange pausiert ist (bricht das Warten bei Abbruch ab).
fn wait_paused(pause: &AtomicBool, cancel: &AtomicBool) {
    while pause.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

/// Fehler für „vom Benutzer abgebrochen“.
fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "Abgebrochen")
}

/// Summiert Bytes aller Dateien unterhalb von `path` (Links zählen nicht mit).
fn tally(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_dir() {
        fs::read_dir(path).map(|rd| rd.flatten().map(|e| tally(&e.path())).sum()).unwrap_or(0)
    } else if meta.is_file() {
        meta.len()
    } else {
        0
    }
}

/// Kopiert ein Element (Datei, Ordner oder Link) rekursiv nach `dst`.
fn copy_item(ctx: &mut Ctx, src: &Path, dst: &Path) -> io::Result<()> {
    wait_paused(ctx.pause, ctx.cancel);
    if ctx.cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        if let Ok(dst_meta) = dst.symlink_metadata() {
            if !should_overwrite(ctx.overwrite, &meta, &dst_meta) {
                ctx.skipped += 1;
                return Ok(());
            }
            fs::remove_file(dst)?;
        }
        std::os::unix::fs::symlink(fs::read_link(src)?, dst)?;
    } else if meta.is_dir() {
        match fs::symlink_metadata(dst) {
            Ok(m) if !m.is_dir() => return Err(io::Error::other(format!("{} ist kein Ordner", dst.display()))),
            Ok(_) => {} // vorhandenen Ordner zusammenführen
            Err(_) => fs::create_dir(dst)?,
        }
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_item(ctx, &entry.path(), &dst.join(entry.file_name()))?;
        }
        // Rechte erst am Ende setzen, sonst wäre ein schreibgeschützter Ordner nicht befüllbar.
        let _ = fs::set_permissions(dst, meta.permissions());
    } else if meta.is_file() {
        ctx.progress.current = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Ok(dst_meta) = dst.symlink_metadata()
            && !should_overwrite(ctx.overwrite, &meta, &dst_meta)
        {
            ctx.skipped += 1;
            ctx.progress.done += meta.len();
            (ctx.report)(&ctx.progress);
            return Ok(());
        }
        let mut input = fs::File::open(src)?;
        let mut output = fs::File::create(dst)?;
        let mut buf = vec![0u8; CHUNK];
        loop {
            wait_paused(ctx.pause, ctx.cancel);
            if ctx.cancel.load(Ordering::Relaxed) {
                drop(output);
                let _ = fs::remove_file(dst); // halbe Datei nicht liegen lassen
                return Err(cancelled());
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n])?;
            ctx.progress.done += n as u64;
            (ctx.report)(&ctx.progress);
        }
        // Änderungszeit der Quelle erhalten, damit wiederholtes „Nur ältere überschreiben“ zuverlässig bleibt.
        if let Ok(mtime) = meta.modified() {
            let _ = output.set_modified(mtime);
        }
        let _ = fs::set_permissions(dst, meta.permissions());
    }
    Ok(())
}

/// Liegt `dest` innerhalb von `src` (Kopieren eines Ordners in sich selbst)?
fn inside(dest: &Path, src: &Path) -> bool {
    match (fs::canonicalize(dest), fs::canonicalize(src)) {
        (Ok(d), Ok(s)) => d.starts_with(s),
        _ => false,
    }
}

/// Entfernt ein Element endgültig.
fn remove_item(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

/// Führt eine Aufgabe aus. Gibt eine kurze Zusammenfassung oder eine Fehlermeldung zurück.
#[cfg(test)]
pub fn run(job: Job, cancel: &AtomicBool, report: &mut dyn FnMut(&Progress)) -> Result<String, String> {
    run_with_pause(job, cancel, &AtomicBool::new(false), report)
}

/// Wie `run`, lässt sich aber über `pause` anhalten und wieder fortsetzen.
pub fn run_with_pause(job: Job, cancel: &AtomicBool, pause: &AtomicBool, report: &mut dyn FnMut(&Progress)) -> Result<String, String> {
    match job {
        Job::Copy { items, dest, overwrite } => transfer(items, dest, overwrite, false, cancel, pause, report),
        Job::Move { items, dest, overwrite } => transfer(items, dest, overwrite, true, cancel, pause, report),
        Job::Convert(job) => crate::convert::run(job, cancel, pause, report),
        Job::Delete { items, permanent } => {
            let total = items.len();
            let mut p = Progress { items_total: total, ..Default::default() };
            for item in &items {
                wait_paused(pause, cancel);
                if cancel.load(Ordering::Relaxed) {
                    return Err("Abgebrochen".into());
                }
                p.current = item.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                report(&p);
                let res = if permanent { remove_item(item).map_err(|e| e.to_string()) } else { trash::delete(item).map_err(|e| e.to_string()) };
                res.map_err(|e| format!("{}: {e}", item.display()))?;
                p.items_done += 1;
            }
            Ok(format!("{total} Element(e) gelöscht"))
        }
    }
}

/// Gemeinsamer Ablauf für Kopieren und Verschieben.
fn transfer(items: Vec<PathBuf>, dest: PathBuf, overwrite: Overwrite, is_move: bool, cancel: &AtomicBool, pause: &AtomicBool, report: &mut dyn FnMut(&Progress)) -> Result<String, String> {
    let total: u64 = items.iter().map(|i| tally(i)).sum();
    let mut ctx = Ctx {
        cancel,
        pause,
        progress: Progress { total, items_total: items.len(), ..Default::default() },
        report,
        overwrite,
        skipped: 0,
    };
    for item in &items {
        let name = item.file_name().ok_or_else(|| format!("{}: kein Dateiname", item.display()))?;
        let target = dest.join(name);
        // Ein Ordner darf nicht in sich selbst landen.
        if item.is_dir() && inside(&dest, item) {
            return Err(format!("{} kann nicht in sich selbst kopiert werden", item.display()));
        }
        if item == &target {
            ctx.skipped += 1;
            continue;
        }
        if is_move {
            move_item(&mut ctx, item, &target).map_err(|e| format!("{}: {e}", item.display()))?;
        } else {
            copy_item(&mut ctx, item, &target).map_err(|e| format!("{}: {e}", item.display()))?;
        }
        ctx.progress.items_done += 1;
    }
    let done = items.len() - ctx.skipped.min(items.len());
    let verb = if is_move { "verschoben" } else { "kopiert" };
    Ok(if ctx.skipped > 0 { format!("{done} Element(e) {verb}, {} übersprungen", ctx.skipped) } else { format!("{done} Element(e) {verb}") })
}

/// Verschiebt ein Element: erst umbenennen (schnell), sonst kopieren und Quelle löschen.
fn move_item(ctx: &mut Ctx, src: &Path, dst: &Path) -> io::Result<()> {
    let dst_meta = dst.symlink_metadata().ok();
    if let Some(ref dm) = dst_meta {
        let sm = fs::symlink_metadata(src)?;
        if sm.is_dir() && dm.is_dir() {
            if ctx.overwrite == Overwrite::Skip {
                ctx.skipped += 1;
                return Ok(());
            }
            // Ordner rekursiv zusammenführen; Quellordner nur entfernen, wenn er danach leer ist.
            for entry in fs::read_dir(src)? {
                let entry = entry?;
                move_item(ctx, &entry.path(), &dst.join(entry.file_name()))?;
            }
            let _ = fs::remove_dir(src);
            return Ok(());
        }
        if !should_overwrite(ctx.overwrite, &sm, dm) {
            ctx.skipped += 1;
            ctx.progress.done += sm.len();
            (ctx.report)(&ctx.progress);
            return Ok(());
        }
    } else {
        match fs::rename(src, dst) {
            Ok(()) => {
                ctx.progress.done += tally(dst);
                ctx.progress.current = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                (ctx.report)(&ctx.progress);
                return Ok(());
            }
            // Anderes Dateisystem: unten kopieren und löschen.
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
            Err(e) => return Err(e),
        }
    }
    copy_item(ctx, src, dst)?;
    remove_item(src)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    /// Legt ein frisches Testverzeichnis an und liefert dessen Pfad.
    fn scratch(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("rcommander-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn quiet(_: &Progress) {}

    #[test]
    fn kopiert_ordnerbaum() {
        let base = scratch("copy");
        fs::create_dir_all(base.join("a/b")).unwrap();
        fs::write(base.join("a/b/datei.txt"), "hallo").unwrap();
        fs::create_dir(base.join("ziel")).unwrap();
        let job = Job::Copy { items: vec![base.join("a")], dest: base.join("ziel"), overwrite: Overwrite::Skip };
        let msg = run(job, &AtomicBool::new(false), &mut quiet).unwrap();
        assert!(msg.contains("kopiert"));
        assert_eq!(fs::read_to_string(base.join("ziel/a/b/datei.txt")).unwrap(), "hallo");
        assert!(base.join("a/b/datei.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn konflikt_wird_uebersprungen_oder_ueberschrieben() {
        let base = scratch("conflict");
        fs::create_dir(base.join("ziel")).unwrap();
        fs::write(base.join("x.txt"), "neu").unwrap();
        fs::write(base.join("ziel/x.txt"), "alt").unwrap();
        let skip = Job::Copy { items: vec![base.join("x.txt")], dest: base.join("ziel"), overwrite: Overwrite::Skip };
        run(skip, &AtomicBool::new(false), &mut quiet).unwrap();
        assert_eq!(fs::read_to_string(base.join("ziel/x.txt")).unwrap(), "alt");
        let over = Job::Copy { items: vec![base.join("x.txt")], dest: base.join("ziel"), overwrite: Overwrite::All };
        run(over, &AtomicBool::new(false), &mut quiet).unwrap();
        assert_eq!(fs::read_to_string(base.join("ziel/x.txt")).unwrap(), "neu");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn nur_aeltere_dateien_ueberschreiben() {
        use std::time::{Duration, SystemTime};
        let base = scratch("ifnewer");
        let src_dir = base.join("quelle");
        let dst_dir = base.join("ziel");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let alt = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let neu = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_010_000);

        let write_with_time = |p: PathBuf, content: &str, t: SystemTime| {
            let mut f = fs::File::create(&p).unwrap();
            f.write_all(content.as_bytes()).unwrap();
            f.set_modified(t).unwrap();
        };

        // 1) Quelle neuer als Ziel -> muss überschrieben werden.
        write_with_time(src_dir.join("neuer.txt"), "quelle-neu", neu);
        write_with_time(dst_dir.join("neuer.txt"), "ziel-alt", alt);
        // 2) Quelle älter als Ziel -> muss übersprungen werden.
        write_with_time(src_dir.join("aelter.txt"), "quelle-alt", alt);
        write_with_time(dst_dir.join("aelter.txt"), "ziel-neu", neu);
        // 3) Gleiches Änderungsdatum -> muss übersprungen werden.
        write_with_time(src_dir.join("gleich.txt"), "quelle-gleich", neu);
        write_with_time(dst_dir.join("gleich.txt"), "ziel-gleich", neu);
        // 4) Im Ziel noch nicht vorhanden -> muss kopiert werden.
        write_with_time(src_dir.join("frisch.txt"), "ganz-neu", alt);

        let items = vec![src_dir.join("neuer.txt"), src_dir.join("aelter.txt"), src_dir.join("gleich.txt"), src_dir.join("frisch.txt")];
        let job = Job::Copy { items: items.clone(), dest: dst_dir.clone(), overwrite: Overwrite::IfNewer };
        run(job, &AtomicBool::new(false), &mut quiet).unwrap();

        assert_eq!(fs::read_to_string(dst_dir.join("neuer.txt")).unwrap(), "quelle-neu");
        assert_eq!(fs::read_to_string(dst_dir.join("aelter.txt")).unwrap(), "ziel-neu");
        assert_eq!(fs::read_to_string(dst_dir.join("gleich.txt")).unwrap(), "ziel-gleich");
        assert_eq!(fs::read_to_string(dst_dir.join("frisch.txt")).unwrap(), "ganz-neu");
        // Änderungszeit bleibt beim Kopieren erhalten.
        assert_eq!(fs::metadata(dst_dir.join("neuer.txt")).unwrap().modified().unwrap(), neu);

        // Verschieben mit IfNewer: übersprungene ältere Quelldatei darf nicht gelöscht werden.
        write_with_time(src_dir.join("move_neu.txt"), "neu-verschieben", neu);
        write_with_time(dst_dir.join("move_neu.txt"), "alt-ziel", alt);
        let mv = Job::Move { items: vec![src_dir.join("move_neu.txt"), src_dir.join("aelter.txt")], dest: dst_dir.clone(), overwrite: Overwrite::IfNewer };
        run(mv, &AtomicBool::new(false), &mut quiet).unwrap();
        assert!(!src_dir.join("move_neu.txt").exists());
        assert_eq!(fs::read_to_string(dst_dir.join("move_neu.txt")).unwrap(), "neu-verschieben");
        assert!(src_dir.join("aelter.txt").exists(), "übersprungene Quelldatei muss erhalten bleiben");
        assert_eq!(fs::read_to_string(dst_dir.join("aelter.txt")).unwrap(), "ziel-neu");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn verschiebt_und_loescht_endgueltig() {
        let base = scratch("move");
        fs::create_dir(base.join("ziel")).unwrap();
        fs::write(base.join("m.txt"), "x").unwrap();
        let job = Job::Move { items: vec![base.join("m.txt")], dest: base.join("ziel"), overwrite: Overwrite::Skip };
        run(job, &AtomicBool::new(false), &mut quiet).unwrap();
        assert!(!base.join("m.txt").exists() && base.join("ziel/m.txt").exists());
        let del = Job::Delete { items: vec![base.join("ziel/m.txt")], permanent: true };
        run(del, &AtomicBool::new(false), &mut quiet).unwrap();
        assert!(!base.join("ziel/m.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ordner_nicht_in_sich_selbst() {
        let base = scratch("self");
        fs::create_dir_all(base.join("a/b")).unwrap();
        let job = Job::Copy { items: vec![base.join("a")], dest: base.join("a/b"), overwrite: Overwrite::Skip };
        assert!(run(job, &AtomicBool::new(false), &mut quiet).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn abbruch_stoppt() {
        let base = scratch("cancel");
        fs::create_dir(base.join("ziel")).unwrap();
        fs::write(base.join("g.bin"), vec![0u8; 3 * CHUNK]).unwrap();
        let job = Job::Copy { items: vec![base.join("g.bin")], dest: base.join("ziel"), overwrite: Overwrite::Skip };
        assert!(run(job, &AtomicBool::new(true), &mut quiet).is_err());
        assert!(!base.join("ziel/g.bin").exists());
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod pause_tests {
    use super::*;

    #[test]
    fn pause_haelt_an_und_setzt_fort() {
        let base = std::env::temp_dir().join(format!("rc-pause-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("dst")).unwrap();
        fs::write(base.join("a.bin"), vec![1u8; 3 * 1024 * 1024]).unwrap();
        let (cancel, pause) = (AtomicBool::new(false), AtomicBool::new(true));
        let job = Job::Copy { items: vec![base.join("a.bin")], dest: base.join("dst"), overwrite: Overwrite::All };
        std::thread::scope(|s| {
            let h = s.spawn(|| run_with_pause(job, &cancel, &pause, &mut |_| {}));
            std::thread::sleep(std::time::Duration::from_millis(300));
            // Pausiert: nichts darf kopiert sein.
            assert!(!base.join("dst/a.bin").exists());
            pause.store(false, Ordering::Relaxed);
            assert!(h.join().unwrap().is_ok());
        });
        assert_eq!(fs::metadata(base.join("dst/a.bin")).unwrap().len(), 3 * 1024 * 1024);
        let _ = fs::remove_dir_all(&base);
    }
}
