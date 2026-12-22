//! Archive packen und entpacken: ZIP, TAR.GZ und (nur entpacken) TAR.
//!
//! Alles läuft über reine Rust-Bibliotheken (`zip`, `tar`, `flate2`) – kein `unzip`/`tar` im
//! PATH nötig und keine Shell, in die Dateinamen hineinrutschen könnten.
//!
//! Sicherheit beim Entpacken: Einträge mit `..` oder absoluten Pfaden („Zip-Slip“) werden nie
//! außerhalb des Zielordners angelegt. Bei ZIP sorgt `enclosed_name` dafür, bei TAR `unpack_in`.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};

/// Archivformat beim Packen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// ZIP – läuft überall (Windows, macOS, Linux).
    Zip,
    /// TAR + gzip – erhält Unix-Rechte und Symlinks genauer.
    TarGz,
}

impl Format {
    /// Dateiendung samt Punkt.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Zip => ".zip",
            Format::TarGz => ".tar.gz",
        }
    }
    /// Anzeigename im Dialog.
    pub fn name(self) -> &'static str {
        match self {
            Format::Zip => "ZIP",
            Format::TarGz => "TAR.GZ",
        }
    }
}

/// Art eines vorhandenen Archivs, erkannt an der Endung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Zip,
    TarGz,
    Tar,
}

/// Erkennt das Archivformat am Dateinamen (Groß-/Kleinschreibung egal).
fn kind_of(path: &Path) -> Option<Kind> {
    let n = path.file_name()?.to_string_lossy().to_lowercase();
    if n.ends_with(".zip") {
        Some(Kind::Zip)
    } else if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
        Some(Kind::TarGz)
    } else if n.ends_with(".tar") {
        Some(Kind::Tar)
    } else {
        None
    }
}

/// Ist die Datei ein Archiv, das wir entpacken können?
pub fn is_archive(path: &Path) -> bool {
    kind_of(path).is_some()
}

/// Dateiname ohne Archivendung: `urlaub.tar.gz` → `urlaub`.
pub fn stem(path: &Path) -> String {
    let n = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let low = n.to_lowercase();
    for ext in [".tar.gz", ".tgz", ".tar", ".zip"] {
        if low.ends_with(ext) {
            return n[..n.len() - ext.len()].to_string();
        }
    }
    n
}

/// Vorschlag für den Archivnamen: bei einer Datei deren Name, sonst der Ordnername.
pub fn default_name(items: &[PathBuf]) -> String {
    match items {
        [one] => one.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "archiv".into()),
        _ => items.first().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "archiv".into()),
    }
}

/// Freien Namen finden: `x`, sonst `x (2)`, `x (3)` …
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|i| dir.join(format!("{name} ({i})")))
        .find(|p| !p.exists())
        .expect("irgendwann ist ein Name frei")
}

/// Alle Dateien und Ordner unterhalb von `root` (ohne `root` selbst), Ordner vor ihrem Inhalt.
fn walk(root: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(root)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        out.push(p.clone());
        // Symlinks nicht verfolgen, sonst droht eine Endlosschleife bei Zyklen.
        if e.file_type()?.is_dir() {
            walk(&p, out)?;
        }
    }
    Ok(())
}

/// Packt `items` in die Datei `dest`. Eine vorhandene Datei wird **nie** überschrieben.
/// Im Archiv steht jedes Element unter seinem Dateinamen (ohne den Pfad davor).
/// Rückgabe: Anzahl der gepackten Dateien und Ordner.
pub fn pack(items: &[PathBuf], dest: &Path, format: Format) -> Result<usize, String> {
    if dest.exists() {
        return Err(format!("„{}“ gibt es schon – bitte anderen Namen wählen.", dest.display()));
    }
    // Das Archiv darf sich nicht selbst enthalten (z. B. beim Packen des Zielordners).
    if items.iter().any(|i| dest.starts_with(i)) {
        return Err("Das Archiv würde in einem der zu packenden Ordner landen. Wähle einen anderen Zielordner.".into());
    }
    let res = match format {
        Format::Zip => pack_zip(items, dest),
        Format::TarGz => pack_tar(items, dest),
    };
    if res.is_err() {
        let _ = fs::remove_file(dest); // keine halbfertige Datei hinterlassen
    }
    res.map_err(|e| e.to_string())
}

/// Hilfsfunktion: Name eines Elements im Archiv.
fn base_name(p: &Path) -> io::Result<String> {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| io::Error::other(format!("kein Dateiname: {}", p.display())))
}

/// Packt `items` (Dateien und Ordner, rekursiv) als ZIP nach `dest`; liefert die Anzahl der Einträge.
fn pack_zip(items: &[PathBuf], dest: &Path) -> io::Result<usize> {
    use zip::write::SimpleFileOptions;
    let mut zw = zip::ZipWriter::new(BufWriter::new(File::create(dest)?));
    let mut count = 0;
    for item in items {
        // Liste aus (Pfad auf Platte, Pfad im Archiv).
        let top = base_name(item)?;
        let mut all = vec![item.clone()];
        if item.is_dir() && !item.is_symlink() {
            walk(item, &mut all)?;
        }
        for p in all {
            let rel = p.strip_prefix(item).unwrap_or(&p);
            let name = if rel.as_os_str().is_empty() { top.clone() } else { format!("{top}/{}", rel.to_string_lossy()) };
            let meta = fs::symlink_metadata(&p)?;
            if meta.file_type().is_symlink() {
                continue; // ZIP kennt Symlinks nur umständlich; wir lassen sie weg
            }
            use std::os::unix::fs::PermissionsExt;
            let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(meta.permissions().mode() & 0o7777);
            if meta.is_dir() {
                zw.add_directory(format!("{name}/"), opts).map_err(io::Error::other)?;
            } else {
                zw.start_file(name, opts).map_err(io::Error::other)?;
                io::copy(&mut BufReader::new(File::open(&p)?), &mut zw)?;
            }
            count += 1;
        }
    }
    zw.finish().map_err(io::Error::other)?;
    Ok(count)
}

/// Packt `items` rekursiv als `.tar.gz` nach `dest`; Symlinks bleiben Symlinks. Liefert die Anzahl der Einträge.
fn pack_tar(items: &[PathBuf], dest: &Path) -> io::Result<usize> {
    let gz = flate2::write::GzEncoder::new(BufWriter::new(File::create(dest)?), flate2::Compression::default());
    let mut tb = tar::Builder::new(gz);
    tb.follow_symlinks(false); // Symlinks bleiben Symlinks
    let mut count = 0;
    for item in items {
        let top = base_name(item)?;
        let mut all = vec![item.clone()];
        if item.is_dir() && !item.is_symlink() {
            walk(item, &mut all)?;
        }
        for p in all {
            let rel = p.strip_prefix(item).unwrap_or(&p);
            let name = if rel.as_os_str().is_empty() { PathBuf::from(&top) } else { Path::new(&top).join(rel) };
            tb.append_path_with_name(&p, name)?;
            count += 1;
        }
    }
    tb.into_inner()?.finish()?;
    Ok(count)
}

/// Entpackt `archive` in einen **neuen** Unterordner von `dest_dir` (Name = Archivname ohne
/// Endung, bei Kollision mit Nummer). So landet nie ein Archiv-Inhalt lose zwischen vorhandenen
/// Dateien. Rückgabe: der Zielordner und die Zahl der Einträge.
pub fn unpack(archive: &Path, dest_dir: &Path) -> Result<(PathBuf, usize), String> {
    let kind = kind_of(archive).ok_or("Unbekanntes Archivformat (unterstützt: .zip, .tar.gz, .tgz, .tar).")?;
    let target = free_name(dest_dir, &stem(archive));
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let res = match kind {
        Kind::Zip => unpack_zip(archive, &target),
        Kind::TarGz => unpack_tar(flate2::read::GzDecoder::new(BufReader::new(File::open(archive).map_err(|e| e.to_string())?)), &target),
        Kind::Tar => unpack_tar(BufReader::new(File::open(archive).map_err(|e| e.to_string())?), &target),
    };
    match res {
        Ok(n) => Ok((target, n)),
        Err(e) => Err(e.to_string()),
    }
}

/// Entpackt ein ZIP nach `target`. Einträge mit `..` oder absoluten Pfaden werden übersprungen (Schutz vor Zip-Slip).
fn unpack_zip(archive: &Path, target: &Path) -> io::Result<usize> {
    let mut za = zip::ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(io::Error::other)?;
    let mut count = 0;
    for i in 0..za.len() {
        let mut f = za.by_index(i).map_err(io::Error::other)?;
        // enclosed_name liefert None bei `..` oder absoluten Pfaden → solche Einträge überspringen.
        let Some(rel) = f.enclosed_name() else { continue };
        let out = target.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&out)?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent)?;
            }
            io::copy(&mut f, &mut File::create(&out)?)?;
            if let Some(mode) = f.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o7777))?;
            }
        }
        count += 1;
    }
    Ok(count)
}

/// Entpackt ein (bereits entkomprimiertes) TAR nach `target`; Pfade, die aus dem Zielordner ausbrechen würden, werden verweigert.
fn unpack_tar<R: io::Read>(reader: R, target: &Path) -> io::Result<usize> {
    let mut ar = tar::Archive::new(reader);
    let mut count = 0;
    for entry in ar.entries()? {
        let mut entry = entry?;
        // unpack_in verweigert Pfade, die aus dem Zielordner ausbrechen würden.
        entry.unpack_in(target)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frischer Testordner unter dem Temp-Verzeichnis.
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rcommander-arch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Beispielbaum: ordner/{a.txt, unter/b.txt}
    fn beispiel(base: &Path) -> PathBuf {
        let o = base.join("ordner");
        fs::create_dir_all(o.join("unter")).unwrap();
        fs::write(o.join("a.txt"), "Hallo").unwrap();
        fs::write(o.join("unter/b.txt"), "Welt").unwrap();
        o
    }

    fn runde(format: Format, ext: &str) {
        let base = tmp(ext.trim_start_matches('.'));
        let o = beispiel(&base);
        let arch = base.join(format!("test{ext}"));
        let n = pack(&[o], &arch, format).unwrap();
        assert_eq!(n, 4); // ordner, a.txt, unter, b.txt
        let out = base.join("aus");
        fs::create_dir(&out).unwrap();
        let (ziel, _) = unpack(&arch, &out).unwrap();
        assert_eq!(ziel, out.join("test"));
        assert_eq!(fs::read_to_string(ziel.join("ordner/a.txt")).unwrap(), "Hallo");
        assert_eq!(fs::read_to_string(ziel.join("ordner/unter/b.txt")).unwrap(), "Welt");
        // Zweites Entpacken landet in „test (2)“, nichts wird überschrieben.
        let (ziel2, _) = unpack(&arch, &out).unwrap();
        assert_eq!(ziel2, out.join("test (2)"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn zip_rundreise() {
        runde(Format::Zip, ".zip");
    }

    #[test]
    fn targz_rundreise() {
        runde(Format::TarGz, ".tar.gz");
    }

    #[test]
    fn nie_ueberschreiben_und_nicht_selbst_enthalten() {
        let base = tmp("schutz");
        let o = beispiel(&base);
        let arch = base.join("x.zip");
        fs::write(&arch, "alt").unwrap();
        assert!(pack(std::slice::from_ref(&o), &arch, Format::Zip).is_err());
        assert_eq!(fs::read_to_string(&arch).unwrap(), "alt");
        // Ziel innerhalb des zu packenden Ordners
        assert!(pack(std::slice::from_ref(&o), &o.join("neu.zip"), Format::Zip).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn namen() {
        assert_eq!(stem(Path::new("/a/Urlaub.TAR.GZ")), "Urlaub");
        assert_eq!(stem(Path::new("b.tgz")), "b");
        assert!(is_archive(Path::new("x.zip")) && !is_archive(Path::new("x.txt")));
        assert_eq!(default_name(&[PathBuf::from("/h/Bilder")]), "Bilder");
        assert_eq!(default_name(&[PathBuf::from("/h/Bilder/a.png"), PathBuf::from("/h/Bilder/b.png")]), "Bilder");
    }

    #[test]
    fn zip_slip_wird_ignoriert() {
        // ZIP mit bösem Eintrag „../boese.txt“ von Hand bauen.
        let base = tmp("slip");
        let arch = base.join("slip.zip");
        {
            let mut zw = zip::ZipWriter::new(File::create(&arch).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            zw.start_file("../boese.txt", o).unwrap();
            io::Write::write_all(&mut zw, b"x").unwrap();
            zw.start_file("gut.txt", o).unwrap();
            io::Write::write_all(&mut zw, b"y").unwrap();
            zw.finish().unwrap();
        }
        let out = base.join("aus");
        fs::create_dir(&out).unwrap();
        let (ziel, n) = unpack(&arch, &out).unwrap();
        assert_eq!(n, 1);
        assert!(ziel.join("gut.txt").exists());
        assert!(!out.join("boese.txt").exists() && !base.join("boese.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
