//! Netzlaufwerke: SFTP, FTP, SMB (Windows-Freigaben), WebDAV und bereits eingehängte NFS/SSHFS-Laufwerke.
//!
//! **Warum GIO/GVfs und kein eigener Client?** Die Desktop-Umgebung bringt für all diese
//! Protokolle fertige, gepflegte Treiber mit (`gio mount …`). Die eingehängten Freigaben tauchen
//! als ganz normale Ordner unter `/run/user/<uid>/gvfs/…` auf – damit funktionieren Kopieren,
//! Verschieben, Suchen, Betrachten und alles andere im Commander ohne eine Zeile Sonderlogik.
//! Das spart einen eigenen SSH-/SMB-Stack (und dessen Sicherheitslücken).
//!
//! Dieses Modul enthält nur die Logik ohne Oberfläche, damit sie testbar bleibt:
//! URL bauen, vorhandene Einhängepunkte finden, verbinden und trennen.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Wie lange ein Verbindungsversuch höchstens dauern darf, bevor wir abbrechen.
const TIMEOUT: Duration = Duration::from_secs(40);

/// Unterstützte Protokolle im Verbindungsdialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proto {
    /// SSH-Dateiübertragung (Port 22).
    Sftp,
    /// Klassisches FTP.
    Ftp,
    /// Windows-/Samba-Freigaben.
    Smb,
    /// WebDAV über HTTPS (Nextcloud, ownCloud …).
    Dav,
}

impl Proto {
    /// Alle Protokolle in der Reihenfolge der Auswahl im Dialog.
    pub const ALLE: [Proto; 4] = [Proto::Sftp, Proto::Ftp, Proto::Smb, Proto::Dav];

    /// Anzeigename im Dialog.
    pub fn name(self) -> &'static str {
        match self {
            Proto::Sftp => "SFTP",
            Proto::Ftp => "FTP",
            Proto::Smb => "SMB",
            Proto::Dav => "WebDAV",
        }
    }

    /// Stabiler Schlüssel für die Speicherdatei.
    pub fn key(self) -> &'static str {
        self.schema()
    }

    /// URL-Schema, wie GIO es erwartet.
    fn schema(self) -> &'static str {
        match self {
            Proto::Sftp => "sftp",
            Proto::Ftp => "ftp",
            Proto::Smb => "smb",
            Proto::Dav => "davs",
        }
    }
}

/// Ein eingehängtes Netzlaufwerk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// Lesbare Bezeichnung, z. B. `sftp://volker@server`.
    pub label: String,
    /// Ordner im Dateisystem, in den das Panel wechseln kann.
    pub path: PathBuf,
    /// `true`, wenn wir es selbst über GIO wieder trennen können (GVfs-Mounts).
    pub gvfs: bool,
}

/// Prozentkodierung für URL-Bestandteile; `keep` sind zusätzlich erlaubte Zeichen.
fn encode(s: &str, keep: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "-._~".contains(c) || keep.contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Baut die URL für `gio mount`. Benutzer und Pfad werden kodiert (ein `@` im Benutzernamen,
/// etwa bei E-Mail-Logins, würde sonst die URL zerreißen).
pub fn build_url(proto: Proto, host: &str, user: &str, path: &str) -> String {
    let host = host.trim();
    let user = user.trim();
    let mut url = format!("{}://", proto.schema());
    if !user.is_empty() {
        url.push_str(&encode(user, ""));
        url.push('@');
    }
    url.push_str(host);
    let path = path.trim();
    if !path.is_empty() {
        if !path.starts_with('/') {
            url.push('/');
        }
        url.push_str(&encode(path, "/"));
    }
    url
}

/// Ist `gio` installiert? Ohne gibt es keine Netzlaufwerke über diesen Weg.
pub fn have_gio() -> bool {
    Command::new("gio").arg("version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Ordner, in dem GVfs seine Einhängepunkte als Verzeichnisse anlegt.
pub fn gvfs_dir() -> Option<PathBuf> {
    // Bevorzugt die offizielle Variable, sonst die UID des eigenen Prozesses.
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).or_else(|| {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata("/proc/self").ok()?.uid();
        Some(PathBuf::from(format!("/run/user/{uid}")))
    })?;
    Some(base.join("gvfs"))
}

/// Verwandelt den GVfs-Ordnernamen (`sftp:host=h,user=u`) in eine lesbare URL.
pub fn gvfs_label(name: &str) -> String {
    let Some((kind, rest)) = name.split_once(':') else { return name.to_string() };
    let param = |key: &str| -> Option<String> {
        rest.split(',').find_map(|kv| kv.strip_prefix(key).and_then(|v| v.strip_prefix('=')).map(decode))
    };
    let user = param("user").map(|u| format!("{u}@")).unwrap_or_default();
    match kind {
        "sftp" | "ftp" => format!("{kind}://{user}{}", param("host").unwrap_or_default()),
        "smb-share" => format!("smb://{user}{}/{}", param("server").unwrap_or_default(), param("share").unwrap_or_default()),
        "dav" | "davs" => {
            let schema = if param("ssl").as_deref() == Some("true") { "davs" } else { "dav" };
            format!("{schema}://{user}{}", param("host").unwrap_or_default())
        }
        _ => format!("{kind}://{}", param("host").unwrap_or_else(|| rest.to_string())),
    }
}

/// Löst `%XX`-Folgen auf (nur das, was in GVfs-Namen vorkommt).
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Liest `/proc/mounts`-Text und liefert alle Netzwerk-Dateisysteme. In dieser Datei stehen
/// Leerzeichen als `\040`, das lösen wir auf.
pub fn parse_proc_mounts(text: &str) -> Vec<Mount> {
    const NETZ: [&str; 9] = ["cifs", "smb3", "nfs", "nfs4", "fuse.sshfs", "fuse.rclone", "davfs", "9p", "ceph"];
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (quelle, ziel, typ) = (f.next()?, f.next()?, f.next()?);
            NETZ.contains(&typ).then(|| Mount { label: format!("{typ}: {}", quelle.replace("\\040", " ")), path: PathBuf::from(ziel.replace("\\040", " ")), gvfs: false })
        })
        .collect()
}

/// Alle derzeit verbundenen Netzlaufwerke: GVfs-Mounts und klassische Kernel-/FUSE-Mounts.
pub fn list() -> Vec<Mount> {
    let mut out = Vec::new();
    if let Some(dir) = gvfs_dir()
        && let Ok(rd) = std::fs::read_dir(&dir)
    {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            out.push(Mount { label: gvfs_label(&name), path: e.path(), gvfs: true });
        }
    }
    if let Ok(text) = std::fs::read_to_string("/proc/mounts") {
        out.extend(parse_proc_mounts(&text));
    }
    out.sort_by(|a, b| a.label.cmp(&b.label));
    out
}

/// Reaktion auf eine Rückfrage von `gio mount`, abhängig vom Text, den es ausgibt.
/// `None` heißt: keine bekannte Frage, nichts senden.
fn answer(prompt: &str, user: &str, password: &str) -> Option<String> {
    let p = prompt.to_lowercase();
    // Reihenfolge ist wichtig: „Password“ zuletzt prüfen, weil Hinweistexte es oft mit enthalten.
    if p.contains("(yes/no") || p.contains("yes/no)") {
        Some("yes\n".into()) // SSH-Host-Key beim ersten Kontakt akzeptieren
    } else if p.contains("anonymous") {
        Some("n\n".into())
    } else if p.contains("domain") {
        Some("\n".into()) // Standard-Domäne übernehmen
    } else if p.contains("user") {
        Some(format!("{user}\n"))
    } else if p.contains("password") || p.contains("passphrase") {
        Some(format!("{password}\n"))
    } else {
        None
    }
}

/// Verbindet per `gio mount` und beantwortet dabei dessen Rückfragen. **Blockiert** bis zum
/// Ergebnis (maximal [`TIMEOUT`]) – deshalb im Hintergrund-Thread aufrufen.
///
/// Rückgabe: der Ordner des neuen Laufwerks oder eine verständliche Fehlermeldung.
pub fn mount(url: &str, user: &str, password: &str) -> Result<PathBuf, String> {
    if !have_gio() {
        return Err("`gio` wurde nicht gefunden. Installiere gvfs (unter Fedora: `sudo dnf install gvfs gvfs-smb gvfs-fuse`).".into());
    }
    let before: Vec<PathBuf> = list().into_iter().map(|m| m.path).collect();
    let mut child = Command::new("gio")
        .arg("mount")
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("`gio` ließ sich nicht starten: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("keine Eingabe zu gio")?;
    let mut stdout = child.stdout.take().ok_or("keine Ausgabe von gio")?;
    let mut stderr = child.stderr.take().ok_or("keine Fehlerausgabe von gio")?;

    // Stdout-Leser: Fragen erkennen und beantworten. Ein Kanal reicht den Text weiter.
    let (tx, rx) = mpsc::channel::<String>();
    let (u, pw) = (user.to_string(), password.to_string());
    std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 {
                break;
            }
            let chunk = String::from_utf8_lossy(&buf[..n]).into_owned();
            if let Some(a) = answer(&chunk, &u, &pw) {
                let _ = stdin.write_all(a.as_bytes());
                let _ = stdin.flush();
            }
            let _ = tx.send(chunk);
        }
    });
    let (etx, erx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        let _ = etx.send(s);
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Zeitüberschreitung: der Server hat nicht geantwortet (oder wartet auf eine Eingabe, die wir nicht kennen).".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("Warten auf gio fehlgeschlagen: {e}")),
        }
    };
    let out: String = rx.try_iter().collect();
    let err = erx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    if !status.success() {
        let msg = err.trim();
        let msg = if msg.is_empty() { out.trim() } else { msg };
        if msg.contains("implement mount") || msg.contains("Operation not supported") {
            // Typisch, wenn das GVfs-Backend für das Protokoll fehlt.
            return Err(format!("{msg}\nTipp: Es fehlt vermutlich das gvfs-Paket für dieses Protokoll (Fedora: `sudo dnf install gvfs gvfs-smb gvfs-fuse`)."));
        }
        return Err(if msg.is_empty() { "Verbindung fehlgeschlagen.".into() } else { msg.to_string() });
    }
    // Neu aufgetauchten Ordner suchen; sonst den passend benannten.
    let now = list();
    let wanted = url.split("://").next().unwrap_or("");
    now.iter()
        .find(|m| !before.contains(&m.path))
        .or_else(|| now.iter().find(|m| m.label.starts_with(wanted)))
        .map(|m| m.path.clone())
        .ok_or_else(|| "Verbunden, aber der Einhängeordner wurde nicht gefunden (läuft gvfs-fuse?).".into())
}

/// Trennt ein GVfs-Laufwerk wieder. Blockiert kurz; Fehlertext kommt von `gio`.
pub fn unmount(path: &Path) -> Result<(), String> {
    let out = Command::new("gio").arg("mount").arg("-u").arg(path).output().map_err(|e| format!("`gio` ließ sich nicht starten: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(build_url(Proto::Sftp, "server.lan", "volker", "/home/volker"), "sftp://volker@server.lan/home/volker");
        assert_eq!(build_url(Proto::Smb, "nas", "", "freigabe"), "smb://nas/freigabe");
        // @ im Benutzernamen und Leerzeichen im Pfad werden kodiert.
        assert_eq!(build_url(Proto::Dav, "cloud.example.de", "a@b.de", "/remote.php/dav/Meine Dateien"), "davs://a%40b.de@cloud.example.de/remote.php/dav/Meine%20Dateien");
        assert_eq!(build_url(Proto::Ftp, " ftp.example.de ", "", ""), "ftp://ftp.example.de");
    }

    #[test]
    fn gvfs_namen() {
        assert_eq!(gvfs_label("sftp:host=server,user=volker"), "sftp://volker@server");
        assert_eq!(gvfs_label("smb-share:server=nas,share=musik"), "smb://nas/musik");
        assert_eq!(gvfs_label("dav:host=cloud.de,ssl=true,user=a%40b.de"), "davs://a@b.de@cloud.de");
        assert_eq!(gvfs_label("ftp:host=h"), "ftp://h");
    }

    #[test]
    fn proc_mounts() {
        let t = "/dev/sda1 / ext4 rw 0 0\n//nas/Meine\\040Musik /mnt/musik cifs rw 0 0\nserver:/export /mnt/nfs nfs4 rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n";
        let m = parse_proc_mounts(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].label, "cifs: //nas/Meine Musik");
        assert_eq!(m[1].path, PathBuf::from("/mnt/nfs"));
    }

    #[test]
    fn rueckfragen() {
        assert_eq!(answer("Password: ", "u", "geheim").as_deref(), Some("geheim\n"));
        assert_eq!(answer("Domain [WORKGROUP]: ", "u", "x").as_deref(), Some("\n"));
        assert_eq!(answer("Are you sure (yes/no)? ", "u", "x").as_deref(), Some("yes\n"));
        assert_eq!(answer("irgendwas", "u", "x"), None);
    }

    /// Braucht gio + Netz; deshalb nur von Hand: `cargo test -- --ignored`.
    /// Prüft, dass ein nicht erreichbarer Server eine Fehlermeldung statt eines Hängers liefert.
    #[test]
    #[ignore]
    fn unerreichbarer_server() {
        let r = mount("sftp://127.0.0.1:1/", "", "");
        assert!(r.is_err(), "{r:?}");
        eprintln!("Fehlertext: {r:?}");
    }
}
