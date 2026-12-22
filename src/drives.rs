//! Laufwerks-Erkennung: lokale Festplatten/Partitionen, eingehängte USB-/Wechseldatenträger
//! und verbundene Netzlaufwerke (GVfs sowie Kernel-/FUSE-Mounts).
//!
//! Reine Logik ohne Oberfläche, damit Parsen, Gruppieren und Zuordnung leicht testbar bleiben.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{fsops, netmount};

/// Kategorie eines Laufwerks für Gruppierung, Symbol und Auswerfen-Aktion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DriveKind {
    /// Lokale Festplatte / Partition.
    Local,
    /// Eingehängter USB-Stick, SD-Karte oder externe USB-Platte.
    Usb,
    /// Verbundenes Netzlaufwerk (SFTP, SMB, FTP, WebDAV, NFS, SSHFS …).
    Network,
}

impl DriveKind {
    /// Gruppenüberschrift im Laufwerks-Popup.
    pub fn heading(self) -> &'static str {
        match self {
            DriveKind::Local => "Lokale Laufwerke",
            DriveKind::Usb => "USB & Wechseldatenträger",
            DriveKind::Network => "Netzlaufwerke",
        }
    }
}

/// Ein wählbares Laufwerk in der Oberfläche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Lesbarer Anzeigename (z. B. „System“, „Home“, „USB-Backup“, „smb://nas/daten“).
    pub label: String,
    /// Einhängepunkt im Dateisystem.
    pub path: PathBuf,
    /// Art des Laufwerks.
    pub kind: DriveKind,
    /// Kurzer Dateisystem- oder Protokolltyp (z. B. `ext4`, `btrfs`, `exfat`, `smb`, `sftp`).
    pub fs_type: String,
    /// Blockgerät bei lokalen/USB-Mounts (z. B. `/dev/sdb1`), falls vorhanden.
    pub device: Option<String>,
    /// Freier und gesamter Speicherplatz in Bytes.
    pub space: Option<(u64, u64)>,
    /// Lässt sich sicher auswerfen bzw. trennen (USB oder GVfs-Netzlaufwerk).
    pub ejectable: bool,
    /// Handelt es sich um ein GVfs-Netzlaufwerk (Trennen über `gio mount -u`)?
    pub gvfs: bool,
}

/// Löst Escape-Sequenzen wie `\040` (in `/proc/mounts`) und `\x20` (in `/dev/disk/by-label`) auf.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() {
            if b[i + 1] == b'x'
                && let Some(v) = s.get(i + 2..i + 4).and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 4;
                continue;
            }
            if let Some(v) = s.get(i + 1..i + 4).and_then(|o| u8::from_str_radix(o, 8).ok()) {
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

/// Liest Volume-Labels aus `/dev/disk/by-label` als Zuordnung `kanonischer Gerätepfad -> Label`.
fn read_disk_labels() -> HashMap<PathBuf, String> {
    let mut map = HashMap::new();
    let Ok(rd) = fs::read_dir("/dev/disk/by-label") else { return map };
    for entry in rd.flatten() {
        let label = unescape(&entry.file_name().to_string_lossy());
        if let Ok(target) = fs::canonicalize(entry.path()) {
            map.insert(target, label);
        }
    }
    map
}

/// Extrahiert den Basis-Blockgerätenamen für `/sys/block/<name>` aus einem Gerätepfad:
/// `/dev/sdb1` → `sdb`, `/dev/nvme0n1p2` → `nvme0n1`, `/dev/mmcblk0p1` → `mmcblk0`.
pub fn base_block_device(dev: &str) -> Option<&str> {
    let name = dev.strip_prefix("/dev/")?;
    if name.contains('/') {
        return None;
    }
    if (name.starts_with("nvme") || name.starts_with("mmcblk") || name.starts_with("loop"))
        && let Some(idx) = name.rfind('p')
        && idx > 0
        && name[idx + 1..].chars().all(|c| c.is_ascii_digit())
    {
        return Some(&name[..idx]);
    }
    let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Prüft über `/sys/block`, ob ein Gerät wechselbar (`removable == 1`) oder über USB angebunden ist.
fn is_sysfs_removable_or_usb(dev: &str) -> bool {
    let resolved = fs::canonicalize(dev).unwrap_or_else(|_| PathBuf::from(dev));
    let Some(dev_str) = resolved.to_str() else { return false };
    let Some(base) = base_block_device(dev_str) else { return false };
    let sys_path = PathBuf::from("/sys/block").join(base);
    if fs::read_to_string(sys_path.join("removable")).map(|s| s.trim() == "1").unwrap_or(false) {
        return true;
    }
    if let Ok(link) = fs::read_link(&sys_path)
        && link.to_string_lossy().to_lowercase().contains("usb")
    {
        return true;
    }
    false
}

/// Liegt der Einhängepunkt in einem typischen Verzeichnis für Wechseldatenträger?
fn is_media_path(path: &Path) -> bool {
    path.starts_with("/run/media") || path.starts_with("/media")
}

/// Systeminterne Pfade, die in der Laufwerksauswahl nicht stören sollen.
fn is_ignored_mountpoint(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if s == "/" || s == "/home" || is_media_path(path) {
        return false;
    }
    const IGNORED_PREFIXES: [&str; 17] = [
        "/boot",
        "/efi",
        "/proc",
        "/sys",
        "/dev",
        "/run",
        "/tmp",
        "/var",
        "/usr",
        "/etc",
        "/opt",
        "/lib",
        "/sbin",
        "/bin",
        "/snap",
        "/nix",
        "/root",
    ];
    if IGNORED_PREFIXES.iter().any(|p| s == *p || s.starts_with(&format!("{p}/"))) {
        return true;
    }
    // Versteckte Mountpoints (z. B. `/.snapshots`, `/home/user/.cache`) ausblenden.
    path.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
}

/// Echte lokale Block-Dateisysteme (keine Netzwerk-, Pseudo- oder Container-FS).
fn is_local_fs(fs_type: &str) -> bool {
    matches!(
        fs_type,
        "ext4" | "ext3" | "ext2" | "btrfs" | "xfs" | "f2fs" | "zfs" | "ntfs" | "ntfs3" | "fuseblk" | "vfat" | "fat" | "exfat" | "reiserfs" | "jfs" | "udf" | "iso9660" | "hfsplus" | "apfs" | "bcachefs"
    )
}

/// Roh-Eintrag beim Parsen von `/proc/mounts` (getrennt von Dateisystem-/sysfs-Zugriffen für Tests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawLocalMount {
    pub device: String,
    pub path: PathBuf,
    pub fs_type: String,
}

/// Extrahiert relevante lokale und USB-Mounts aus `/proc/mounts`-Inhalt.
pub fn parse_local_mounts(text: &str) -> Vec<RawLocalMount> {
    let mut out = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut root_device: Option<String> = None;

    let mut entries = Vec::new();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let (Some(src), Some(target), Some(fs_type)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        if !src.starts_with("/dev/") || !is_local_fs(fs_type) {
            continue;
        }
        let path = PathBuf::from(unescape(target));
        if is_ignored_mountpoint(&path) {
            continue;
        }
        let device = unescape(src);
        if path == Path::new("/") {
            root_device = Some(device.clone());
        }
        entries.push(RawLocalMount { device, path, fs_type: fs_type.to_string() });
    }

    // Bind-Mounts desselben Geräts wie `/` unterdrücken (Ausnahme: `/home` als eigenes Subvolume
    // und explizite Medienpfade).
    let mut seen_devices: HashSet<String> = HashSet::new();
    for e in entries {
        if !seen_paths.insert(e.path.clone()) {
            continue;
        }
        let is_root = e.path == Path::new("/");
        let is_home = e.path == Path::new("/home");
        let is_media = is_media_path(&e.path);
        if !is_root && !is_home && !is_media {
            if root_device.as_deref() == Some(e.device.as_str()) {
                continue;
            }
            if !seen_devices.insert(e.device.clone()) {
                continue;
            }
        } else if is_root {
            seen_devices.insert(e.device.clone());
        }
        out.push(e);
    }
    out
}

/// Bildet einen lesbaren Kurznamen für ein lokales/USB-Laufwerk.
fn label_for_local(path: &Path, kind: DriveKind, disk_label: Option<&str>) -> String {
    if path == Path::new("/") {
        return match disk_label {
            Some(l) if !l.is_empty() => format!("System ({l})"),
            _ => "System".to_string(),
        };
    }
    if path == Path::new("/home") {
        return "Home".to_string();
    }
    if kind == DriveKind::Usb {
        if let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned())
            && !name.is_empty()
        {
            return name;
        }
    }
    if let Some(l) = disk_label
        && !l.is_empty()
    {
        return l.to_string();
    }
    path.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| path.display().to_string())
}

/// Kurzname des Netzwerk-Protokolls aus der Mount-Bezeichnung (z. B. `smb`, `sftp`, `nfs4`).
fn net_fs_badge(label: &str) -> String {
    if let Some((proto, _)) = label.split_once("://") {
        return proto.to_string();
    }
    if let Some((proto, _)) = label.split_once(':') {
        return proto.trim_start_matches("fuse.").to_string();
    }
    "netz".to_string()
}

/// Sammelt alle verfügbaren Laufwerke (lokale Platten, USB-Datenträger, verbundene Netzlaufwerke).
pub fn list() -> Vec<Drive> {
    let labels = read_disk_labels();
    let mut drives = Vec::new();
    let mut seen_paths = HashSet::new();

    if let Ok(text) = fs::read_to_string("/proc/mounts") {
        for m in parse_local_mounts(&text) {
            if !m.path.is_dir() || !seen_paths.insert(m.path.clone()) {
                continue;
            }
            let usb = is_media_path(&m.path) || is_sysfs_removable_or_usb(&m.device);
            let kind = if usb { DriveKind::Usb } else { DriveKind::Local };
            let canon = fs::canonicalize(&m.device).unwrap_or_else(|_| PathBuf::from(&m.device));
            let disk_label = labels.get(&canon).map(String::as_str);
            let label = label_for_local(&m.path, kind, disk_label);
            let space = fsops::space(&m.path);
            drives.push(Drive {
                label,
                path: m.path,
                kind,
                fs_type: m.fs_type,
                device: Some(m.device),
                space,
                ejectable: usb,
                gvfs: false,
            });
        }
    }

    // Fallback (z. B. Container/Sandbox ohne `/dev/...` auf `/`): Wurzelverzeichnis immer anbieten.
    let root = PathBuf::from("/");
    if seen_paths.insert(root.clone()) {
        drives.insert(
            0,
            Drive {
                label: "System".to_string(),
                path: root.clone(),
                kind: DriveKind::Local,
                fs_type: "root".to_string(),
                device: None,
                space: fsops::space(&root),
                ejectable: false,
                gvfs: false,
            },
        );
    }

    // Verbundene Netzlaufwerke (GVfs und Kernel-/FUSE-Mounts).
    for nm in netmount::list() {
        if !seen_paths.insert(nm.path.clone()) {
            continue;
        }
        let fs_type = net_fs_badge(&nm.label);
        let space = fsops::space(&nm.path);
        drives.push(Drive {
            label: nm.label,
            path: nm.path,
            kind: DriveKind::Network,
            fs_type,
            device: None,
            space,
            ejectable: nm.gvfs,
            gvfs: nm.gvfs,
        });
    }

    // Reihenfolge: erst nach Kategorie (Lokal -> USB -> Netz), innerhalb lokal `/` vor `/home` vor Rest.
    drives.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| {
                let rank = |p: &Path| {
                    if p == Path::new("/") {
                        0
                    } else if p == Path::new("/home") {
                        1
                    } else {
                        2
                    }
                };
                rank(&a.path).cmp(&rank(&b.path))
            })
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });

    drives
}

/// Fingerabdruck aller Einhängepunkte (Kernel-Mounts plus GVfs-Ordner). Ändert er sich, wurde etwas
/// ein- oder ausgehängt – billig genug, um ihn alle paar Sekunden zu prüfen (kein Zugriff auf die Laufwerke selbst).
pub fn signature() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fs::read_to_string("/proc/mounts").unwrap_or_default().hash(&mut h);
    if let Some(dir) = netmount::gvfs_dir()
        && let Ok(rd) = fs::read_dir(dir)
    {
        let mut names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
        names.sort();
        names.hash(&mut h);
    }
    h.finish()
}

/// Findet das zu `dir` passende aktive Laufwerk (längster übereinstimmender Pfad-Präfix).
pub fn active_for<'a>(drives: &'a [Drive], dir: &Path) -> Option<&'a Drive> {
    drives
        .iter()
        .filter(|d| dir.starts_with(&d.path))
        .max_by_key(|d| d.path.as_os_str().len())
}

/// Hängt ein USB- oder GVfs-Laufwerk sicher aus. Blockiert kurz -> im Hintergrund-Thread aufrufen.
pub fn eject(drive: &Drive) -> Result<(), String> {
    if drive.gvfs {
        return netmount::unmount(&drive.path);
    }
    if let Some(dev) = &drive.device {
        // Bevorzugt `udisksctl` (ohne Root-Rechte auf Linux-Desktops).
        if let Ok(out) = Command::new("udisksctl").args(["unmount", "-b", dev]).output() {
            if out.status.success() {
                return Ok(());
            }
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // Fallback auf `gio mount -u`, falls udisksctl nicht zuständig war.
            if let Ok(gio) = Command::new("gio").arg("mount").arg("-u").arg(&drive.path).output()
                && gio.status.success()
            {
                return Ok(());
            }
            return Err(if err.is_empty() { "Laufwerk konnte nicht ausgehängt werden.".into() } else { err });
        }
    }
    netmount::unmount(&drive.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basis_blockgeraete() {
        assert_eq!(base_block_device("/dev/sdb1"), Some("sdb"));
        assert_eq!(base_block_device("/dev/sda12"), Some("sda"));
        assert_eq!(base_block_device("/dev/nvme0n1p2"), Some("nvme0n1"));
        assert_eq!(base_block_device("/dev/mmcblk0p1"), Some("mmcblk0"));
        assert_eq!(base_block_device("/dev/mapper/root"), None);
    }

    #[test]
    fn parst_lokale_und_usb_mounts_und_filtert_system() {
        let sample = "\
/dev/nvme0n1p2 / btrfs rw,subvol=/@ 0 0
/dev/nvme0n1p2 /home btrfs rw,subvol=/@home 0 0
/dev/nvme0n1p2 /var/log btrfs rw,subvol=/@log 0 0
/dev/nvme0n1p2 /.snapshots btrfs rw,subvol=/@snapshots 0 0
/dev/nvme0n1p1 /boot/efi vfat rw 0 0
/dev/sda1 /mnt/daten ext4 rw 0 0
/dev/sdb1 /run/media/volker/Mein\\040USB exfat rw 0 0
/dev/loop0 /snap/core/1 squashfs ro 0 0
//nas/musik /mnt/musik cifs rw 0 0
tmpfs /tmp tmpfs rw 0 0
";
        let mounts = parse_local_mounts(sample);
        let paths: Vec<PathBuf> = mounts.iter().map(|m| m.path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/"),
                PathBuf::from("/home"),
                PathBuf::from("/mnt/daten"),
                PathBuf::from("/run/media/volker/Mein USB"),
            ]
        );
    }

    #[test]
    fn aktives_laufwerk_waehlt_laengsten_praefix() {
        let mk = |label: &str, path: &str, kind: DriveKind| Drive {
            label: label.into(),
            path: PathBuf::from(path),
            kind,
            fs_type: "ext4".into(),
            device: None,
            space: None,
            ejectable: false,
            gvfs: false,
        };
        let list = vec![
            mk("System", "/", DriveKind::Local),
            mk("Home", "/home", DriveKind::Local),
            mk("USB", "/run/media/volker/USB", DriveKind::Usb),
        ];
        assert_eq!(active_for(&list, Path::new("/etc")).map(|d| d.label.as_str()), Some("System"));
        assert_eq!(active_for(&list, Path::new("/home/volker/Musik")).map(|d| d.label.as_str()), Some("Home"));
        assert_eq!(active_for(&list, Path::new("/run/media/volker/USB/Fotos")).map(|d| d.label.as_str()), Some("USB"));
    }

    #[test]
    fn unescape_oktal_und_hex() {
        assert_eq!(unescape("Mein\\040USB"), "Mein USB");
        assert_eq!(unescape("Backup\\x20Platte"), "Backup Platte");
    }
}
