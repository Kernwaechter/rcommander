//! Systemvoraussetzungen: welche externen Programme RCommander für welche Funktion nutzt,
//! ob sie vorhanden sind und wie man sie je nach Distribution nachinstalliert.
//!
//! Geprüft wird nur durch Nachschauen im `PATH` bzw. im Dateisystem, es wird nichts ausgeführt.

use std::env;
use std::path::{Path, PathBuf};

/// Wie wichtig ein Programm ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Ohne das läuft die App nicht.
    Required,
    /// Nur für eine bestimmte Funktion.
    Feature,
}

/// Distributionsfamilie für die Installationshinweise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distro {
    Debian,
    Fedora,
    Arch,
    Suse,
    Unknown,
}

impl Distro {
    /// Anzeigename der Distribution.
    pub fn name(self) -> &'static str {
        match self {
            Distro::Debian => "Debian / Ubuntu / Mint",
            Distro::Fedora => "Fedora / RHEL",
            Distro::Arch => "Arch / Manjaro",
            Distro::Suse => "openSUSE",
            Distro::Unknown => "unbekannte Distribution",
        }
    }

    /// Erkennt die Familie aus dem Inhalt von `/etc/os-release` (`ID` und `ID_LIKE`).
    pub fn from_os_release(text: &str) -> Distro {
        let mut ids = Vec::new();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("ID=").or_else(|| line.strip_prefix("ID_LIKE=")) {
                ids.extend(v.trim().trim_matches('"').split_whitespace().map(str::to_ascii_lowercase));
            }
        }
        let has = |names: &[&str]| ids.iter().any(|i| names.contains(&i.as_str()));
        if has(&["debian", "ubuntu", "linuxmint", "pop", "raspbian", "devuan"]) {
            Distro::Debian
        } else if has(&["fedora", "rhel", "centos", "rocky", "almalinux"]) {
            Distro::Fedora
        } else if has(&["arch", "manjaro", "endeavouros"]) {
            Distro::Arch
        } else if has(&["suse", "opensuse", "opensuse-leap", "opensuse-tumbleweed", "sles"]) {
            Distro::Suse
        } else {
            Distro::Unknown
        }
    }

    /// Erkennt die Distribution aus `/etc/os-release`.
    pub fn detect() -> Distro {
        std::fs::read_to_string("/etc/os-release").map(|t| Distro::from_os_release(&t)).unwrap_or(Distro::Unknown)
    }
}

/// Eine Voraussetzung mit Prüfergebnis.
#[derive(Clone, Debug)]
pub struct DepResult {
    pub name: &'static str,
    /// Wofür RCommander es braucht.
    pub purpose: &'static str,
    pub need: Need,
    pub found: bool,
    /// Fundort (z. B. Pfad) oder Hinweis.
    pub detail: String,
    /// Installationsbefehl für die erkannte Distribution (leer, wenn nicht installierbar).
    pub install: String,
    /// Zusatzhinweis (z. B. Fedora: ffmpeg aus RPM Fusion).
    pub note: &'static str,
}

/// Sucht ein ausführbares Programm im `PATH`.
pub fn which(name: &str) -> Option<PathBuf> {
    which_in(name, &env::var_os("PATH").unwrap_or_default())
}

/// Sucht eine ausführbare Datei `name` in den Ordnern von `path` (wie `which`).
fn which_in(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    env::split_paths(path).map(|d| d.join(name)).find(|p| p.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false))
}

/// Terminal-Emulatoren in Reihenfolge der Vorliebe (zuerst `$TERMINAL`).
pub const TERMINALS: [&str; 10] = ["konsole", "gnome-terminal", "xfce4-terminal", "kitty", "alacritty", "foot", "wezterm", "tilix", "xterm", "x-terminal-emulator"];

/// Findet einen installierten Terminal-Emulator.
pub fn find_terminal() -> Option<PathBuf> {
    if let Some(t) = env::var_os("TERMINAL").and_then(|t| t.into_string().ok()).filter(|t| !t.is_empty()) {
        let p = Path::new(&t);
        if p.is_absolute() && p.is_file() {
            return Some(p.to_path_buf());
        }
        if let Some(found) = which(&t) {
            return Some(found);
        }
    }
    TERMINALS.iter().find_map(|t| which(t))
}

/// Pakete je Distribution; `""` = es gibt dafür kein Paket.
struct Pkgs {
    debian: &'static str,
    fedora: &'static str,
    arch: &'static str,
    suse: &'static str,
}

/// Baut den Installationsbefehl (z. B. `sudo apt install ffmpeg`) für die Distribution aus den Paketnamen.
fn install_cmd(d: Distro, p: &Pkgs) -> String {
    let (cmd, pkgs) = match d {
        Distro::Debian => ("sudo apt install", p.debian),
        Distro::Fedora => ("sudo dnf install", p.fedora),
        Distro::Arch => ("sudo pacman -S", p.arch),
        Distro::Suse => ("sudo zypper install", p.suse),
        // Ohne erkannte Distribution die Debian-Namen als Anhaltspunkt.
        Distro::Unknown => ("Paketmanager deiner Distribution:", p.debian),
    };
    if pkgs.is_empty() { String::new() } else { format!("{cmd} {pkgs}") }
}

/// Ob ein GVfs-Backend (SFTP) an einem der üblichen Orte installiert ist.
fn gvfs_backend_found() -> bool {
    ["/usr/lib/gvfs/gvfsd-sftp", "/usr/libexec/gvfsd-sftp", "/usr/lib64/gvfs/gvfsd-sftp", "/usr/libexec/gvfs/gvfsd-sftp"].iter().any(|p| Path::new(p).exists())
}

/// Prüft alle Voraussetzungen für die angegebene Distribution.
pub fn check_all(distro: Distro) -> Vec<DepResult> {
    let tool = |name: &'static str, purpose: &'static str, need: Need, bin: &str, pk: Pkgs, note: &'static str| {
        let hit = which(bin);
        DepResult {
            name,
            purpose,
            need,
            found: hit.is_some(),
            detail: hit.map(|p| p.display().to_string()).unwrap_or_else(|| "nicht gefunden".into()),
            install: install_cmd(distro, &pk),
            note,
        }
    };
    let wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let term = find_terminal();
    let gvfs_mount = crate::netmount::gvfs_dir().is_some_and(|d| d.is_dir());
    let ffmpeg_note = match distro {
        Distro::Fedora => "Fedora: „ffmpeg-free“ aus den Standardquellen kann kein MP3 und kein H.264; für alles braucht es „ffmpeg“ aus RPM Fusion (https://rpmfusion.org).",
        Distro::Suse => "openSUSE: Das volle ffmpeg kommt aus dem Packman-Repository.",
        _ => "",
    };
    let ffmpeg_pkg = Pkgs { debian: "ffmpeg", fedora: "ffmpeg-free", arch: "ffmpeg", suse: "ffmpeg" };
    vec![
        DepResult {
            name: "Wayland-Sitzung",
            purpose: "RCommander läuft nur unter Wayland (kein X11)",
            need: Need::Required,
            found: wayland,
            detail: if wayland { env::var("WAYLAND_DISPLAY").unwrap_or_default() } else { "WAYLAND_DISPLAY ist nicht gesetzt".into() },
            install: String::new(),
            note: "Nicht installierbar: Bei der Anmeldung eine Wayland-Sitzung wählen (z. B. „Plasma (Wayland)“).",
        },
        tool("ffmpeg", "Konvertieren von Audio, Bild und Video (Alt+F6)", Need::Feature, "ffmpeg", ffmpeg_pkg, ffmpeg_note),
        tool(
            "ffprobe",
            "Quellformat-Hinweis und Prozentanzeige beim Konvertieren (gehört zum ffmpeg-Paket)",
            Need::Feature,
            "ffprobe",
            Pkgs { debian: "ffmpeg", fedora: "ffmpeg-free", arch: "ffmpeg", suse: "ffmpeg" },
            "",
        ),
        tool(
            "gio",
            "Netzlaufwerke verbinden und trennen (SFTP, SMB, FTP, WebDAV)",
            Need::Feature,
            "gio",
            Pkgs { debian: "libglib2.0-bin", fedora: "glib2", arch: "glib2", suse: "glib2-tools" },
            "",
        ),
        DepResult {
            name: "GVfs-Backends",
            purpose: "Protokolle für Netzlaufwerke (SFTP, SMB, FTP, WebDAV)",
            need: Need::Feature,
            found: gvfs_backend_found(),
            detail: if gvfs_backend_found() { "gvfsd-sftp gefunden".into() } else { "nicht gefunden".into() },
            install: install_cmd(distro, &Pkgs { debian: "gvfs gvfs-backends", fedora: "gvfs gvfs-smb gvfs-nfs", arch: "gvfs gvfs-smb gvfs-nfs", suse: "gvfs gvfs-backends" }),
            note: "",
        },
        DepResult {
            name: "gvfs-fuse",
            purpose: "Netzlaufwerke als normale Ordner (unter /run/user/…/gvfs)",
            need: Need::Feature,
            found: gvfs_mount,
            detail: if gvfs_mount { "GVfs-Ordner vorhanden".into() } else { "GVfs-Ordner fehlt (gvfs-fuse nicht aktiv?)".into() },
            install: install_cmd(distro, &Pkgs { debian: "gvfs-fuse", fedora: "gvfs-fuse", arch: "gvfs", suse: "gvfs-fuse" }),
            note: "Nach der Installation einmal ab- und wieder anmelden.",
        },
        tool(
            "udisksctl",
            "USB-Sticks und Datenträger sicher auswerfen",
            Need::Feature,
            "udisksctl",
            Pkgs { debian: "udisks2", fedora: "udisks2", arch: "udisks2", suse: "udisks2" },
            "",
        ),
        tool(
            "xdg-open",
            "Dateien mit dem Standardprogramm öffnen",
            Need::Feature,
            "xdg-open",
            Pkgs { debian: "xdg-utils", fedora: "xdg-utils", arch: "xdg-utils", suse: "xdg-utils" },
            "",
        ),
        DepResult {
            name: "Terminal-Emulator",
            purpose: "„Terminal“ in der Werkzeugleiste (Alt+T) öffnet ihn im aktuellen Ordner",
            need: Need::Feature,
            found: term.is_some(),
            detail: term.map(|p| p.display().to_string()).unwrap_or_else(|| "keiner von konsole, gnome-terminal, xfce4-terminal, kitty, alacritty, foot, xterm gefunden".into()),
            install: install_cmd(distro, &Pkgs { debian: "xterm", fedora: "xterm", arch: "xterm", suse: "xterm" }),
            note: "Beliebiger Emulator genügt, z. B. auch konsole oder gnome-terminal. Mit der Umgebungsvariable TERMINAL lässt sich einer festlegen.",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribution_aus_os_release() {
        assert_eq!(Distro::from_os_release("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n"), Distro::Debian);
        assert_eq!(Distro::from_os_release("ID=fedora\n"), Distro::Fedora);
        assert_eq!(Distro::from_os_release("ID=manjaro\nID_LIKE=arch\n"), Distro::Arch);
        assert_eq!(Distro::from_os_release("ID=opensuse-tumbleweed\nID_LIKE=\"opensuse suse\"\n"), Distro::Suse);
        assert_eq!(Distro::from_os_release("ID=gentoo\n"), Distro::Unknown);
    }

    #[test]
    fn suche_im_path() {
        assert!(which("sh").is_some());
        assert!(which("gibt-es-ganz-bestimmt-nicht-xyz").is_none());
        assert!(which_in("sh", std::ffi::OsStr::new("/nonexistent")).is_none());
    }

    #[test]
    fn befehle_je_distribution() {
        let p = Pkgs { debian: "a", fedora: "b", arch: "c", suse: "d" };
        assert_eq!(install_cmd(Distro::Debian, &p), "sudo apt install a");
        assert_eq!(install_cmd(Distro::Fedora, &p), "sudo dnf install b");
        assert_eq!(install_cmd(Distro::Arch, &p), "sudo pacman -S c");
        assert_eq!(install_cmd(Distro::Suse, &p), "sudo zypper install d");
        let leer = Pkgs { debian: "", fedora: "", arch: "", suse: "" };
        assert_eq!(install_cmd(Distro::Debian, &leer), "");
    }

    #[test]
    fn alle_pruefungen_liefern_ergebnisse() {
        let r = check_all(Distro::Debian);
        assert!(r.iter().any(|d| d.name == "ffmpeg") && r.iter().any(|d| d.name == "Terminal-Emulator"));
        // Fehlendes Programm → Installationsbefehl vorhanden; vorhandenes → Fundort.
        for d in &r {
            if !d.found && d.name != "Wayland-Sitzung" {
                assert!(d.install.starts_with("sudo apt install"), "{}: {}", d.name, d.install);
            }
        }
    }
}
