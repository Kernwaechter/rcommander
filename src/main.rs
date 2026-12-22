//! RCommander – moderner Zwei-Panel-Dateimanager mit iced (nur Wayland).
//!
//! Aufbau im Stil des SpeedCommander: Menüleiste, Werkzeugleiste, je Panel eine
//! Ortsleiste, Tabs, Adresszeile, dichte Dateiliste (Name, Erw., Größe, Datum, Attr)
//! und Statuszeile; unten Kommandozeile, Funktionstastenleiste und Statusleiste.
//!
//! Stand: Design und Navigation. Die F-Tasten-Funktionen folgen Stück für Stück.

mod about;
mod archive;
mod compare;
mod deps;
mod i18n;
mod i18n_en;
mod convert;
mod diff;
mod drives;
mod fav;
mod fsops;
mod icons;
mod look;
mod multirename;
mod ops;
mod netfav;
mod netmount;
mod perms;
mod search;
mod sync;
mod syncprofile;
mod theme;
mod viewer;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::futures::SinkExt;
use iced::widget::{
    Column, Space, button, center, column, container, mouse_area, opaque, progress_bar, responsive, row, scrollable, stack,
    text_input, tooltip,
};
use iced::{Background, Border, Color, Element, Font, Length, Subscription, Task, Theme, font};

use fsops::{Entry, SortCol};
use icons::{Icon, icon};
use iced_stilwahl::{Design, FlaecheArt, Helligkeit, KnopfArt, TextArt};
use look::{AKZENTE, Dichte, Einstellungen, Look, Modus};
use theme::{Palette, alpha};

/// Grundschrift der Anwendung (vom Design bestimmt), damit auch fette Texte dieselbe Familie haben.
static BASIS_SCHRIFT: std::sync::OnceLock<Font> = std::sync::OnceLock::new();

/// Programmeinstieg: Fenster und Anwendung konfigurieren.
#[cfg(feature = "screenshots")]
/// Nummer des aktuellen Bildschirmfoto-Schritts (nur Feature `screenshots`).
static SHOT_STEP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Ticks seit dem Vorbereiten des aktuellen Bildschirmfoto-Schritts (nur Feature `screenshots`).
#[cfg(feature = "screenshots")]
static SHOT_TICKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Einstiegspunkt: `--version`, Systemschrift bestimmen, dann das iced-Fenster mit der Wayland-App-ID `de.jurzel.rcommander` starten.
fn main() -> iced::Result {
    if std::env::args().nth(1).is_some_and(|a| a == "--version" || a == "-V") {
        println!("RCommander {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // Systemschrift des Desktops (Breeze: Noto Sans usw.) einmal beim Start bestimmen.
    let schrift = Design::automatisch().schrift();
    let _ = BASIS_SCHRIFT.set(schrift);
    iced::application(App::new, App::update, App::view)
        .title("RCommander")
        .default_font(schrift)
        .subscription(App::subscription)
        .theme(App::theme)
        .antialiasing(true)
        .window(iced::window::Settings {
            size: iced::Size::new(1360.0, 820.0),
            min_size: Some(iced::Size::new(900.0, 560.0)),
            platform_specific: iced::window::settings::PlatformSpecific {
                // Wayland-App-ID: damit Plasma Symbol und Fenstergruppe zuordnen kann.
                application_id: "de.jurzel.rcommander".to_string(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

/// Welches der beiden Panels gemeint ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl Side {
    /// Das jeweils andere Panel.
    fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

/// Gespeicherter Zustand eines Tabs (der aktive Tab lebt direkt im `Panel`).
#[derive(Clone)]
struct TabSave {
    /// Ordner des Tabs.
    dir: PathBuf,
    /// Cursorposition.
    cursor: usize,
    /// Sortierspalte.
    sort: SortCol,
    /// Aufsteigend sortieren?
    ascending: bool,
}

/// Welches Feld des Mehrfach-Umbenennens gemeint ist.
#[derive(Clone, Copy, Debug)]
enum MultiField {
    Mask,
    Find,
    Replace,
    Start,
    Digits,
}

/// Phase der Dateisuche.
enum SearchState {
    /// Formular wird ausgefüllt.
    Form,
    /// Suche läuft; das Flag bricht sie ab.
    Running(Arc<AtomicBool>),
    /// Fertig: Treffer und ob bei der Obergrenze abgebrochen wurde.
    Done { hits: Vec<search::Hit>, truncated: bool },
}

/// Kategorie-Filter im Synchronisationsdialog (FreeFileSync-Stil).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyncFilterKind {
    OnlyLeft,
    LeftNewer,
    RightNewer,
    OnlyRight,
    Conflicts,
    Equal,
}

/// Phase der Verzeichnis-Synchronisation.
enum SyncPhase {
    /// Vergleicht beide Ordnerbäume im Hintergrund; optional eine Statusmeldung (z. B. nach Sync).
    Scanning { cancel: Arc<AtomicBool>, status: Option<(bool, String)>, snap: sync::ScanSnapshot },
    /// Vorschau steht bereit; einzelne Einträge lassen sich per Klick umstellen.
    Ready { entries: Vec<sync::Entry>, status: Option<(bool, String)> },
    /// Synchronisation läuft im Hintergrund mit Fortschritt und Abbruch-Flag.
    Running { progress: sync::Progress, cancel: Arc<AtomicBool> },
}

/// So viele Zeilen zeigt der Betrachter auf einmal (ein riesiges Text-Widget würde die Oberfläche einfrieren).
const VIEW_LINES: usize = 31;

/// Ab so vielen geplanten Änderungen verlangt der Sync-Dialog eine Bestätigung (Löschungen immer).
const SYNC_CONFIRM_LIMIT: usize = 500;

/// Darstellung im Betrachter bei Markdown-Dateien.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    /// Der Text, wie er in der Datei steht (bei bekannten Sprachen farbig).
    Source,
    /// Gesetzte Darstellung mit Überschriften, Listen, Code-Blöcken usw.
    Rendered,
}

/// Titel der Menüleiste.
const MENU_NAMES: [&str; 8] = ["Datei", "Bearbeiten", "Markieren", "Befehle", "Ansicht", "Favoriten", "Einstellungen", "Hilfe"];

/// Zustand eines Dateipanels.
struct Panel {
    /// Alle Tabs des Panels; der Eintrag des aktiven Tabs ist veraltet und wird beim Wechseln aktualisiert.
    tabs: Vec<TabSave>,
    /// Index des aktiven Tabs.
    tab: usize,
    /// Besuchte Ordner (älteste zuerst) für Zurück/Vor.
    hist: Vec<PathBuf>,
    /// Position in `hist`.
    hist_pos: usize,
    /// Aktueller Ordner.
    dir: PathBuf,
    /// Eingelesene und sortierte Einträge.
    entries: Vec<Entry>,
    /// Index der aktuellen Zeile.
    cursor: usize,
    /// Markierte Einträge (Pfade).
    marked: HashSet<PathBuf>,
    /// Sortierspalte.
    sort: SortCol,
    /// Aufsteigend sortieren?
    ascending: bool,
    /// Pfad-Texteingabe, wenn die Adresszeile gerade bearbeitet wird.
    editing: Option<String>,
    /// Kennung der Bildlaufliste (für gezieltes Scrollen).
    scroll_id: iced::widget::Id,
    /// Aktuelle Bildlaufposition in Pixeln.
    offset: f32,
    /// Sichtbare Höhe der Liste in Pixeln.
    view_h: f32,
    /// Fehlermeldung vom letzten Einlesen.
    error: Option<String>,
    /// Freier und gesamter Platz des Dateisystems.
    space: Option<(u64, u64)>,
}

impl Panel {
    /// Neues Panel in einem Ordner.
    fn new(dir: PathBuf) -> Self {
        Panel {
            tabs: vec![TabSave { dir: dir.clone(), cursor: 0, sort: SortCol::Name, ascending: true }],
            tab: 0,
            hist: vec![dir.clone()],
            hist_pos: 0,
            dir,
            entries: Vec::new(),
            cursor: 0,
            marked: HashSet::new(),
            sort: SortCol::Name,
            ascending: true,
            editing: None,
            scroll_id: iced::widget::Id::unique(),
            offset: 0.0,
            view_h: 600.0,
            error: None,
            space: None,
        }
    }

    /// Liest den Ordner neu ein und setzt die aktuelle Zeile auf `select`, falls vorhanden.
    fn load(&mut self, show_hidden: bool, select: Option<&PathBuf>) {
        match fsops::read_dir(&self.dir, show_hidden) {
            Ok(mut list) => {
                fsops::sort(&mut list, self.sort, self.ascending);
                self.entries = list;
                self.error = None;
            }
            Err(e) => {
                self.entries.clear();
                self.error = Some(e.to_string());
            }
        }
        self.space = fsops::space(&self.dir);
        // Markierungen auf Einträge beschränken, die es noch gibt.
        let present: HashSet<&PathBuf> = self.entries.iter().map(|e| &e.path).collect();
        self.marked.retain(|p| present.contains(p));
        // Gefunden: dorthin. Sonst bei Neuladen derselben Ansicht die alte Position halten (z. B. nach
        // dem Löschen), bei Ordnerwechsel (select = None) oben beginnen.
        let prev = if select.is_some() { self.cursor } else { 0 };
        let found = select.and_then(|s| self.entries.iter().position(|e| &e.path == s));
        self.cursor = found.unwrap_or(prev).min(self.entries.len().saturating_sub(1));
    }

    /// Merkt den aktuellen Ordner im Verlauf. Wer nach einem Zurück woanders hingeht,
    /// verwirft den „Vor“-Teil (wie im Browser). Der Verlauf ist auf 100 Einträge begrenzt.
    fn visit(&mut self) {
        if self.hist.get(self.hist_pos) == Some(&self.dir) {
            return;
        }
        self.hist.truncate(self.hist_pos + 1);
        self.hist.push(self.dir.clone());
        self.hist_pos = self.hist.len() - 1;
        if self.hist.len() > 100 {
            self.hist.remove(0);
            self.hist_pos -= 1;
        }
    }

    /// Schreibt den Zustand des aktiven Tabs in die Tab-Liste.
    fn stash(&mut self) {
        self.tabs[self.tab] = TabSave { dir: self.dir.clone(), cursor: self.cursor, sort: self.sort, ascending: self.ascending };
    }

    /// Lädt den Zustand von Tab `i` in das Panel.
    fn restore(&mut self, i: usize, show_hidden: bool) {
        self.tab = i;
        let s = self.tabs[i].clone();
        self.dir = s.dir;
        self.sort = s.sort;
        self.ascending = s.ascending;
        self.marked.clear();
        self.editing = None;
        self.load(show_hidden, None);
        self.cursor = s.cursor.min(self.entries.len().saturating_sub(1));
        self.visit();
    }

    /// Wechselt zu Tab `i`.
    fn switch_tab(&mut self, i: usize, show_hidden: bool) {
        if i < self.tabs.len() && i != self.tab {
            self.stash();
            self.restore(i, show_hidden);
        }
    }

    /// Neuer Tab als Kopie des aktuellen, direkt dahinter; er wird aktiv.
    fn new_tab(&mut self) {
        self.stash();
        let copy = self.tabs[self.tab].clone();
        self.tabs.insert(self.tab + 1, copy);
        self.tab += 1;
    }

    /// Schließt den aktiven Tab (der letzte bleibt).
    fn close_tab(&mut self, show_hidden: bool) {
        if self.tabs.len() > 1 {
            self.tabs.remove(self.tab);
            let i = self.tab.min(self.tabs.len() - 1);
            self.restore(i, show_hidden);
        }
    }

    /// Anzeigename von Tab `i`: letzter Ordnername.
    fn tab_name(&self, i: usize) -> String {
        let dir = if i == self.tab { &self.dir } else { &self.tabs[i].dir };
        dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into())
    }

    /// Die aktuelle Zeile, falls es eine gibt.
    fn current(&self) -> Option<&Entry> {
        self.entries.get(self.cursor)
    }

    /// Anzahl Ordner und Dateien (ohne Markierung).
    fn counts(&self) -> (usize, usize) {
        let dirs = self.entries.iter().filter(|e| e.is_dir).count();
        (dirs, self.entries.len() - dirs)
    }
}

/// Alle Nachrichten der Anwendung.
#[derive(Clone, Debug)]
enum Message {
    /// Taste gedrückt (nur wenn kein Widget sie verbraucht hat).
    Key(Key, Modifiers),
    /// Klick auf eine Zeile.
    Click(Side, usize, bool),
    /// Doppelklick auf eine Zeile.
    Open(Side, usize),
    /// Panel durch Klick aktivieren.
    Focus(Side),
    /// Spaltenkopf angeklickt.
    Sort(Side, SortCol),
    /// Ordner direkt ansteuern (Brotkrumen, Orte).
    Goto(Side, PathBuf),
    /// Adresszeile in den Textmodus schalten.
    EditPath(Side),
    /// Text der Adresszeile geändert.
    PathInput(Side, String),
    /// Adresszeile bestätigt.
    PathSubmit(Side),
    /// Eine Ebene hoch im aktiven Panel.
    Up,
    /// Zum Heimordner im aktiven Panel.
    Home,
    /// Aktives Panel neu einlesen.
    Refresh,
    /// Ordner des aktiven Panels im anderen öffnen.
    Mirror,
    /// Ordner der beiden Panels tauschen.
    Swap,
    /// Versteckte Dateien ein/aus.
    ToggleHidden,
    /// Hell/Dunkel umschalten.
    ToggleTheme,
    /// F4 per Knopf.
    Edit,
    /// Datei mit dem Standardprogramm öffnen.
    OpenExternal(PathBuf),
    /// Betrachter um so viele Zeilen verschieben (negativ = hoch).
    ViewMove(isize),
    /// Zwischen Quelltext und formatierter Darstellung umschalten.
    ViewSetMode(ViewMode),
    /// Link in der formatierten Markdown-Ansicht angeklickt.
    ViewLink(String),
    /// Pack-Dialog für die Auswahl öffnen.
    OpenPack,
    /// Terminal im Ordner des aktiven Panels öffnen (Alt+T).
    OpenTerminal,
    /// Dialog „Systemvoraussetzungen“ öffnen bzw. neu prüfen.
    OpenRequirements,
    /// Text in die Zwischenablage kopieren.
    CopyText(String),
    /// Installationshinweis einer Voraussetzung ein-/ausklappen.
    ReqToggle(&'static str),
    /// Konvertieren-Dialog für die Auswahl öffnen (Alt+F6).
    OpenConvert,
    ConvCat(convert::Category),
    ConvFormat(usize),
    ConvLevel(usize),
    ConvSameDir(bool),
    ConvDest(String),
    ConvDelete(bool),
    ConvApply,
    /// Archivname geändert.
    PackName(String),
    /// Archivformat gewählt.
    PackFormat(archive::Format),
    /// Packen starten.
    PackApply,
    /// Archiv unter dem Cursor in den Ordner des anderen Panels entpacken.
    Unpack,
    /// Vergleich öffnen (zwei markierte Dateien, sonst Cursor links gegen Cursor rechts).
    OpenDiff,
    /// Vergleichsansicht scrollen.
    DiffMove(isize),
    /// Zum nächsten (true) oder vorigen (false) Unterschied springen.
    DiffJump(bool),
    /// Netzwerk-Dialog öffnen.
    OpenNetwork,
    /// Protokoll gewählt.
    NetProto(netmount::Proto),
    /// Eingabefeld des Netzwerk-Dialogs geändert (0 Host, 1 Benutzer, 2 Passwort, 3 Pfad).
    NetField(u8, String),
    /// Verbindung aufbauen.
    NetConnect,
    /// Verbindungsversuch beendet: neuer Ordner oder Fehlertext.
    NetDone(Result<PathBuf, String>),
    /// Laufwerk trennen.
    NetUnmount(PathBuf),
    /// Trennen beendet.
    NetUnmounted(Result<(), String>),
    /// In ein verbundenes Laufwerk wechseln.
    NetGo(PathBuf),
    /// Rechte-Dialog für die Auswahl öffnen.
    OpenPerms,
    /// Rechtebit umschalten.
    PermBit(u32),
    /// Besitzer eingegeben.
    PermOwner(String),
    /// Gruppe eingegeben.
    PermGroup(String),
    /// „Auch in Unterordnern“ umschalten.
    PermRecursive(bool),
    /// Rechte übernehmen.
    PermApply,
    /// Beide Panels vergleichen und Unterschiede markieren.
    CompareDirs,
    /// Synchronisationsdialog öffnen und beide Panels vergleichen (Alt+S).
    OpenSync,
    /// Synchronisationsmodus umschalten.
    SyncMode(sync::Mode),
    /// Zwischen geöffneten Panels und angewählten Unterordnern wechseln.
    SyncScope(bool),
    /// Versteckte Dateien in die Synchronisation einbeziehen.
    SyncHidden(bool),
    /// Überzählige Dateien im Spiegelmodus in den Papierkorb löschen.
    SyncDeleteExtra(bool),
    /// Kategorie-Filter in der Sync-Vorschau ein-/ausschalten.
    SyncFilter(SyncFilterKind),
    /// Vergleich im Sync-Dialog neu starten.
    SyncRescan,
    /// Vergleich abgeschlossen.
    SyncScanDone(Result<Vec<sync::Entry>, String>),
    /// Aktion einer einzelnen Zeile im Sync-Plan direkt setzen (`→`, `←`, `⊘`, Papierkorb).
    SyncSetAction(usize, sync::Action),
    /// Synchronisation ausführen.
    SyncRun,
    /// Fertig-Ausschluss (Bit-Index in `syncprofile::PRESETS`) umschalten.
    SyncPreset(usize),
    /// Freie Ausschlussmuster geändert (wirkt beim nächsten Vergleich, Enter startet ihn).
    SyncExcludeInput(String),
    /// Gründlichen Vergleich umschalten.
    SyncDeep(bool),
    /// Bestätigungsabfrage verlassen, ohne zu starten.
    SyncConfirmBack,
    /// Plan als Textdatei speichern.
    SyncExportPlan,
    /// Verlauf der Sync-Läufe anzeigen.
    SyncShowHistory,
    /// Fortschritt der laufenden Synchronisation.
    SyncProgress(sync::Progress),
    /// Zwischenstand beim Einlesen: gefundene Einträge links / rechts.
    SyncScanProgress(sync::ScanSnapshot),
    /// Synchronisation abgeschlossen.
    SyncDone(Result<String, String>),
    /// Papierkorb-Ansicht öffnen.
    OpenTrash,
    /// Eintrag im Papierkorb an-/abwählen.
    TrashToggle(usize),
    /// Alle Einträge im Papierkorb wählen.
    TrashAll,
    /// Gewählte Einträge wiederherstellen.
    TrashRestore,
    /// Gewählte Einträge endgültig löschen.
    TrashPurge,
    /// Papierkorb leeren (mit Rückfrage).
    TrashEmpty,
    /// Im Verlauf zurück.
    Back,
    /// Im Verlauf vor.
    Forward,
    /// Verlaufsliste öffnen.
    OpenHistory,
    /// Eintrag der Verlaufsliste anspringen.
    HistGo(usize),
    /// Favoritenliste öffnen.
    OpenFavs,
    /// Aktuellen Ordner zu den Favoriten.
    FavAdd,
    /// Favorit entfernen.
    FavRemove(usize),
    /// Aktuelle Eingaben des Netzwerk-Dialogs als Verbindung merken.
    NetSave,
    /// Gemerkte Verbindung laden und sofort verbinden.
    NetSavedGo(usize),
    /// Gemerkte Verbindung vergessen.
    NetSavedRemove(usize),
    /// Gemerktes Netzlaufwerk aus der Ortsleiste verbinden (öffnet den Dialog, falls ein Passwort fehlt).
    NetSavedBar(usize),
    /// Laufende Operation anhalten bzw. fortsetzen.
    JobPause,
    /// Fortschrittsdialog schließen, die Operation läuft weiter.
    JobBackground,
    /// Nur die laufende Operation abbrechen (die Warteschlange läuft weiter).
    JobCancelCurrent,
    /// Wartende Operationen verwerfen.
    JobClearQueue,
    /// Fehlerhinweis einer Hintergrund-Operation wegklicken.
    JobDismissNote,
    /// Regelmäßige Prüfung auf neu eingesteckte oder entfernte Laufwerke.
    MountsCheck,
    /// Favorit anspringen.
    FavGo(PathBuf),
    /// Menü auf-/zuklappen.
    ToggleMenu(usize),
    /// Laufwerksauswahl für linkes (`Alt+F1`) oder rechtes (`Alt+F2`) Panel öffnen/schließen.
    ToggleDrives(Side),
    /// Laufwerksauswahl schließen.
    CloseDrives,
    /// Laufwerksliste (lokal, USB, Netz) neu einlesen.
    RefreshDrives,
    /// Gewähltes Laufwerk im angegebenen Panel öffnen.
    SelectDrive(Side, PathBuf),
    /// USB- oder GVfs-Laufwerk sicher auswerfen/trennen.
    EjectDrive(usize),
    /// Ergebnis des Auswerfens (erfolgreich mit Bezeichnung oder Fehlertext).
    DriveEjected(Result<(PathBuf, String), String>),
    /// Alle Einträge markieren.
    SelectAll,
    /// Alle Markierungen aufheben.
    ClearMarks,
    /// Markierung umkehren.
    InvertMarks,
    /// Vollständigen Pfad der aktuellen Zeile in die Zwischenablage.
    CopyPath,
    /// Namen der aktuellen Zeile in die Zwischenablage.
    CopyName,
    /// Mehrfach-Umbenennen für die aktuelle Auswahl.
    OpenMulti,
    /// Hilfe: Tastenkürzel und Info.
    OpenHelp,
    /// Mehrfach-Umbenennen: Eingabefeld geändert (Maske, Suchen, Ersetzen, Start, Stellen).
    MultiField(MultiField, String),
    /// Mehrfach-Umbenennen: Schreibweise gewählt.
    MultiCase(multirename::CaseMode),
    /// Mehrfach-Umbenennen ausführen.
    MultiApply,
    /// Suchdialog öffnen.
    OpenSearch,
    /// Namensmuster geändert.
    SearchName(String),
    /// Suchtext geändert.
    SearchContent(String),
    /// Suche starten.
    SearchStart,
    /// Suche beendet.
    SearchDone(Vec<search::Hit>, bool),
    /// Treffer anspringen.
    SearchGoto(PathBuf),
    /// Neuer Tab im Panel.
    NewTab(Side),
    /// Aktiven Tab des Panels schließen.
    CloseTab(Side),
    /// Tab wählen.
    SelectTab(Side, usize),
    /// Nächster Tab im aktiven Panel.
    NextTab,
    /// Text der Befehlszeile geändert.
    CmdInput(String),
    /// Befehlszeile mit Enter abgeschickt.
    CmdSubmit,
    /// Befehl ist fertig: Ausgabe und Exit-Status.
    CmdDone(String),
    /// Darstellungsdialog öffnen.
    OpenLook,
    /// Look wählen.
    SetLook(Look),
    /// Hell/Dunkel/System wählen.
    SetModus(Modus),
    /// Akzentfarbe wählen (`None` = automatisch).
    SetAkzent(Option<usize>),
    /// Zeilendichte wählen.
    SetDichte(Dichte),
    SetSprache(i18n::Lang),
    /// Bildlaufliste hat gescrollt.
    Scrolled(Side, scrollable::Viewport),
    /// Dateioperation starten (F-Tasten, Werkzeugleiste).
    Op(OpKind),
    /// Dialog bestätigt (mit gewünschter Überschreib-Regel bzw. Löschart).
    DialogConfirm(ConfirmChoice),
    /// Dialog abgebrochen (bei laufender Operation: Abbruch anfordern).
    DialogCancel,
    /// Text im Eingabedialog geändert.
    DialogInput(String),
    /// Eingabedialog bestätigt.
    DialogSubmit,
    /// Fortschritt vom Arbeits-Thread.
    JobProgress(ops::Progress),
    /// Arbeits-Thread ist fertig.
    JobDone(Result<String, String>),
    /// Takt während einer Operation: hält die Oberfläche wach und aktuell.
    Tick,
    #[cfg(feature = "screenshots")]
    ShotTick,
    #[cfg(feature = "screenshots")]
    ShotTaken(&'static str, iced::window::Screenshot),
    /// Programm beenden.
    Quit,
}

/// Wahl im Bestätigungsdialog (Kopieren/Verschieben/Löschen).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmChoice {
    /// Standardaktion (Kopieren/Verschieben: nichts überschreiben; Löschen: Papierkorb).
    Default,
    /// Explizite Überschreib-Regel für Kopieren/Verschieben.
    Overwrite(ops::Overwrite),
    /// Endgültig löschen (am Papierkorb vorbei).
    Permanent,
}

/// Art einer Dateioperation (F-Tasten).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpKind {
    /// F3: Anzeigen (mit dem Standardprogramm öffnen).
    View,
    /// F5: Kopieren.
    Copy,
    /// F6: Verschieben.
    Move,
    /// F7: Neuer Ordner.
    MkDir,
    /// F8: Löschen.
    Delete,
    /// F2 / Umschalt+F6: Umbenennen.
    Rename,
}

/// Ein offener Dialog über der Oberfläche.
enum Dialog {
    /// Rückfrage vor Kopieren, Verschieben oder Löschen.
    Confirm {
        /// Welche Operation bestätigt wird.
        kind: OpKind,
        /// Betroffene Elemente.
        sources: Vec<PathBuf>,
        /// Zielordner (nicht beim Löschen).
        dest: Option<PathBuf>,
        /// Wie viele Ziele schon existieren.
        conflicts: usize,
    },
    /// Texteingabe (neuer Ordner, Umbenennen).
    Input {
        /// Welche Operation.
        kind: OpKind,
        /// Aktueller Text.
        text: String,
        /// Beim Umbenennen: das Original.
        original: Option<PathBuf>,
    },
    /// Dateien in ein anderes Format konvertieren (Alt+F6, braucht ffmpeg).
    Convert {
        /// Konvertierbare Dateien der Auswahl mit Größe.
        all: Vec<(PathBuf, u64)>,
        /// Anzahl nicht konvertierbarer Einträge der Auswahl (andere Endung, Ordner).
        ignored: usize,
        cat: convert::Category,
        /// Index in `convert::FORMATS`.
        format: usize,
        level: usize,
        /// Ergebnis neben dem Original ablegen?
        same_dir: bool,
        /// Zielordner, wenn nicht neben dem Original.
        dest: String,
        /// Original nach Erfolg in den Papierkorb?
        delete: bool,
        /// Codec der ersten Datei (für den Hinweis auf erneuten Qualitätsverlust).
        codec: Option<String>,
        ffmpeg: bool,
    },
    /// Systemvoraussetzungen: welche externen Programme da sind und wie man sie nachinstalliert.
    Requirements {
        distro: deps::Distro,
        results: Vec<deps::DepResult>,
        /// Nur diese Einträge zeigen (leer = alle).
        focus: Vec<&'static str>,
        /// Warum der Dialog aufging.
        reason: Option<String>,
        /// Zeilen, bei denen Installationsbefehl und Hinweis aufgeklappt sind.
        expanded: Vec<&'static str>,
    },
    /// Vordergrund-Ansicht der laufenden Operation (Zustand steht in `App::job`).
    Progress,
    /// Fehlermeldung.
    Error(String),
    /// Darstellung: Look, Hell/Dunkel, Akzent, Dichte.
    Look,
    /// Tastenkürzel und Info.
    Help,
    /// Rechte ändern (chmod/chown).
    Perms { items: Vec<PathBuf>, mode: u32, orig_mode: u32, owner: String, group: String, orig_owner: String, orig_group: String, recursive: bool, has_dir: bool },
    /// Netzlaufwerke verbinden (SFTP, FTP, SMB, WebDAV) und verbundene verwalten.
    Network { proto: netmount::Proto, host: String, user: String, password: String, path: String, status: Option<(bool, String)>, busy: bool, mounts: Vec<netmount::Mount> },
    /// Archiv packen: Auswahl, Name, Format, Zielordner (Ordner des anderen Panels).
    Pack { items: Vec<PathBuf>, name: String, format: archive::Format, dest: PathBuf },
    /// Zwei-Spalten-Vergleich zweier Textdateien.
    Diff { left: PathBuf, right: PathBuf, diff: diff::Diff, top: usize },
    /// Verlauf des aktiven Panels.
    History,
    /// Papierkorb: Einträge, Auswahl und ob „Leeren“ schon einmal angeklickt wurde.
    Trash { items: Vec<trash::TrashItem>, sel: Vec<bool>, confirm: bool },
    /// Favoritenverwaltung.
    Favs,
    /// Dateibetrachter (F3).
    View {
        path: PathBuf,
        size: u64,
        content: viewer::Content,
        top: usize,
        /// Syntaxgefärbter Quelltext, Zeile für Zeile (`None` = Sprache unbekannt oder kein Text).
        hl: Option<Vec<Vec<viewer::Span>>>,
        /// Markdown-Dokument, bei `.md`-Dateien.
        md: Option<Vec<iced::widget::markdown::Item>>,
        /// Quelltext oder formatierte Darstellung.
        mode: ViewMode,
    },
    /// Mehrfach-Umbenennen mit Live-Vorschau.
    Multi { items: Vec<PathBuf>, set: multirename::Settings },
    /// Dateisuche (Alt+F7).
    Search { root: PathBuf, name: String, content: String, state: SearchState },
    /// Ausgabe eines Shell-Befehls (`None` = läuft noch).
    Cmd { cmd: String, out: Option<String> },
    /// Verzeichnisse rekursiv synchronisieren (Alt+S).
    Sync {
        left: PathBuf,
        right: PathBuf,
        /// Optionales Paar aus den geöffneten Panel-Ordnern (falls gültig).
        panel_pair: Option<(PathBuf, PathBuf)>,
        /// Optionales Paar aus den links/rechts markierten bzw. angewählten Unterordnern (falls gültig).
        selected_pair: Option<(PathBuf, PathBuf)>,
        /// `true` = angewählte Unterordner aktiv, `false` = geöffnete Panel-Ordner aktiv.
        use_selected: bool,
        mode: sync::Mode,
        include_hidden: bool,
        delete_extra: bool,
        filter: sync::Filter,
        /// Gründlicher Vergleich: Inhalt auch bei gleicher Größe und Zeit prüfen.
        deep: bool,
        /// Ausschlussmuster (Fertig-Muster wie Rusts `target/` plus freie Muster).
        excludes: syncprofile::Excludes,
        /// Wartet auf die Bestätigung vor dem Start (bei Löschungen oder sehr vielen Einträgen).
        confirm: bool,
        phase: SyncPhase,
    },
    /// Verlauf der Sync-Läufe (neueste zuerst).
    SyncHistory { lines: Vec<String> },
}

/// Zustand des schwebenden Laufwerks-Popups (Alt+F1 links, Alt+F2 rechts).
struct DrivePopup {
    /// Zielpanel.
    side: Side,
    /// Aktuell per Tastatur markierter Index in `App::drives`.
    selected: usize,
    /// Kurze Rückmeldung (z. B. nach dem Auswerfen): `(ok, text)`.
    status: Option<(bool, String)>,
}

/// Die gerade laufende Datei-Operation (Kopieren, Verschieben, Löschen).
struct RunningJob {
    /// Überschrift („Kopieren“ …).
    title: &'static str,
    /// Letzte Fortschrittsmeldung.
    progress: Option<ops::Progress>,
    /// Abbruch-Flag für den Arbeits-Thread.
    cancel: Arc<AtomicBool>,
    /// Pause-Flag: solange gesetzt, hält der Arbeits-Thread zwischen zwei Blöcken an.
    pause: Arc<AtomicBool>,
}

/// Anwendungszustand.
struct App {
    /// Linkes Panel.
    left: Panel,
    /// Rechtes Panel.
    right: Panel,
    /// Aktives Panel.
    active: Side,
    /// Versteckte Dateien anzeigen?
    show_hidden: bool,
    /// Favoriten (Ordner), gespeichert in der Konfiguration.
    favs: Vec<PathBuf>,
    /// Gemerkte Netzlaufwerke (ohne Passwörter).
    net_saved: Vec<netfav::Saved>,
    /// Fingerabdruck der Einhängepunkte beim letzten Check (erkennt Einstecken/Abziehen).
    mounts_sig: u64,
    /// Laufende Operation (läuft auch weiter, wenn der Fortschrittsdialog im Hintergrund ist).
    job: Option<RunningJob>,
    /// Wartende Operationen, werden nacheinander abgearbeitet.
    job_queue: std::collections::VecDeque<(&'static str, ops::Job)>,
    /// Fehlermeldung einer Hintergrund-Operation, bis sie weggeklickt wird.
    job_note: Option<String>,
    /// Welches Menü der Menüleiste gerade aufgeklappt ist.
    menu: Option<usize>,
    /// Erkannte Laufwerke (lokal, USB, Netz).
    drives: Vec<drives::Drive>,
    /// Offenes Laufwerks-Auswahl-Popup (Alt+F1 / Alt+F2 oder Klick auf den Laufwerks-Button).
    drive_popup: Option<DrivePopup>,
    /// Text der Befehlszeile.
    cmd: String,
    /// Hat die Befehlszeile gerade den Fokus (dann gehören ihr alle Tasten)?
    cmd_focus: bool,
    /// Darstellungs-Einstellungen (Look, Hell/Dunkel, Akzent, Dichte).
    einst: Einstellungen,
    /// Beim Start erkanntes Systemschema (für „wie das System“).
    system_hell: Helligkeit,
    /// Das aus den Einstellungen gebaute Design.
    design: Design,
    /// Die daraus abgeleitete Palette für die selbst gezeichnete Oberfläche.
    pal: Palette,
    /// Zeilenhöhe der Dateiliste in Pixeln.
    row_h: f32,
    /// Schnellzugriff-Orte.
    places: Vec<fsops::Place>,
    /// Offener Dialog, falls einer da ist.
    dialog: Option<Dialog>,
}

impl App {
    /// Startzustand: beide Panels im Heimordner, oder in den Ordnern aus den Argumenten
    /// (`rcommander [links] [rechts]`; ungültige Pfade werden ignoriert).
    fn new() -> (Self, Task<Message>) {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
        let mut args = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.is_dir());
        let left_dir = args.next().unwrap_or_else(|| home.clone());
        let right_dir = args.next().unwrap_or(home);
        let mut left = Panel::new(left_dir);
        let mut right = Panel::new(right_dir);
        left.load(false, None);
        right.load(false, None);
        let einst = Einstellungen::laden();
        i18n::set(einst.sprache);
        iced_stilwahl::set_uebersetzer(i18n::hook);
        let system_hell = Helligkeit::automatisch();
        let design = einst.design(system_hell);
        let pal = Palette::aus_design(&design, einst.look);
        let mut app = {
            App {
                left,
                right,
                active: Side::Left,
                show_hidden: false,
                favs: fav::laden(),
                net_saved: netfav::laden(),
                mounts_sig: drives::signature(),
                job: None,
                job_queue: Default::default(),
                job_note: None,
                menu: None,
                drives: drives::list(),
                drive_popup: None,
                cmd: String::new(),
                cmd_focus: false,
                einst,
                system_hell,
                design,
                pal,
                row_h: einst.dichte.zeilenhoehe(),
                places: fsops::places(),
                dialog: None,
            }
        };
        // Beim allerersten Start einmal die Systemvoraussetzungen prüfen (nicht in Tests, sie schreiben eine Marker-Datei).
        if !cfg!(test) {
            app.first_run_check();
        }
        (app, Task::none())
    }

    /// Beim ersten Start: fehlen Programme für einzelne Funktionen, den Voraussetzungs-Dialog zeigen. Danach nie wieder
    /// automatisch (Marker-Datei im Konfigurationsordner; Einstellungen → Systemvoraussetzungen geht jederzeit).
    fn first_run_check(&mut self) {
        let Some(marker) = look::config_dir().map(|d| d.join("voraussetzungen-geprueft")) else { return };
        if marker.exists() {
            return;
        }
        if let Some(dir) = marker.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&marker, "Die Systemvoraussetzungen wurden beim ersten Start geprüft.\n");
        let distro = deps::Distro::detect();
        let results = deps::check_all(distro);
        if results.iter().any(|r| !r.found) {
            let reason = Some("Willkommen! Für einige Funktionen fehlen noch Programme. Der Commander läuft auch so; nur die genannten Funktionen sind eingeschränkt.".to_string());
            let expanded = results.iter().filter(|r| !r.found).map(|r| r.name).collect();
            self.dialog = Some(Dialog::Requirements { distro, results, focus: Vec::new(), reason, expanded });
        }
    }

    /// Prüft, ob die genannten Voraussetzungen (Namen aus `deps::check_all`) da sind. Fehlt etwas, öffnet sich der
    /// Voraussetzungs-Dialog mit genau diesen Einträgen und der Grund steht oben; Rückgabe `true` = bitte abbrechen.
    fn require(&mut self, names: &[&'static str], reason: &str) -> bool {
        let distro = deps::Distro::detect();
        let results = deps::check_all(distro);
        if !results.iter().any(|r| names.contains(&r.name) && !r.found) {
            return false;
        }
        self.drive_popup = None;
        let expanded = results.iter().filter(|r| !r.found && names.contains(&r.name)).map(|r| r.name).collect();
        self.dialog = Some(Dialog::Requirements { distro, results, focus: names.to_vec(), reason: Some(reason.to_string()), expanded });
        true
    }

    /// Baut Design und Palette nach einer Änderung der Einstellungen neu und speichert sie.
    fn rebuild(&mut self) {
        self.design = self.einst.design(self.system_hell);
        self.pal = Palette::aus_design(&self.design, self.einst.look);
        self.row_h = self.einst.dichte.zeilenhoehe();
        self.einst.speichern();
    }

    /// Das iced-Theme zum Design (für Widgets ohne eigenen Style: Tooltips, Menüs).
    fn theme(&self) -> Theme {
        self.design.theme()
    }

    /// Tastaturereignisse abonnieren.
    #[cfg(feature = "screenshots")]
    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([self.subscription_base(), iced::time::every(Duration::from_millis(1000)).map(|_| Message::ShotTick)])
    }

    #[cfg(not(feature = "screenshots"))]
    fn subscription(&self) -> Subscription<Message> {
        self.subscription_base()
    }

    /// Die immer aktiven Ereignisquellen; während Jobs, Suche oder Sync kommt ein schneller Tick dazu, damit der Fortschritt zuverlässig neu gezeichnet wird.
    fn subscription_base(&self) -> Subscription<Message> {
        let keys = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed { key, modifiers, .. } => Some(Message::Key(key, modifiers)),
            _ => None,
        });
        // Solange eine Operation läuft, tickt ein Timer: das weckt die Ereignisschleife zuverlässig,
        // damit Fortschritt und Abschluss sofort erscheinen (nicht erst beim nächsten Tastendruck).
        let mounts = iced::time::every(Duration::from_secs(2)).map(|_| Message::MountsCheck);
        let keys = Subscription::batch([keys, mounts]);
        if self.job.is_some() || matches!(
            self.dialog,
            Some(Dialog::Progress { .. })
                | Some(Dialog::Cmd { out: None, .. })
                | Some(Dialog::Search { state: SearchState::Running(_), .. })
                | Some(Dialog::Sync { phase: SyncPhase::Scanning { .. } | SyncPhase::Running { .. }, .. })
        ) {
            Subscription::batch([keys, iced::time::every(Duration::from_millis(80)).map(|_| Message::Tick)])
        } else {
            keys
        }
    }

    /// Ablauf der Bildschirmfotos: Zustand vorbereiten, ein paar Ticks warten, fotografieren;
    /// erst wenn das Foto angekommen ist (`ShotTaken`), kommt der nächste Schritt.
    #[cfg(feature = "screenshots")]
    fn shot_tick(&mut self) -> Task<Message> {
        const NAMES: [&str; 5] = ["haupt", "sync", "konvertieren", "betrachter", "darstellung"];
        let i = SHOT_STEP.load(Ordering::Relaxed);
        let t = SHOT_TICKS.fetch_add(1, Ordering::Relaxed);
        if i >= NAMES.len() {
            return if t > 0 { iced::exit() } else { Task::none() };
        }
        let root = PathBuf::from(std::env::var("RCOMMANDER_DEMO").unwrap_or_default());
        // Ticks seit dem Vorbereiten: 0 = vorbereiten, 3 = fotografieren, danach alle 8 Ticks erneut versuchen.
        let phase = t % 12;
        if phase == 3 || phase == 11 {
            let name = NAMES[i];
            return Task::batch([iced::window::latest().and_then(iced::window::screenshot).map(move |s| Message::ShotTaken(name, s)), Task::done(Message::Tick)]);
        }
        if phase != 0 {
            return Task::none();
        }
        self.dialog = None;
        let open = |panel: &mut Panel, dir: PathBuf| {
            *panel = Panel::new(dir);
            panel.load(false, None);
        };
        match i {
            0 => {
                open(&mut self.left, root.join("Projekte/wetterstation"));
                open(&mut self.right, root.join("Backup/wetterstation"));
                self.left.cursor = 1;
                self.left.marked = self.left.entries.iter().filter(|e| e.name == "Cargo.toml" || e.name == "README.md").map(|e| e.path.clone()).collect();
                Task::none()
            }
            1 => self.update(Message::OpenSync),
            2 => {
                open(&mut self.left, root.join("Musik/Album"));
                let _ = self.update(Message::SelectAll);
                self.update(Message::OpenConvert)
            }
            3 => {
                open(&mut self.left, root.join("Projekte/wetterstation"));
                self.left.cursor = self.left.entries.iter().position(|e| e.name == "README.md").unwrap_or(0);
                self.update(Message::Key(Key::Named(Named::F3), Modifiers::empty()))
            }
            _ => self.update(Message::OpenLook),
        }
    }

    /// Zugriff auf ein Panel.
    fn panel(&self, side: Side) -> &Panel {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    /// Veränderlicher Zugriff auf ein Panel.
    fn panel_mut(&mut self, side: Side) -> &mut Panel {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    /// Scrollt so, dass die aktuelle Zeile sichtbar ist.
    fn ensure_visible(&mut self, side: Side) -> Task<Message> {
        let rh = self.row_h;
        let p = self.panel_mut(side);
        let top = p.cursor as f32 * rh;
        let bottom = top + rh;
        let mut target = p.offset;
        if top < p.offset {
            target = top;
        } else if bottom > p.offset + p.view_h {
            target = bottom - p.view_h;
        }
        if (target - p.offset).abs() < 0.5 {
            return Task::none();
        }
        p.offset = target;
        iced::widget::operation::scroll_to(p.scroll_id.clone(), scrollable::AbsoluteOffset { x: 0.0, y: target })
    }

    /// Wechselt den Ordner eines Panels; `select` wird danach angewählt.
    fn navigate(&mut self, side: Side, dir: PathBuf, select: Option<PathBuf>) -> Task<Message> {
        let hidden = self.show_hidden;
        let p = self.panel_mut(side);
        let changed = p.dir != dir;
        p.dir = dir;
        if changed {
            p.marked.clear();
            p.visit();
        }
        p.editing = None;
        p.load(hidden, select.as_ref());
        // Nach einem Ordnerwechsel immer oben beginnen, dann zur Auswahl scrollen.
        p.offset = 0.0;
        let reset = iced::widget::operation::scroll_to(p.scroll_id.clone(), scrollable::AbsoluteOffset { x: 0.0, y: 0.0 });
        Task::batch([reset, self.ensure_visible(side)])
    }

    /// Öffnet die Zeile: Ordner betreten, Dateien mit dem Standardprogramm starten.
    fn open(&mut self, side: Side, idx: usize) -> Task<Message> {
        let Some(e) = self.panel(side).entries.get(idx).cloned() else { return Task::none() };
        if e.is_dir {
            self.navigate(side, e.path, None)
        } else {
            // xdg-open übernimmt die Zuordnung.
            if self.require(&["xdg-open"], "Zum Öffnen von Dateien mit dem Standardprogramm fehlt xdg-open.") {
                return Task::none();
            }
            let _ = std::process::Command::new("xdg-open").arg(&e.path).spawn();
            Task::none()
        }
    }

    /// Liest den Papierkorb neu ein und zeigt ihn im Dialog (neueste Einträge zuerst).
    fn load_trash(&mut self, confirm: bool) {
        match trash::os_limited::list() {
            Ok(mut items) => {
                items.sort_by_key(|i| std::cmp::Reverse(i.time_deleted));
                let sel = vec![false; items.len()];
                self.dialog = Some(Dialog::Trash { items, sel, confirm });
            }
            Err(e) => self.dialog = Some(Dialog::Error(format!("Papierkorb nicht lesbar: {e}"))),
        }
    }

    /// Springt zu Verlaufseintrag `i` (ohne den Verlauf umzuschreiben).
    fn go_hist(&mut self, side: Side, i: usize) -> Task<Message> {
        let Some(dir) = self.panel(side).hist.get(i).cloned() else { return Task::none() };
        let old = self.panel(side).dir.clone();
        self.panel_mut(side).hist_pos = i;
        // Kommen wir aus einem Unterordner des Ziels, steht der Cursor danach wieder auf ihm.
        let select = old.ancestors().find(|a| a.parent() == Some(dir.as_path())).map(|a| a.to_path_buf());
        self.navigate(side, dir, select)
    }

    /// Eine Ebene höher; der Ordner, aus dem wir kommen, wird wieder angewählt.
    fn go_up(&mut self, side: Side) -> Task<Message> {
        let dir = self.panel(side).dir.clone();
        match dir.parent() {
            Some(parent) => self.navigate(side, parent.to_path_buf(), Some(dir.clone())),
            None => Task::none(),
        }
    }

    /// Setzt die aktuelle Zeile und scrollt dorthin.
    fn set_cursor(&mut self, side: Side, idx: isize) -> Task<Message> {
        let p = self.panel_mut(side);
        if p.entries.is_empty() {
            return Task::none();
        }
        p.cursor = idx.clamp(0, p.entries.len() as isize - 1) as usize;
        self.ensure_visible(side)
    }

    /// Markiert/entmarkiert die aktuelle Zeile und rückt eine Zeile vor (Commander-üblich).
    fn toggle_mark(&mut self, side: Side) -> Task<Message> {
        let p = self.panel_mut(side);
        if let Some(e) = p.entries.get(p.cursor) {
            let path = e.path.clone();
            if !p.marked.remove(&path) {
                p.marked.insert(path);
            }
        }
        let next = p.cursor as isize + 1;
        self.set_cursor(side, next)
    }

    /// Die Auswahl eines Panels: alle markierten Einträge, sonst die aktuelle Zeile.
    fn selection(&self, side: Side) -> Vec<PathBuf> {
        let p = self.panel(side);
        let marked: Vec<PathBuf> = p.entries.iter().filter(|e| p.marked.contains(&e.path)).map(|e| e.path.clone()).collect();
        if marked.is_empty() { p.current().map(|e| vec![e.path.clone()]).unwrap_or_default() } else { marked }
    }

    /// Liest beide Panels neu ein; `select` wählt danach einen Eintrag im angegebenen Panel an.
    fn reload_both(&mut self, select: Option<(Side, PathBuf)>) -> Task<Message> {
        let mut tasks = Vec::new();
        for s in [Side::Left, Side::Right] {
            let dir = self.panel(s).dir.clone();
            let keep = match &select {
                Some((ss, path)) if *ss == s => Some(path.clone()),
                _ => self.panel(s).current().map(|e| e.path.clone()),
            };
            tasks.push(self.navigate(s, dir, keep));
        }
        Task::batch(tasks)
    }

    /// Hebt die Markierungen in beiden Panels auf (nach dem Mehrfach-Umbenennen sind die Pfade veraltet).
    fn marked_clear_all(&mut self) {
        self.left.marked.clear();
        self.right.marked.clear();
    }

    /// F4: Datei im Texteditor öffnen. Es wird der erste installierte GUI-Editor genommen,
    /// sonst fällt es auf `xdg-open` zurück.
    fn edit_current(&mut self) -> Task<Message> {
        let Some(e) = self.panel(self.active).current() else { return Task::none() };
        if e.kind == fsops::Kind::Folder {
            return Task::none();
        }
        let path = e.path.clone();
        let editors = ["kate", "kwrite", "gnome-text-editor", "gedit", "mousepad", "xdg-open"];
        let found = std::env::var_os("PATH").and_then(|paths| {
            editors.iter().find(|ed| std::env::split_paths(&paths).any(|d| d.join(ed).is_file()))
        });
        match found {
            Some(ed) => {
                let _ = std::process::Command::new(ed).arg(&path).spawn();
            }
            None => self.dialog = Some(Dialog::Error("Kein Texteditor gefunden (kate, gedit, …).".into())),
        }
        Task::none()
    }

    /// Befehlszeile abschicken: `sh -c` im Ordner des aktiven Panels, Ausgabe im Dialog.
    /// Ein Thread wartet auf das Ende, damit die Oberfläche nicht hängt (GUI-Programme
    /// laufen einfach weiter, der Dialog zeigt dann „läuft noch“).
    fn run_command(&mut self) -> Task<Message> {
        let cmd = self.cmd.trim().to_string();
        self.cmd.clear();
        self.cmd_focus = false;
        let unfocus = iced::widget::operation::focus(iced::widget::Id::new("kein-fokus"));
        if cmd.is_empty() {
            return unfocus;
        }
        let dir = self.panel(self.active).dir.clone();
        self.dialog = Some(Dialog::Cmd { cmd: cmd.clone(), out: None });
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let res = std::process::Command::new("sh").arg("-c").arg(&cmd).current_dir(&dir).stdin(std::process::Stdio::null()).output();
            let text = match res {
                Ok(o) => {
                    let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
                    s.push_str(&String::from_utf8_lossy(&o.stderr));
                    if s.trim().is_empty() { format!("(keine Ausgabe, Status {})", o.status.code().unwrap_or(-1)) } else { s }
                }
                Err(e) => format!("Start fehlgeschlagen: {e}"),
            };
            let _ = tx.send(text);
        });
        Task::batch([unfocus, Task::perform(async move { rx.await.unwrap_or_default() }, Message::CmdDone)])
    }

    /// Startet eine Dateioperation: meist erst ein Dialog mit Rückfrage.
    fn begin_op(&mut self, kind: OpKind) -> Task<Message> {
        let side = self.active;
        let sources = self.selection(side);
        match kind {
            OpKind::View => {
                let Some(e) = self.panel(side).current().cloned() else { return Task::none() };
                if e.is_dir {
                    return self.navigate(side, e.path, None);
                }
                let content = viewer::load(&e.path);
                // Farben passend zum Untergrund wählen (dunkle Liste → helle Token-Farben).
                let dark = iced_stilwahl::farben::kontrast(self.pal.list, Color::WHITE) > iced_stilwahl::farben::kontrast(self.pal.list, Color::BLACK);
                let (mut hl, mut md, mut mode) = (None, None, ViewMode::Source);
                if let viewer::Content::Text(txt, _) = &content {
                    hl = viewer::highlight_token(&e.path).and_then(|tok| viewer::highlight(txt, &tok, dark));
                    if viewer::is_markdown(&e.path) {
                        md = Some(iced::widget::markdown::parse(txt).collect());
                        mode = ViewMode::Rendered;
                    }
                }
                self.dialog = Some(Dialog::View { path: e.path, size: e.size, content, top: 0, hl, md, mode });
                Task::none()
            }
            OpKind::Copy | OpKind::Move => {
                let dest = self.panel(side.other()).dir.clone();
                if sources.is_empty() {
                    return Task::none();
                }
                if dest == self.panel(side).dir {
                    self.dialog = Some(Dialog::Error("Quell- und Zielordner sind identisch.".into()));
                    return Task::none();
                }
                let conflicts = sources.iter().filter(|s| s.file_name().is_some_and(|n| dest.join(n).symlink_metadata().is_ok())).count();
                self.dialog = Some(Dialog::Confirm { kind, sources, dest: Some(dest), conflicts });
                Task::none()
            }
            OpKind::Delete => {
                if !sources.is_empty() {
                    self.dialog = Some(Dialog::Confirm { kind, sources, dest: None, conflicts: 0 });
                }
                Task::none()
            }
            OpKind::MkDir => {
                self.dialog = Some(Dialog::Input { kind, text: String::new(), original: None });
                iced::widget::operation::focus(iced::widget::Id::new("dialogfield"))
            }
            OpKind::Rename if sources.len() > 1 => {
                self.dialog = Some(Dialog::Multi { items: sources, set: multirename::Settings::default() });
                iced::widget::operation::focus(iced::widget::Id::new("multimask"))
            }
            OpKind::Rename => {
                let Some(e) = self.panel(side).current() else { return Task::none() };
                self.dialog = Some(Dialog::Input { kind, text: e.name.clone(), original: Some(e.path.clone()) });
                iced::widget::operation::focus(iced::widget::Id::new("dialogfield"))
            }
        }
    }

    /// Tasten bei offenem Dialog: Enter bestätigt, Escape bricht ab.
    fn dialog_key(&mut self, key: &Key) -> Task<Message> {
        let enter = matches!(key.as_ref(), Key::Named(Named::Enter));
        let esc = matches!(key.as_ref(), Key::Named(Named::Escape));
        match &self.dialog {
            Some(Dialog::Confirm { .. }) if enter => self.update(Message::DialogConfirm(ConfirmChoice::Default)),
            Some(Dialog::View { .. }) if esc || enter => {
                self.dialog = None;
                Task::none()
            }
            Some(Dialog::View { md: Some(_), mode, .. }) if matches!(key.as_ref(), Key::Character("m" | "M") | Key::Named(Named::Tab)) => {
                let next = if *mode == ViewMode::Rendered { ViewMode::Source } else { ViewMode::Rendered };
                self.update(Message::ViewSetMode(next))
            }
            Some(Dialog::View { .. }) => match key.as_ref() {
                Key::Named(Named::ArrowDown) => self.update(Message::ViewMove(1)),
                Key::Named(Named::ArrowUp) => self.update(Message::ViewMove(-1)),
                Key::Named(Named::PageDown | Named::Space) => self.update(Message::ViewMove(VIEW_LINES as isize - 1)),
                Key::Named(Named::PageUp) => self.update(Message::ViewMove(-(VIEW_LINES as isize - 1))),
                Key::Named(Named::Home) => self.update(Message::ViewMove(isize::MIN / 2)),
                Key::Named(Named::End) => self.update(Message::ViewMove(isize::MAX / 2)),
                _ => Task::none(),
            },
            Some(Dialog::Diff { .. }) if esc || enter => {
                self.dialog = None;
                Task::none()
            }
            Some(Dialog::Diff { .. }) => match key.as_ref() {
                Key::Named(Named::ArrowDown) => self.update(Message::DiffMove(1)),
                Key::Named(Named::ArrowUp) => self.update(Message::DiffMove(-1)),
                Key::Named(Named::PageDown | Named::Space) => self.update(Message::DiffMove(VIEW_LINES as isize - 1)),
                Key::Named(Named::PageUp) => self.update(Message::DiffMove(-(VIEW_LINES as isize - 1))),
                Key::Named(Named::Home) => self.update(Message::DiffMove(isize::MIN / 2)),
                Key::Named(Named::End) => self.update(Message::DiffMove(isize::MAX / 2)),
                Key::Character("n") => self.update(Message::DiffJump(true)),
                Key::Character("p") => self.update(Message::DiffJump(false)),
                _ => Task::none(),
            },
            Some(Dialog::Pack { .. }) if enter => self.update(Message::PackApply),
            Some(Dialog::Convert { .. }) if enter => self.update(Message::ConvApply),
            Some(Dialog::Pack { .. }) if esc => self.update(Message::DialogCancel),
            Some(Dialog::Perms { .. } | Dialog::Network { .. }) if esc => self.update(Message::DialogCancel),
            Some(Dialog::Trash { .. }) if esc => self.update(Message::DialogCancel),
            // Tastatur im Papierkorb: A wählt alles, Enter stellt die Auswahl wieder her.
            Some(Dialog::Trash { .. }) if enter => self.update(Message::TrashRestore),
            Some(Dialog::Trash { .. }) if matches!(key.as_ref(), Key::Character("a")) => self.update(Message::TrashAll),
            Some(Dialog::History | Dialog::Favs) if esc || enter => {
                self.dialog = None;
                Task::none()
            }
            Some(Dialog::Help) if enter || esc => {
                self.dialog = None;
                Task::none()
            }
            Some(Dialog::Multi { .. }) if esc => self.update(Message::DialogCancel),
            Some(Dialog::Search { .. }) if esc => self.update(Message::DialogCancel),
            Some(Dialog::Error(_) | Dialog::Look | Dialog::Cmd { .. }) if enter || esc => {
                self.dialog = None;
                Task::none()
            }
            Some(_) if esc => self.update(Message::DialogCancel),
            _ => Task::none(),
        }
    }

    /// Eingabedialog bestätigt: Ordner anlegen oder umbenennen.
    fn submit_input(&mut self) -> Task<Message> {
        let side = self.active;
        let Some(Dialog::Input { kind, text, original }) = self.dialog.take() else { return Task::none() };
        let name = text.trim().to_string();
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            self.dialog = Some(Dialog::Error("Ungültiger Name.".into()));
            return Task::none();
        }
        let dir = self.panel(side).dir.clone();
        let result = match (kind, &original) {
            (OpKind::MkDir, _) => {
                let target = dir.join(&name);
                std::fs::create_dir(&target).map(|_| target)
            }
            (OpKind::Rename, Some(orig)) => {
                let target = orig.with_file_name(&name);
                if target.symlink_metadata().is_ok() && target != *orig {
                    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "Ein Eintrag mit diesem Namen existiert bereits"))
                } else {
                    std::fs::rename(orig, &target).map(|_| target)
                }
            }
            _ => return Task::none(),
        };
        match result {
            Ok(target) => self.reload_both(Some((side, target))),
            Err(e) => {
                self.dialog = Some(Dialog::Error(e.to_string()));
                Task::none()
            }
        }
    }

    /// Startet eine Operation – oder stellt sie in die Warteschlange, wenn schon eine läuft.
    fn start_job(&mut self, title: &'static str, job: ops::Job) -> Task<Message> {
        if self.job.is_some() {
            self.job_queue.push_back((title, job));
            return Task::none();
        }
        self.dialog = Some(Dialog::Progress);
        self.spawn_job(title, job)
    }

    /// Startet den Arbeits-Thread und liefert dessen Meldungen als Nachrichtenstrom.
    fn spawn_job(&mut self, title: &'static str, job: ops::Job) -> Task<Message> {
        let cancel = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        self.job = Some(RunningJob { title, progress: None, cancel: cancel.clone(), pause: pause.clone() });
        Task::stream(iced::stream::channel(64, async move |mut out: iced::futures::channel::mpsc::Sender<Message>| {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            let mut progress_out = out.clone();
            std::thread::spawn(move || {
                let mut last = Instant::now();
                let result = ops::run_with_pause(job, &cancel, &pause, &mut |p| {
                    // Höchstens ~16 Meldungen pro Sekunde, sonst ertrinkt die Oberfläche darin.
                    if last.elapsed() >= Duration::from_millis(60) {
                        last = Instant::now();
                        let _ = progress_out.try_send(Message::JobProgress(p.clone()));
                    }
                });
                let _ = tx.send(result);
            });
            let result = rx.await.unwrap_or_else(|_| Err("Abgebrochen".into()));
            let _ = out.send(Message::JobDone(result)).await;
        }))
    }

    /// Ermittelt die gültigen Zielpaare für die Synchronisation:
    /// - `panel_pair`: die aktuell geöffneten Ordner beider Panels (falls verschieden & nicht verschachtelt),
    /// - `selected_pair`: je ein markierter (sonst per Cursor angewählter) Unterordner links und rechts,
    /// - `use_selected`: `true`, wenn mind. eine Seite gezielt markiert wurde oder nur das Unterordner-Paar gültig ist.
    fn sync_targets(&self) -> (Option<(PathBuf, PathBuf)>, Option<(PathBuf, PathBuf)>, bool) {
        let panel_raw = (self.left.dir.clone(), self.right.dir.clone());
        let panel_pair = sync::validate_roots(&panel_raw.0, &panel_raw.1).ok().map(|()| panel_raw);

        let marked_dir = |p: &Panel| -> Option<PathBuf> {
            if p.marked.len() == 1 {
                p.marked.iter().next().filter(|path| path.is_dir()).cloned()
            } else {
                None
            }
        };
        let cursor_dir = |p: &Panel| -> Option<PathBuf> { p.current().filter(|e| e.is_dir).map(|e| e.path.clone()) };

        let ml = marked_dir(&self.left);
        let mr = marked_dir(&self.right);
        let explicit = ml.is_some() || mr.is_some();
        let selected_pair = match (ml.or_else(|| cursor_dir(&self.left)), mr.or_else(|| cursor_dir(&self.right))) {
            (Some(l), Some(r)) if sync::validate_roots(&l, &r).is_ok() => Some((l, r)),
            _ => None,
        };
        let use_selected = selected_pair.is_some() && (explicit || panel_pair.is_none());
        (panel_pair, selected_pair, use_selected)
    }

    /// Startet einen rekursiven Vergleich für den offenen Sync-Dialog im Hintergrund.
    fn start_sync_scan(&mut self, keep_status: Option<(bool, String)>) -> Task<Message> {
        let Some(Dialog::Sync { left, right, mode, include_hidden, delete_extra, deep, excludes, confirm, phase, .. }) = &mut self.dialog else {
            return Task::none();
        };
        *confirm = false;
        if let SyncPhase::Scanning { cancel, .. } = phase {
            cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let opts = syncprofile::ScanOpts { include_hidden: *include_hidden, deep: *deep, excludes: excludes.clone() };
        syncprofile::speichern(left, right, &syncprofile::Profile { mode: *mode, delete_extra: *delete_extra, hidden: *include_hidden, deep: *deep, excludes: excludes.clone() });
        let (l, r, m, del, c) = (left.clone(), right.clone(), *mode, *delete_extra, cancel.clone());
        *phase = SyncPhase::Scanning { cancel, status: keep_status, snap: Default::default() };
        let counts = Arc::new(sync::ScanCounts::default());
        Task::stream(iced::stream::channel(64, async move |mut out: iced::futures::channel::mpsc::Sender<Message>| {
            let (tx, mut rx) = iced::futures::channel::oneshot::channel();
            let cn = counts.clone();
            std::thread::spawn(move || {
                let _ = tx.send(sync::scan_with_counts(&l, &r, m, &opts, del, &c, &cn));
            });
            // Zähler regelmäßig an die Oberfläche melden, bis der Scan fertig ist.
            let res = loop {
                match rx.try_recv() {
                    Ok(Some(res)) => break res,
                    Ok(None) => {}
                    Err(_) => break Err("Abgebrochen".into()),
                }
                let _ = out.try_send(Message::SyncScanProgress(counts.snapshot()));
                std::thread::sleep(Duration::from_millis(100));
            };
            let _ = out.send(Message::SyncScanDone(res)).await;
        }))
    }

    /// Bestimmt, ob eine Nachricht ein aktuell aufgeklapptes Menü schließen soll.
    /// Passive / Hintergrund-Nachrichten (insb. `Scrolled` beim Layout/Redraw) lassen es offen.
    fn closes_menu(msg: &Message) -> bool {
        !matches!(
            msg,
            Message::ToggleMenu(_)
                | Message::Scrolled(..)
                | Message::Tick
                | Message::MountsCheck
                | Message::JobProgress(_)
                | Message::JobDone(_)
                | Message::CmdDone(_)
                | Message::SearchDone(..)
                | Message::NetDone(_)
                | Message::NetUnmounted(_)
                | Message::DriveEjected(_)
                | Message::SyncScanDone(_)
                | Message::SyncProgress(_)
                | Message::SyncScanProgress(..)
                | Message::SyncDone(_)
        )
    }

    /// Öffnet oder schließt das Laufwerks-Popup für `side` und liest die Laufwerke frisch ein.
    fn toggle_drives(&mut self, side: Side) {
        if self.drive_popup.as_ref().is_some_and(|p| p.side == side) {
            self.drive_popup = None;
            return;
        }
        self.menu = None;
        self.active = side;
        self.drives = drives::list();
        let dir = &self.panel(side).dir;
        let selected = drives::active_for(&self.drives, dir)
            .and_then(|active| self.drives.iter().position(|d| d.path == active.path))
            .unwrap_or(0);
        self.drive_popup = Some(DrivePopup { side, selected, status: None });
    }

    /// Tastaturbedienung im offenen Laufwerks-Popup (Pfeile, Enter, 1–9, Alt+F1/F2, Esc).
    fn drive_popup_key(&mut self, key: &Key, mods: Modifiers) -> Task<Message> {
        let Some(popup) = &mut self.drive_popup else { return Task::none() };
        let side = popup.side;
        match key.as_ref() {
            Key::Named(Named::Escape) => {
                self.drive_popup = None;
                Task::none()
            }
            Key::Named(Named::F1) if mods.alt() => {
                self.toggle_drives(Side::Left);
                Task::none()
            }
            Key::Named(Named::F2) if mods.alt() => {
                self.toggle_drives(Side::Right);
                Task::none()
            }
            Key::Named(Named::ArrowDown) => {
                if !self.drives.is_empty() {
                    popup.selected = (popup.selected + 1) % self.drives.len();
                }
                Task::none()
            }
            Key::Named(Named::ArrowUp) => {
                if !self.drives.is_empty() {
                    popup.selected = (popup.selected + self.drives.len() - 1) % self.drives.len();
                }
                Task::none()
            }
            Key::Named(Named::Home) => {
                popup.selected = 0;
                Task::none()
            }
            Key::Named(Named::End) => {
                popup.selected = self.drives.len().saturating_sub(1);
                Task::none()
            }
            Key::Named(Named::Enter) => {
                let target = self.drives.get(popup.selected).map(|d| d.path.clone());
                self.drive_popup = None;
                match target {
                    Some(path) => self.navigate(side, path, None),
                    None => Task::none(),
                }
            }
            Key::Character(c) if !mods.control() && !mods.alt() && !mods.logo() => {
                if let Some(d) = c.chars().next().filter(|ch| c.len() == 1 && ('1'..='9').contains(ch)) {
                    let idx = (d as u8 - b'1') as usize;
                    if let Some(path) = self.drives.get(idx).map(|dr| dr.path.clone()) {
                        self.drive_popup = None;
                        return self.navigate(side, path, None);
                    }
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Verarbeitet alle Nachrichten.
    fn update(&mut self, msg: Message) -> Task<Message> {
        let side = self.active;
        let menu_was_open = self.menu.is_some();
        if Self::closes_menu(&msg) {
            self.menu = None;
        }
        match msg {
            Message::Key(key, mods) => {
                // Ein offener Dialog bekommt alle Tasten.
                if self.dialog.is_some() {
                    return self.dialog_key(&key);
                }
                // Offenes Laufwerks-Popup bekommt die Tastatur (Pfeile, Enter, 1–9, Esc, Alt+F1/F2).
                if self.drive_popup.is_some() {
                    return self.drive_popup_key(&key, mods);
                }
                // War das Menü offen, schließt Escape nur das Menü (ohne Markierungen zu löschen).
                if menu_was_open && matches!(key.as_ref(), Key::Named(Named::Escape)) {
                    return Task::none();
                }
                // Befehlszeile hat den Fokus: nur Escape (Fokus abgeben) und Tab gehören uns.
                if self.cmd_focus {
                    return match key.as_ref() {
                        Key::Named(Named::Escape) | Key::Named(Named::Tab) => {
                            self.cmd_focus = false;
                            if matches!(key.as_ref(), Key::Named(Named::Escape)) {
                                self.cmd.clear();
                            }
                            iced::widget::operation::focus(iced::widget::Id::new("kein-fokus"))
                        }
                        _ => Task::none(),
                    };
                }
                // Im Textmodus der Adresszeile gilt nur Escape; alles andere gehört dem Textfeld.
                if self.panel(side).editing.is_some() {
                    if matches!(key.as_ref(), Key::Named(Named::Escape)) {
                        self.panel_mut(side).editing = None;
                    }
                    return Task::none();
                }
                let page = (self.panel(side).view_h / self.row_h).floor().max(2.0) as isize - 1;
                let cur = self.panel(side).cursor as isize;
                match key.as_ref() {
                    Key::Named(Named::ArrowDown) if mods.alt() => self.update(Message::OpenHistory),
                    Key::Named(Named::ArrowDown) => self.set_cursor(side, cur + 1),
                    Key::Named(Named::ArrowUp) if mods.alt() => self.go_up(side),
                    Key::Named(Named::ArrowUp) => self.set_cursor(side, cur - 1),
                    Key::Named(Named::PageDown) => self.set_cursor(side, cur + page),
                    Key::Named(Named::PageUp) => self.set_cursor(side, cur - page),
                    Key::Named(Named::Home) => self.set_cursor(side, 0),
                    Key::Named(Named::End) => self.set_cursor(side, isize::MAX / 2),
                    Key::Named(Named::ArrowLeft) if mods.alt() => self.update(Message::Back),
                    Key::Named(Named::ArrowRight) if mods.alt() => self.update(Message::Forward),
                    // Mit Shift zuerst prüfen: je nach Tastatur kommt das Zeichen klein oder groß an.
                    Key::Character("k" | "K") if mods.control() && mods.shift() => self.update(Message::OpenDiff),
                    Key::Character("k") if mods.control() => self.update(Message::CompareDirs),
                    Key::Character("n") if mods.control() => self.update(Message::OpenNetwork),
                    Key::Character("b") if mods.control() => self.update(Message::OpenFavs),
                    Key::Character("B") if mods.control() => self.update(Message::FavAdd),
                    Key::Named(Named::F1) if mods.alt() => self.update(Message::ToggleDrives(Side::Left)),
                    Key::Named(Named::F2) if mods.alt() => self.update(Message::ToggleDrives(Side::Right)),
                    Key::Named(Named::F1) => self.update(Message::OpenHelp),
                    // F10 öffnet die Menüleiste (wie im klassischen Commander).
                    Key::Named(Named::F10) => self.update(Message::ToggleMenu(0)),
                    Key::Named(Named::F3) => self.begin_op(OpKind::View),
                    Key::Named(Named::F4) => self.edit_current(),
                    Key::Named(Named::F5) if mods.alt() => self.update(Message::OpenPack),
                    Key::Named(Named::F9) if mods.alt() => self.update(Message::Unpack),
                    Key::Named(Named::F5) => self.begin_op(OpKind::Copy),
                    Key::Named(Named::F6) if mods.alt() => self.update(Message::OpenConvert),
                    Key::Character("t" | "T") if mods.alt() && !mods.control() => self.update(Message::OpenTerminal),
                    Key::Named(Named::F6) if mods.shift() => self.begin_op(OpKind::Rename),
                    Key::Named(Named::F6) => self.begin_op(OpKind::Move),
                    Key::Named(Named::F2) => self.begin_op(OpKind::Rename),
                    Key::Named(Named::F7) if mods.alt() => self.update(Message::OpenSearch),
                    Key::Named(Named::F7) => self.begin_op(OpKind::MkDir),
                    Key::Named(Named::Delete) if mods.control() && mods.shift() => self.update(Message::OpenTrash),
                    Key::Named(Named::F8) | Key::Named(Named::Delete) => self.begin_op(OpKind::Delete),
                    Key::Named(Named::Enter) if mods.alt() => self.update(Message::OpenPerms),
                    Key::Named(Named::Enter) if self.panel(side).entries.is_empty() => self.go_up(side),
                    Key::Named(Named::Enter) => self.open(side, cur as usize),
                    Key::Named(Named::Backspace) => self.go_up(side),
                    Key::Named(Named::Tab) if mods.control() => self.update(Message::NextTab),
                    Key::Named(Named::Tab) => {
                        self.active = side.other();
                        Task::none()
                    }
                    Key::Named(Named::Space) | Key::Named(Named::Insert) => self.toggle_mark(side),
                    Key::Named(Named::Escape) => {
                        self.panel_mut(side).marked.clear();
                        Task::none()
                    }
                    Key::Character("a") if mods.control() => self.update(Message::SelectAll),
                    Key::Character("l") if mods.control() => {
                        let p = self.panel_mut(side);
                        p.editing = Some(p.dir.to_string_lossy().into_owned());
                        iced::widget::operation::focus(iced::widget::Id::new("pathfield"))
                    }
                    Key::Character("h") if mods.control() => self.update(Message::ToggleHidden),
                    Key::Character("T") if mods.control() => self.update(Message::ToggleTheme),
                    Key::Character("t") if mods.control() => self.update(Message::NewTab(side)),
                    Key::Character("w") if mods.control() => self.update(Message::CloseTab(side)),
                    Key::Character("d") if mods.control() => self.update(Message::OpenLook),
                    Key::Character("m") if mods.control() => self.update(Message::OpenMulti),
                    Key::Character("o") if mods.alt() => self.update(Message::Mirror),
                    Key::Character("s" | "S") if mods.alt() => self.update(Message::OpenSync),
                    // Jede druckbare Taste ohne Strg/Alt startet die Befehlszeile (wie im SpeedCommander).
                    Key::Character(c) if !mods.control() && !mods.alt() && !mods.logo() => {
                        self.cmd.push_str(c);
                        self.cmd_focus = true;
                        iced::widget::operation::focus(iced::widget::Id::new("cmdfield"))
                    }
                    _ => Task::none(),
                }
            }
            Message::Click(s, idx, ctrl) => {
                self.active = s;
                let p = self.panel_mut(s);
                if idx < p.entries.len() {
                    p.cursor = idx;
                    if ctrl {
                        let path = p.entries[idx].path.clone();
                        if !p.marked.remove(&path) {
                            p.marked.insert(path);
                        }
                    }
                }
                Task::none()
            }
            Message::Open(s, idx) => {
                self.active = s;
                if self.panel(s).entries.is_empty() {
                    return self.go_up(s);
                }
                self.open(s, idx)
            }
            Message::Focus(s) => {
                self.active = s;
                Task::none()
            }
            Message::Sort(s, col) => {
                self.active = s;
                let hidden = self.show_hidden;
                let p = self.panel_mut(s);
                if p.sort == col {
                    p.ascending = !p.ascending;
                } else {
                    p.sort = col;
                    p.ascending = true;
                }
                let keep = p.current().map(|e| e.path.clone());
                p.load(hidden, keep.as_ref());
                self.ensure_visible(s)
            }
            Message::Goto(s, path) => {
                self.active = s;
                self.navigate(s, path, None)
            }
            Message::EditPath(s) => {
                self.active = s;
                let p = self.panel_mut(s);
                p.editing = Some(p.dir.to_string_lossy().into_owned());
                iced::widget::operation::focus(iced::widget::Id::new("pathfield"))
            }
            Message::PathInput(s, text) => {
                self.panel_mut(s).editing = Some(text);
                Task::none()
            }
            Message::PathSubmit(s) => {
                let input = self.panel(s).editing.clone().unwrap_or_default();
                let home = std::env::var("HOME").unwrap_or_default();
                let expanded = if let Some(rest) = input.trim().strip_prefix('~') { format!("{home}{rest}") } else { input.trim().to_string() };
                let target = PathBuf::from(expanded);
                if target.is_dir() {
                    self.navigate(s, target, None)
                } else {
                    // Ungültig: Textmodus verlassen, Ordner bleibt.
                    self.panel_mut(s).editing = None;
                    Task::none()
                }
            }
            Message::Up => self.go_up(side),
            Message::Home => {
                let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
                self.navigate(side, home, None)
            }
            Message::Refresh => {
                let dir = self.panel(side).dir.clone();
                let keep = self.panel(side).current().map(|e| e.path.clone());
                self.navigate(side, dir, keep)
            }
            Message::Mirror => {
                let dir = self.panel(side).dir.clone();
                self.navigate(side.other(), dir, None)
            }
            Message::Swap => {
                let a = self.left.dir.clone();
                let b = self.right.dir.clone();
                Task::batch([self.navigate(Side::Left, b, None), self.navigate(Side::Right, a, None)])
            }
            Message::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                Task::batch([self.navigate(Side::Left, self.left.dir.clone(), None), self.navigate(Side::Right, self.right.dir.clone(), None)])
            }
            Message::ToggleTheme => {
                self.einst.modus = if self.design.helligkeit.ist_dunkel() { Modus::Hell } else { Modus::Dunkel };
                self.rebuild();
                Task::none()
            }
            Message::CmdInput(s) => {
                self.cmd = s;
                Task::none()
            }
            Message::CmdSubmit => self.run_command(),
            Message::Edit => {
                // Kam F4 aus dem Betrachter, schließt sich dieser.
                if matches!(self.dialog, Some(Dialog::View { .. })) {
                    self.dialog = None;
                }
                self.edit_current()
            }
            Message::MultiField(f, text) => {
                if let Some(Dialog::Multi { set, .. }) = &mut self.dialog {
                    match f {
                        MultiField::Mask => set.mask = text,
                        MultiField::Find => set.find = text,
                        MultiField::Replace => set.replace = text,
                        MultiField::Start => set.start = text,
                        MultiField::Digits => set.digits = text,
                    }
                }
                Task::none()
            }
            Message::MultiCase(c) => {
                if let Some(Dialog::Multi { set, .. }) = &mut self.dialog {
                    set.case = c;
                }
                Task::none()
            }
            Message::MultiApply => {
                let Some(Dialog::Multi { items, set }) = &self.dialog else { return Task::none() };
                let names: Vec<String> = items.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
                let new = multirename::preview(&names, set);
                if multirename::check(items, &new).iter().any(|c| c.is_some()) {
                    // Die Vorschau zeigt die Probleme schon in Rot; hier nur nicht ausführen.
                    return Task::none();
                }
                let items = items.clone();
                self.dialog = None;
                if let Err(e) = multirename::apply(&items, &new) {
                    self.dialog = Some(Dialog::Error(format!("Umbenennen fehlgeschlagen: {e}")));
                }
                self.marked_clear_all();
                self.reload_both(None)
            }
            Message::OpenMulti => {
                let items = self.selection(side);
                if items.is_empty() {
                    return Task::none();
                }
                self.dialog = Some(Dialog::Multi { items, set: multirename::Settings::default() });
                iced::widget::operation::focus(iced::widget::Id::new("multimask"))
            }
            Message::ToggleMenu(i) => {
                self.drive_popup = None;
                self.menu = if self.menu == Some(i) { None } else { Some(i) };
                Task::none()
            }
            Message::ToggleDrives(s) => {
                self.toggle_drives(s);
                Task::none()
            }
            Message::CloseDrives => {
                self.drive_popup = None;
                Task::none()
            }
            Message::RefreshDrives => {
                self.drives = drives::list();
                if let Some(p) = &mut self.drive_popup {
                    p.selected = p.selected.min(self.drives.len().saturating_sub(1));
                    p.status = None;
                }
                Task::none()
            }
            Message::SelectDrive(s, path) => {
                self.drive_popup = None;
                self.active = s;
                self.navigate(s, path, None)
            }
            Message::EjectDrive(idx) => {
                let Some(drive) = self.drives.get(idx).cloned() else { return Task::none() };
                if let Some(p) = &mut self.drive_popup {
                    p.status = Some((true, format!("Hänge „{}“ aus …", drive.label)));
                }
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let res = drives::eject(&drive).map(|()| (drive.path, drive.label));
                    let _ = tx.send(res);
                });
                Task::perform(async move { rx.await.unwrap_or_else(|_| Err("Abgebrochen.".into())) }, Message::DriveEjected)
            }
            Message::DriveEjected(res) => {
                self.drives = drives::list();
                match res {
                    Ok((ejected_path, label)) => {
                        if let Some(p) = &mut self.drive_popup {
                            p.selected = p.selected.min(self.drives.len().saturating_sub(1));
                            p.status = Some((true, format!("„{label}“ sicher ausgehängt.")));
                        }
                        // Stand ein Panel im ausgeworfenen Laufwerk, sicher ins Heimverzeichnis wechseln.
                        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
                        let mut tasks = Vec::new();
                        for s in [Side::Left, Side::Right] {
                            if self.panel(s).dir.starts_with(&ejected_path) {
                                tasks.push(self.navigate(s, home.clone(), None));
                            }
                        }
                        Task::batch(tasks)
                    }
                    Err(_) if self.require(&["udisksctl"], "Zum sicheren Auswerfen fehlt udisksctl.") => Task::none(),
                    Err(e) => {
                        if let Some(p) = &mut self.drive_popup {
                            p.status = Some((false, format!("Aushängen fehlgeschlagen: {e}")));
                        } else {
                            self.dialog = Some(Dialog::Error(format!("Aushängen fehlgeschlagen: {e}")));
                        }
                        Task::none()
                    }
                }
            }
            Message::SelectAll => {
                let p = self.panel_mut(side);
                p.marked = p.entries.iter().map(|e| e.path.clone()).collect();
                Task::none()
            }
            Message::ClearMarks => {
                self.panel_mut(side).marked.clear();
                Task::none()
            }
            Message::InvertMarks => {
                let p = self.panel_mut(side);
                let all: Vec<PathBuf> = p.entries.iter().map(|e| e.path.clone()).collect();
                for path in all {
                    if !p.marked.remove(&path) {
                        p.marked.insert(path);
                    }
                }
                Task::none()
            }
            Message::CopyPath => match self.panel(side).current() {
                Some(e) => iced::clipboard::write(e.path.to_string_lossy().into_owned()),
                None => Task::none(),
            },
            Message::CopyName => match self.panel(side).current() {
                Some(e) => iced::clipboard::write(e.name.clone()),
                None => Task::none(),
            },
            Message::ViewSetMode(m) => {
                if let Some(Dialog::View { mode, md, top, .. }) = &mut self.dialog
                    && md.is_some()
                {
                    *mode = m;
                    *top = 0;
                }
                Task::none()
            }
            Message::ViewLink(url) => {
                // Nur Web- und Mail-Links öffnen; alles andere (file:, Skripte …) bleibt bewusst zu.
                let ok = ["http://", "https://", "mailto:"].iter().any(|p| url.starts_with(p));
                if ok && !self.require(&["xdg-open"], "Zum Öffnen von Links fehlt xdg-open.") {
                    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
                }
                Task::none()
            }
            Message::ViewMove(delta) => {
                if let Some(Dialog::View { content, top, .. }) = &mut self.dialog {
                    let total = match content {
                        viewer::Content::Text(t, _) | viewer::Content::Hex(t, _) => t.lines().count(),
                        _ => 0,
                    };
                    let max_top = total.saturating_sub(VIEW_LINES) as isize;
                    *top = (*top as isize).saturating_add(delta).clamp(0, max_top) as usize;
                }
                Task::none()
            }
            Message::OpenExternal(path) => {
                self.dialog = None;
                let _ = std::process::Command::new("xdg-open").arg(path).spawn();
                Task::none()
            }
            Message::OpenTerminal => {
                let dir = self.panel(side).dir.clone();
                if self.require(&["Terminal-Emulator"], "Zum Öffnen eines Terminals fehlt ein Terminal-Emulator.") {
                    return Task::none();
                }
                let Some(term) = deps::find_terminal() else { return Task::none() };
                // Der Emulator erbt den Arbeitsordner und startet dort seine Shell.
                if let Err(e) = std::process::Command::new(&term).current_dir(&dir).stdin(std::process::Stdio::null()).spawn() {
                    self.dialog = Some(Dialog::Error(format!("{} ließ sich nicht starten: {e}", term.display())));
                }
                Task::none()
            }
            Message::OpenRequirements => {
                let distro = deps::Distro::detect();
                self.dialog = Some(Dialog::Requirements { distro, results: deps::check_all(distro), focus: Vec::new(), reason: None, expanded: Vec::new() });
                Task::none()
            }
            Message::CopyText(txt) => iced::clipboard::write(txt),
            Message::ReqToggle(name) => {
                if let Some(Dialog::Requirements { expanded, .. }) = &mut self.dialog {
                    match expanded.iter().position(|n| *n == name) {
                        Some(i) => {
                            expanded.remove(i);
                        }
                        None => expanded.push(name),
                    }
                }
                Task::none()
            }
            Message::OpenConvert => {
                if self.require(&["ffmpeg"], "Zum Konvertieren fehlt ffmpeg.") {
                    return Task::none();
                }
                let sel = self.selection(side);
                let mut all = Vec::new();
                let mut ignored = 0;
                for f in sel {
                    match (f.is_file(), convert::Category::of(&f)) {
                        (true, Some(_)) => {
                            let size = f.metadata().map(|m| m.len()).unwrap_or(0);
                            all.push((f, size));
                        }
                        _ => ignored += 1,
                    }
                }
                // Vorauswahl: die Kategorie mit den meisten Dateien.
                let count = |c| all.iter().filter(|(f, _)| convert::Category::of(f) == Some(c)).count();
                let Some(cat) = convert::Category::ALLE.into_iter().filter(|c| count(*c) > 0).max_by_key(|c| count(*c)) else {
                    self.dialog = Some(Dialog::Error("In der Auswahl sind keine konvertierbaren Dateien (Audio, Bild oder Video).".into()));
                    return Task::none();
                };
                let dest = self.panel(side.other()).dir.display().to_string();
                let codec = all.iter().find(|(f, _)| convert::Category::of(f) == Some(cat)).and_then(|(f, _)| convert::probe_codec(f, cat));
                self.dialog = Some(Dialog::Convert {
                    format: convert::formats_of(cat)[0],
                    all,
                    ignored,
                    cat,
                    level: 0,
                    same_dir: true,
                    dest,
                    delete: false,
                    codec,
                    ffmpeg: convert::have_ffmpeg(),
                });
                Task::none()
            }
            Message::ConvCat(c) => {
                if let Some(Dialog::Convert { all, cat, format, codec, .. }) = &mut self.dialog {
                    *cat = c;
                    *format = convert::formats_of(c)[0];
                    *codec = all.iter().find(|(f, _)| convert::Category::of(f) == Some(c)).and_then(|(f, _)| convert::probe_codec(f, c));
                }
                Task::none()
            }
            Message::ConvFormat(i) => {
                if let Some(Dialog::Convert { format, .. }) = &mut self.dialog {
                    *format = i;
                }
                Task::none()
            }
            Message::ConvLevel(l) => {
                if let Some(Dialog::Convert { level, .. }) = &mut self.dialog {
                    *level = l;
                }
                Task::none()
            }
            Message::ConvSameDir(b) => {
                if let Some(Dialog::Convert { same_dir, .. }) = &mut self.dialog {
                    *same_dir = b;
                }
                Task::none()
            }
            Message::ConvDest(txt) => {
                if let Some(Dialog::Convert { dest, same_dir, .. }) = &mut self.dialog {
                    *dest = txt;
                    *same_dir = false;
                }
                Task::none()
            }
            Message::ConvDelete(b) => {
                if let Some(Dialog::Convert { delete, .. }) = &mut self.dialog {
                    *delete = b;
                }
                Task::none()
            }
            Message::ConvApply => {
                let Some(Dialog::Convert { all, cat, format, level, same_dir, dest, delete, ffmpeg, .. }) = self.dialog.take() else { return Task::none() };
                if !ffmpeg {
                    self.dialog = Some(Dialog::Error("ffmpeg wurde nicht gefunden. Bitte installieren (z. B. „sudo apt install ffmpeg“).".into()));
                    return Task::none();
                }
                let items: Vec<PathBuf> = all.into_iter().map(|(f, _)| f).filter(|f| convert::Category::of(f) == Some(cat)).collect();
                let dest_dir = if same_dir { None } else { Some(PathBuf::from(dest.trim())) };
                if dest_dir.as_ref().is_some_and(|d| d.as_os_str().is_empty() || !d.is_absolute()) {
                    self.dialog = Some(Dialog::Error("Bitte einen absoluten Zielordner angeben (z. B. /home/…/Musik).".into()));
                    return Task::none();
                }
                let job = convert::ConvertJob { items, format, level, dest: dest_dir, delete_original: delete };
                self.start_job("Konvertieren", ops::Job::Convert(job))
            }
            Message::OpenPack => {
                let items = self.selection(side);
                if items.is_empty() {
                    return Task::none();
                }
                let dest = self.panel(side.other()).dir.clone();
                self.dialog = Some(Dialog::Pack { name: archive::default_name(&items), items, format: archive::Format::Zip, dest });
                iced::widget::operation::focus(iced::widget::Id::new("packname"))
            }
            Message::PackName(s) => {
                if let Some(Dialog::Pack { name, .. }) = &mut self.dialog {
                    *name = s;
                }
                Task::none()
            }
            Message::PackFormat(f) => {
                if let Some(Dialog::Pack { format, .. }) = &mut self.dialog {
                    *format = f;
                }
                Task::none()
            }
            Message::PackApply => {
                let Some(Dialog::Pack { items, name, format, dest }) = self.dialog.take() else { return Task::none() };
                let name = name.trim().to_string();
                // Pfadtrenner im Namen würden aus dem Zielordner ausbrechen.
                if name.is_empty() || name.contains('/') {
                    self.dialog = Some(Dialog::Error("Bitte einen Archivnamen ohne „/“ eingeben.".into()));
                    return Task::none();
                }
                let file = dest.join(format!("{name}{}", format.ext()));
                self.dialog = Some(Dialog::Cmd { cmd: format!("Packen: {}", file.display()), out: None });
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let text = match archive::pack(&items, &file, format) {
                        Ok(n) => format!("Fertig: {n} Einträge gepackt.\n{}", file.display()),
                        Err(e) => format!("Packen fehlgeschlagen: {e}"),
                    };
                    let _ = tx.send(text);
                });
                Task::perform(async move { rx.await.unwrap_or_default() }, Message::CmdDone)
            }
            Message::Unpack => {
                let Some(e) = self.panel(side).current() else { return Task::none() };
                if !archive::is_archive(&e.path) {
                    self.dialog = Some(Dialog::Error("Das ist kein Archiv (unterstützt: .zip, .tar.gz, .tgz, .tar).".into()));
                    return Task::none();
                }
                let (src, dest) = (e.path.clone(), self.panel(side.other()).dir.clone());
                self.dialog = Some(Dialog::Cmd { cmd: format!("Entpacken: {}", src.display()), out: None });
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let text = match archive::unpack(&src, &dest) {
                        Ok((target, n)) => format!("Fertig: {n} Einträge entpackt nach\n{}", target.display()),
                        Err(e) => format!("Entpacken fehlgeschlagen: {e}"),
                    };
                    let _ = tx.send(text);
                });
                Task::perform(async move { rx.await.unwrap_or_default() }, Message::CmdDone)
            }
            Message::OpenDiff => {
                // Zwei markierte Dateien im aktiven Panel – sonst Cursor links gegen Cursor rechts.
                let sel = self.selection(side);
                let pair = if sel.len() == 2 {
                    Some((sel[0].clone(), sel[1].clone()))
                } else {
                    match (self.left.current(), self.right.current()) {
                        (Some(l), Some(r)) => Some((l.path.clone(), r.path.clone())),
                        _ => None,
                    }
                };
                let Some((l, r)) = pair else { return Task::none() };
                self.dialog = Some(match diff::compare_files(&l, &r) {
                    Ok(d) => Dialog::Diff { left: l, right: r, diff: d, top: 0 },
                    Err(e) => Dialog::Error(e),
                });
                Task::none()
            }
            Message::DiffMove(delta) => {
                if let Some(Dialog::Diff { diff, top, .. }) = &mut self.dialog {
                    let max_top = diff.rows.len().saturating_sub(VIEW_LINES) as isize;
                    *top = (*top as isize).saturating_add(delta).clamp(0, max_top) as usize;
                }
                Task::none()
            }
            Message::DiffJump(forward) => {
                if let Some(Dialog::Diff { diff, top, .. }) = &mut self.dialog {
                    // „Aktuell“ ist die Zeile 2 unter dem oberen Rand, damit der Sprung nicht auf der Stelle tritt.
                    let cur = *top + 1;
                    let next = if forward { diff.starts.iter().copied().find(|&s| s > cur) } else { diff.starts.iter().rev().copied().find(|&s| s + 1 < cur) };
                    if let Some(s) = next {
                        let max_top = diff.rows.len().saturating_sub(VIEW_LINES);
                        *top = s.saturating_sub(1).min(max_top);
                    }
                }
                Task::none()
            }
            Message::OpenNetwork => {
                if self.require(&["gio", "GVfs-Backends"], "Für Netzlaufwerke fehlen GIO bzw. die GVfs-Backends.") {
                    return Task::none();
                }
                self.drive_popup = None;
                self.dialog = Some(Dialog::Network { proto: netmount::Proto::Sftp, host: String::new(), user: String::new(), password: String::new(), path: String::new(), status: None, busy: false, mounts: netmount::list() });
                Task::none()
            }
            Message::NetProto(p) => {
                if let Some(Dialog::Network { proto, .. }) = &mut self.dialog {
                    *proto = p;
                }
                Task::none()
            }
            Message::NetField(which, s) => {
                if let Some(Dialog::Network { host, user, password, path, .. }) = &mut self.dialog {
                    match which {
                        0 => *host = s,
                        1 => *user = s,
                        2 => *password = s,
                        _ => *path = s,
                    }
                }
                Task::none()
            }
            Message::NetConnect => {
                let Some(Dialog::Network { proto, host, user, password, path, status, busy, .. }) = &mut self.dialog else { return Task::none() };
                if *busy {
                    return Task::none();
                }
                if host.trim().is_empty() {
                    *status = Some((false, "Bitte einen Server eintragen.".into()));
                    return Task::none();
                }
                let url = netmount::build_url(*proto, host, user, path);
                let (u, pw) = (user.trim().to_string(), password.clone());
                *busy = true;
                *status = Some((true, format!("Verbinde mit {url} …")));
                // Der Verbindungsaufbau kann dauern: im eigenen Thread, die Oberfläche bleibt bedienbar.
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(netmount::mount(&url, &u, &pw));
                });
                Task::perform(async move { rx.await.unwrap_or_else(|_| Err("Verbindung abgebrochen.".into())) }, Message::NetDone)
            }
            Message::NetDone(res) => {
                let Some(Dialog::Network { status, busy, mounts, .. }) = &mut self.dialog else { return Task::none() };
                *busy = false;
                *mounts = netmount::list();
                self.drives = drives::list();
                match res {
                    Ok(path) => {
                        // Erfolg: Dialog zu und das aktive Panel zeigt gleich das neue Laufwerk.
                        self.dialog = None;
                        self.navigate(side, path, None)
                    }
                    Err(e) => {
                        *status = Some((false, e));
                        Task::none()
                    }
                }
            }
            Message::NetSave => {
                let Some(Dialog::Network { proto, host, user, path, status, .. }) = &mut self.dialog else { return Task::none() };
                if host.trim().is_empty() {
                    *status = Some((false, "Bitte einen Server eintragen.".into()));
                    return Task::none();
                }
                let s = netfav::Saved { proto: *proto, host: host.trim().into(), user: user.trim().into(), path: path.trim().into() };
                *status = Some((true, format!("Gemerkt: {} (ohne Passwort)", s.label())));
                if !self.net_saved.contains(&s) {
                    self.net_saved.push(s);
                    netfav::speichern(&self.net_saved);
                }
                Task::none()
            }
            Message::NetSavedGo(i) => {
                let Some(s) = self.net_saved.get(i).cloned() else { return Task::none() };
                if let Some(Dialog::Network { proto, host, user, password, path, .. }) = &mut self.dialog {
                    *proto = s.proto;
                    *host = s.host;
                    *user = s.user;
                    *path = s.path;
                    password.clear();
                }
                self.update(Message::NetConnect)
            }
            Message::NetSavedBar(i) => {
                if self.require(&["gio", "GVfs-Backends"], "Für Netzlaufwerke fehlen GIO bzw. die GVfs-Backends.") {
                    return Task::none();
                }
                self.dialog = Some(Dialog::Network { proto: netmount::Proto::Sftp, host: String::new(), user: String::new(), password: String::new(), path: String::new(), status: None, busy: false, mounts: netmount::list() });
                self.update(Message::NetSavedGo(i))
            }
            Message::MountsCheck => {
                let sig = drives::signature();
                if sig == self.mounts_sig {
                    return Task::none();
                }
                self.mounts_sig = sig;
                self.drives = drives::list();
                if let Some(pop) = &mut self.drive_popup {
                    pop.selected = pop.selected.min(self.drives.len().saturating_sub(1));
                }
                // Ein Panel, dessen Ordner verschwunden ist (Stick abgezogen), wechselt ins Heimverzeichnis.
                let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
                let mut tasks = Vec::new();
                for sd in [Side::Left, Side::Right] {
                    if !self.panel(sd).dir.exists() {
                        tasks.push(self.navigate(sd, home.clone(), None));
                    }
                }
                Task::batch(tasks)
            }
            Message::NetSavedRemove(i) => {
                if i < self.net_saved.len() {
                    self.net_saved.remove(i);
                    netfav::speichern(&self.net_saved);
                }
                Task::none()
            }
            Message::NetUnmount(path) => {
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(netmount::unmount(&path));
                });
                Task::perform(async move { rx.await.unwrap_or_else(|_| Err("abgebrochen".into())) }, Message::NetUnmounted)
            }
            Message::NetUnmounted(res) => {
                self.drives = drives::list();
                if let Some(Dialog::Network { status, mounts, .. }) = &mut self.dialog {
                    *mounts = netmount::list();
                    *status = Some(match res {
                        Ok(()) => (true, "Getrennt.".into()),
                        Err(e) => (false, format!("Trennen fehlgeschlagen: {e}")),
                    });
                }
                Task::none()
            }
            Message::NetGo(path) => {
                self.dialog = None;
                self.navigate(side, path, None)
            }
            Message::OpenPerms => {
                let items = self.selection(side);
                let Some(first) = items.first() else { return Task::none() };
                let (Some(mode), Some((owner, group))) = (perms::mode_of(first), perms::owner_names(first)) else { return Task::none() };
                let has_dir = items.iter().any(|p| p.is_dir());
                self.dialog = Some(Dialog::Perms { items, mode, orig_mode: mode, owner: owner.clone(), group: group.clone(), orig_owner: owner, orig_group: group, recursive: false, has_dir });
                Task::none()
            }
            Message::PermBit(bit) => {
                if let Some(Dialog::Perms { mode, .. }) = &mut self.dialog {
                    *mode ^= bit;
                }
                Task::none()
            }
            Message::PermOwner(s) => {
                if let Some(Dialog::Perms { owner, .. }) = &mut self.dialog {
                    *owner = s;
                }
                Task::none()
            }
            Message::PermGroup(s) => {
                if let Some(Dialog::Perms { group, .. }) = &mut self.dialog {
                    *group = s;
                }
                Task::none()
            }
            Message::PermRecursive(b) => {
                if let Some(Dialog::Perms { recursive, .. }) = &mut self.dialog {
                    *recursive = b;
                }
                Task::none()
            }
            Message::PermApply => {
                let Some(Dialog::Perms { items, mode, orig_mode, owner, group, orig_owner, orig_group, recursive, .. }) = &self.dialog else { return Task::none() };
                // Nur ändern, was der Benutzer angefasst hat – sonst würden bei mehreren Dateien
                // unterschiedliche Rechte ungewollt vereinheitlicht.
                let change = perms::Change {
                    mode: (mode != orig_mode).then_some(*mode),
                    owner: (owner.trim() != orig_owner).then(|| owner.trim().to_string()),
                    group: (group.trim() != orig_group).then(|| group.trim().to_string()),
                    recursive: *recursive,
                };
                let items = items.clone();
                self.dialog = None;
                if (change.mode.is_some() || change.owner.is_some() || change.group.is_some())
                    && let Err(e) = perms::apply(&items, &change)
                {
                    self.dialog = Some(Dialog::Error(format!("Rechte ändern fehlgeschlagen: {e}")));
                }
                self.reload_both(None)
            }
            Message::CompareDirs => {
                let (ml, mr) = compare::diff(&self.left.entries, &self.right.entries);
                self.left.marked = self.left.entries.iter().filter(|e| ml.contains(&e.name)).map(|e| e.path.clone()).collect();
                self.right.marked = self.right.entries.iter().filter(|e| mr.contains(&e.name)).map(|e| e.path.clone()).collect();
                Task::none()
            }
            Message::OpenSync => {
                self.drive_popup = None;
                let (panel_pair, selected_pair, use_selected) = self.sync_targets();
                let active_pair = if use_selected { selected_pair.clone() } else { panel_pair.clone() };
                let Some((left, right)) = active_pair else {
                    let err = sync::validate_roots(&self.left.dir, &self.right.dir)
                        .err()
                        .unwrap_or_else(|| "Synchronisation für diese Ordner nicht möglich.".into());
                    self.dialog = Some(Dialog::Error(err));
                    return Task::none();
                };
                // Einstellungen dieses Ordnerpaars (Modus, Löschen, Ausschlüsse …) aus der letzten Benutzung.
                let prof = syncprofile::laden(&left, &right);
                self.dialog = Some(Dialog::Sync {
                    left,
                    right,
                    panel_pair,
                    selected_pair,
                    use_selected,
                    mode: prof.mode,
                    include_hidden: prof.hidden || self.show_hidden,
                    delete_extra: prof.delete_extra,
                    filter: sync::Filter::default(),
                    deep: prof.deep,
                    excludes: prof.excludes,
                    confirm: false,
                    phase: SyncPhase::Ready { entries: Vec::new(), status: None },
                });
                self.start_sync_scan(None)
            }
            Message::SyncScope(want_selected) => {
                let mut changed = false;
                if let Some(Dialog::Sync { left, right, panel_pair, selected_pair, use_selected, mode, include_hidden, delete_extra, deep, excludes, .. }) = &mut self.dialog {
                    let target = if want_selected { selected_pair.as_ref() } else { panel_pair.as_ref() };
                    if let Some((l, r)) = target
                        && *use_selected != want_selected
                    {
                        *left = l.clone();
                        *right = r.clone();
                        *use_selected = want_selected;
                        let prof = syncprofile::laden(left, right);
                        (*mode, *include_hidden, *delete_extra, *deep, *excludes) = (prof.mode, prof.hidden, prof.delete_extra, prof.deep, prof.excludes);
                        changed = true;
                    }
                }
                if changed { self.start_sync_scan(None) } else { Task::none() }
            }
            Message::SyncMode(new_mode) => {
                if let Some(Dialog::Sync { mode, delete_extra, phase, confirm, .. }) = &mut self.dialog {
                    *confirm = false;
                    *mode = new_mode;
                    // Ein Spiegel macht das Ziel zur exakten Kopie der Quelle – dazu gehört das Entfernen
                    // von Überzähligem (Papierkorb). Der Haken lässt sich bewusst wieder abwählen.
                    *delete_extra = new_mode != sync::Mode::Both;
                    if let SyncPhase::Ready { entries, status } = phase {
                        sync::apply_mode(entries, *mode, *delete_extra);
                        *status = None;
                    }
                }
                Task::none()
            }
            Message::SyncHidden(b) => {
                if let Some(Dialog::Sync { include_hidden, .. }) = &mut self.dialog {
                    *include_hidden = b;
                }
                self.start_sync_scan(None)
            }
            Message::SyncDeleteExtra(b) => {
                if let Some(Dialog::Sync { mode, delete_extra, phase, confirm, .. }) = &mut self.dialog {
                    *confirm = false;
                    *delete_extra = b;
                    if let SyncPhase::Ready { entries, status } = phase {
                        sync::apply_mode(entries, *mode, *delete_extra);
                        *status = None;
                    }
                }
                Task::none()
            }
            Message::SyncFilter(kind) => {
                if let Some(Dialog::Sync { filter, confirm, .. }) = &mut self.dialog {
                    *confirm = false;
                    match kind {
                        SyncFilterKind::OnlyLeft => filter.only_left = !filter.only_left,
                        SyncFilterKind::LeftNewer => filter.left_newer = !filter.left_newer,
                        SyncFilterKind::RightNewer => filter.right_newer = !filter.right_newer,
                        SyncFilterKind::OnlyRight => filter.only_right = !filter.only_right,
                        SyncFilterKind::Conflicts => filter.conflicts = !filter.conflicts,
                        SyncFilterKind::Equal => filter.equal = !filter.equal,
                    }
                }
                Task::none()
            }
            Message::SyncRescan => self.start_sync_scan(None),
            Message::SyncPreset(i) => {
                if let Some(Dialog::Sync { excludes, .. }) = &mut self.dialog {
                    excludes.toggle_preset(i);
                }
                self.start_sync_scan(None)
            }
            Message::SyncExcludeInput(txt) => {
                if let Some(Dialog::Sync { excludes, confirm, .. }) = &mut self.dialog {
                    excludes.custom = txt;
                    *confirm = false;
                }
                Task::none()
            }
            Message::SyncDeep(b) => {
                if let Some(Dialog::Sync { deep, .. }) = &mut self.dialog {
                    *deep = b;
                }
                self.start_sync_scan(None)
            }
            Message::SyncConfirmBack => {
                if let Some(Dialog::Sync { confirm, .. }) = &mut self.dialog {
                    *confirm = false;
                }
                Task::none()
            }
            Message::SyncShowHistory => {
                self.dialog = Some(Dialog::SyncHistory { lines: syncprofile::verlauf_laden(200) });
                Task::none()
            }
            Message::SyncExportPlan => {
                if let Some(Dialog::Sync { left, right, mode, include_hidden, deep, excludes, filter, phase: SyncPhase::Ready { entries, status }, .. }) = &mut self.dialog {
                    let plan = sync::plan_for_run(entries, filter);
                    let opts = syncprofile::ScanOpts { include_hidden: *include_hidden, deep: *deep, excludes: excludes.clone() };
                    let text = syncprofile::plan_text(left, right, *mode, &opts, &plan);
                    *status = Some(match syncprofile::plan_speichern(&text) {
                        Ok(path) => (true, format!("Plan gespeichert: {}", path.display())),
                        Err(e) => (false, format!("Plan konnte nicht gespeichert werden: {e}")),
                    });
                }
                Task::none()
            }
            Message::SyncScanProgress(s) => {
                if let Some(Dialog::Sync { phase: SyncPhase::Scanning { snap, .. }, .. }) = &mut self.dialog {
                    *snap = s;
                }
                Task::none()
            }
            Message::SyncScanDone(res) => {
                if let Some(Dialog::Sync { phase, mode, delete_extra, .. }) = &mut self.dialog {
                    let prev_status = match phase {
                        SyncPhase::Scanning { status, .. } => status.take(),
                        _ => None,
                    };
                    match res {
                        Ok(mut entries) => {
                            // Modus/Löschoption können sich während des Einlesens geändert haben.
                            sync::apply_mode(&mut entries, *mode, *delete_extra);
                            // Nach einem Abgleich: bleiben Unterschiede übrig, deutlich sagen, woran es liegt.
                            let prev_status = match prev_status {
                                Some((true, msg)) if sync::summarize(&entries).active_actions() > 0 => Some((
                                    false,
                                    format!("{msg} Es bestehen noch {} Unterschiede – Details siehe Liste.", sync::summarize(&entries).active_actions()),
                                )),
                                other => other,
                            };
                            *phase = SyncPhase::Ready { entries, status: prev_status }
                        }
                        Err(e) if e.contains("Abgebrochen") => {}
                        Err(e) => *phase = SyncPhase::Ready { entries: Vec::new(), status: Some((false, e)) },
                    }
                }
                Task::none()
            }
            Message::SyncSetAction(idx, action) => {
                if let Some(Dialog::Sync { confirm, .. }) = &mut self.dialog {
                    *confirm = false;
                }
                if let Some(Dialog::Sync { mode, phase: SyncPhase::Ready { entries, status }, .. }) = &mut self.dialog
                    && let Some(e) = entries.get_mut(idx)
                {
                    e.set_action(action, *mode != sync::Mode::Both);
                    *status = None;
                }
                Task::none()
            }
            Message::SyncRun => {
                // Bei Löschungen oder sehr vielen Änderungen erst nachfragen (zweiter Klick startet).
                if let Some(Dialog::Sync { phase: SyncPhase::Ready { entries, .. }, filter, confirm, .. }) = &mut self.dialog {
                    let sum = sync::summarize_filtered(entries, Some(filter));
                    if sum.active_actions() == 0 {
                        return Task::none();
                    }
                    if !*confirm && (sum.delete_right + sum.delete_left > 0 || sum.active_actions() > SYNC_CONFIRM_LIMIT) {
                        *confirm = true;
                        return Task::none();
                    }
                    *confirm = false;
                }
                let Some(Dialog::Sync { left, right, phase, filter, .. }) = &mut self.dialog else { return Task::none() };
                let SyncPhase::Ready { entries, .. } = phase else { return Task::none() };
                // Ausgeführt wird exakt das, was die Liste (inkl. Kategorie-Filter) zeigt.
                let plan = sync::plan_for_run(entries, filter);
                let sum = sync::summarize(&plan);
                if sum.active_actions() == 0 {
                    return Task::none();
                }
                let (l, r) = (left.clone(), right.clone());
                let cancel = Arc::new(AtomicBool::new(false));
                let start = sync::Progress {
                    current: "Starte …".into(),
                    done_items: 0,
                    total_items: sum.active_actions(),
                    done_bytes: 0,
                    total_bytes: sum.to_right_bytes + sum.to_left_bytes,
                };
                *phase = SyncPhase::Running { progress: start, cancel: cancel.clone() };
                Task::stream(iced::stream::channel(64, async move |mut out: iced::futures::channel::mpsc::Sender<Message>| {
                    let (tx, rx) = iced::futures::channel::oneshot::channel();
                    let mut progress_out = out.clone();
                    std::thread::spawn(move || {
                        let mut last = Instant::now();
                        let res = sync::execute(&l, &r, &plan, &cancel, &mut |pr| {
                            if last.elapsed() >= Duration::from_millis(60) || pr.done_items == pr.total_items {
                                last = Instant::now();
                                let _ = progress_out.try_send(Message::SyncProgress(pr.clone()));
                            }
                        });
                        let _ = tx.send(res);
                    });
                    let res = rx.await.unwrap_or_else(|_| Err("Abgebrochen".into()));
                    let _ = out.send(Message::SyncDone(res)).await;
                }))
            }
            Message::SyncProgress(pr) => {
                if let Some(Dialog::Sync { phase: SyncPhase::Running { progress, .. }, .. }) = &mut self.dialog {
                    *progress = pr;
                }
                Task::none()
            }
            Message::SyncDone(res) => {
                if let Some(Dialog::Sync { left, right, mode, .. }) = &self.dialog {
                    let ergebnis = match &res {
                        Ok(msg) => msg.clone(),
                        Err(e) if e.contains("Abgebrochen") => "abgebrochen".to_string(),
                        Err(e) => format!("Fehler: {e}"),
                    };
                    syncprofile::verlauf_anhaengen(&format!("{} ⇄ {}  [{}]  {}", left.display(), right.display(), mode.name(), ergebnis));
                }
                let status = match res {
                    Ok(msg) => Some((true, msg)),
                    Err(e) if e.contains("Abgebrochen") => Some((false, "Synchronisation abgebrochen.".into())),
                    Err(e) => Some((false, e)),
                };
                let reload = self.reload_both(None);
                let rescan = self.start_sync_scan(status);
                Task::batch([reload, rescan])
            }
            Message::OpenTrash => {
                self.load_trash(false);
                Task::none()
            }
            Message::TrashToggle(i) => {
                if let Some(Dialog::Trash { sel, confirm, .. }) = &mut self.dialog
                    && let Some(s) = sel.get_mut(i)
                {
                    *s = !*s;
                    *confirm = false;
                }
                Task::none()
            }
            Message::TrashAll => {
                if let Some(Dialog::Trash { sel, .. }) = &mut self.dialog {
                    sel.iter_mut().for_each(|s| *s = true);
                }
                Task::none()
            }
            Message::TrashRestore | Message::TrashPurge => {
                let restore = matches!(msg, Message::TrashRestore);
                let Some(Dialog::Trash { items, sel, .. }) = &self.dialog else { return Task::none() };
                let chosen: Vec<trash::TrashItem> = items.iter().zip(sel).filter(|(_, s)| **s).map(|(i, _)| i.clone()).collect();
                if chosen.is_empty() {
                    return Task::none();
                }
                let res = if restore { trash::os_limited::restore_all(chosen) } else { trash::os_limited::purge_all(chosen) };
                match res {
                    Ok(()) => self.load_trash(false),
                    Err(e) => self.dialog = Some(Dialog::Error(format!("Papierkorb: {e}"))),
                }
                self.reload_both(None)
            }
            Message::TrashEmpty => {
                let Some(Dialog::Trash { items, confirm, .. }) = &self.dialog else { return Task::none() };
                if !*confirm {
                    if let Some(Dialog::Trash { confirm, .. }) = &mut self.dialog {
                        *confirm = true;
                    }
                    return Task::none();
                }
                match trash::os_limited::purge_all(items.clone()) {
                    Ok(()) => self.load_trash(false),
                    Err(e) => self.dialog = Some(Dialog::Error(format!("Papierkorb: {e}"))),
                }
                Task::none()
            }
            Message::Back => {
                let pos = self.panel(side).hist_pos;
                if pos > 0 { self.go_hist(side, pos - 1) } else { Task::none() }
            }
            Message::Forward => {
                let p = self.panel(side);
                if p.hist_pos + 1 < p.hist.len() { self.go_hist(side, p.hist_pos + 1) } else { Task::none() }
            }
            Message::OpenHistory => {
                self.dialog = Some(Dialog::History);
                Task::none()
            }
            Message::HistGo(i) => {
                self.dialog = None;
                self.go_hist(side, i)
            }
            Message::OpenFavs => {
                self.dialog = Some(Dialog::Favs);
                Task::none()
            }
            Message::FavAdd => {
                let dir = self.panel(side).dir.clone();
                if !self.favs.contains(&dir) {
                    self.favs.push(dir);
                    fav::speichern(&self.favs);
                }
                Task::none()
            }
            Message::FavRemove(i) => {
                if i < self.favs.len() {
                    self.favs.remove(i);
                    fav::speichern(&self.favs);
                }
                Task::none()
            }
            Message::FavGo(path) => {
                self.dialog = None;
                self.navigate(side, path, None)
            }
            Message::OpenHelp => {
                self.dialog = Some(Dialog::Help);
                Task::none()
            }
            Message::OpenSearch => {
                let root = self.panel(side).dir.clone();
                self.dialog = Some(Dialog::Search { root, name: String::new(), content: String::new(), state: SearchState::Form });
                iced::widget::operation::focus(iced::widget::Id::new("searchname"))
            }
            Message::SearchName(s) => {
                if let Some(Dialog::Search { name, .. }) = &mut self.dialog {
                    *name = s;
                }
                Task::none()
            }
            Message::SearchContent(s) => {
                if let Some(Dialog::Search { content, .. }) = &mut self.dialog {
                    *content = s;
                }
                Task::none()
            }
            Message::SearchStart => {
                let Some(Dialog::Search { root, name, content, state }) = &mut self.dialog else { return Task::none() };
                if !matches!(state, SearchState::Form | SearchState::Done { .. }) {
                    return Task::none();
                }
                let cancel = Arc::new(AtomicBool::new(false));
                let query = search::Query { root: root.clone(), name: name.trim().to_string(), content: content.clone() };
                *state = SearchState::Running(cancel.clone());
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(search::run(&query, &cancel));
                });
                Task::perform(async move { rx.await.unwrap_or_default() }, |(hits, cut)| Message::SearchDone(hits, cut))
            }
            Message::SearchDone(hits, truncated) => {
                if let Some(Dialog::Search { state, .. }) = &mut self.dialog
                    && matches!(state, SearchState::Running(_))
                {
                    *state = SearchState::Done { hits, truncated };
                }
                Task::none()
            }
            Message::SearchGoto(path) => {
                self.dialog = None;
                let Some(dir) = path.parent().map(|p| p.to_path_buf()) else { return Task::none() };
                self.navigate(side, dir, Some(path))
            }
            Message::NewTab(s) => {
                self.active = s;
                self.panel_mut(s).new_tab();
                Task::none()
            }
            Message::CloseTab(s) => {
                let hidden = self.show_hidden;
                self.panel_mut(s).close_tab(hidden);
                Task::batch([self.ensure_visible(s)])
            }
            Message::SelectTab(s, i) => {
                self.active = s;
                let hidden = self.show_hidden;
                self.panel_mut(s).switch_tab(i, hidden);
                self.ensure_visible(s)
            }
            Message::NextTab => {
                let p = self.panel(side);
                let next = (p.tab + 1) % p.tabs.len();
                self.update(Message::SelectTab(side, next))
            }
            Message::CmdDone(text) => {
                // Nur anzeigen, wenn der Dialog noch offen ist (sonst wurde er weggeklickt).
                if let Some(Dialog::Cmd { out, .. }) = &mut self.dialog {
                    *out = Some(text);
                }
                self.reload_both(None)
            }
            Message::OpenLook => {
                self.dialog = Some(Dialog::Look);
                Task::none()
            }
            Message::SetLook(l) => {
                self.einst.look = l;
                self.rebuild();
                Task::none()
            }
            Message::SetModus(mo) => {
                self.einst.modus = mo;
                // „Wie das System“ fragt das Schema frisch ab.
                if mo == Modus::System {
                    self.system_hell = Helligkeit::automatisch();
                }
                self.rebuild();
                Task::none()
            }
            Message::SetAkzent(a) => {
                self.einst.akzent = a;
                self.rebuild();
                Task::none()
            }
            Message::SetSprache(l) => {
                self.einst.sprache = l;
                i18n::set(l);
                self.rebuild();
                Task::none()
            }
            Message::SetDichte(dd) => {
                self.einst.dichte = dd;
                self.rebuild();
                // Zeilenhöhe hat sich geändert: aktuelle Zeile wieder sichtbar machen.
                Task::batch([self.ensure_visible(Side::Left), self.ensure_visible(Side::Right)])
            }
            Message::Scrolled(s, viewport) => {
                let p = self.panel_mut(s);
                p.offset = viewport.absolute_offset().y;
                p.view_h = viewport.bounds().height;
                Task::none()
            }
            Message::Op(kind) => self.begin_op(kind),
            Message::DialogConfirm(choice) => {
                let Some(Dialog::Confirm { kind, sources, dest, .. }) = self.dialog.take() else { return Task::none() };
                let overwrite = match choice {
                    ConfirmChoice::Overwrite(o) => o,
                    _ => ops::Overwrite::Skip,
                };
                let (title, job) = match (kind, dest) {
                    (OpKind::Copy, Some(dest)) => ("Kopieren", ops::Job::Copy { items: sources, dest, overwrite }),
                    (OpKind::Move, Some(dest)) => ("Verschieben", ops::Job::Move { items: sources, dest, overwrite }),
                    (OpKind::Delete, _) => ("Löschen", ops::Job::Delete { items: sources, permanent: choice == ConfirmChoice::Permanent }),
                    _ => return Task::none(),
                };
                self.start_job(title, job)
            }
            Message::DialogCancel => {
                match &self.dialog {
                    // Laufende Operation: nur anhalten lassen, der Dialog schließt bei JobDone.
                    Some(Dialog::Progress) => {
                        if let Some(j) = &self.job {
                            j.cancel.store(true, Ordering::Relaxed);
                            j.pause.store(false, Ordering::Relaxed);
                        }
                    }
                    // Laufende Synchronisation anhalten lassen (beendet sauber über SyncDone).
                    Some(Dialog::Sync { phase: SyncPhase::Running { cancel, .. }, .. }) => cancel.store(true, Ordering::Relaxed),
                    // Laufenden Sync-Scan abbrechen und Dialog schließen.
                    Some(Dialog::Sync { phase: SyncPhase::Scanning { cancel, .. }, .. }) => {
                        cancel.store(true, Ordering::Relaxed);
                        self.dialog = None;
                    }
                    // Laufende Suche abbrechen und Dialog schließen.
                    Some(Dialog::Search { state: SearchState::Running(cancel), .. }) => {
                        cancel.store(true, Ordering::Relaxed);
                        self.dialog = None;
                    }
                    _ => self.dialog = None,
                }
                Task::none()
            }
            Message::DialogInput(s) => {
                if let Some(Dialog::Input { text, .. }) = &mut self.dialog {
                    *text = s;
                }
                Task::none()
            }
            Message::DialogSubmit => self.submit_input(),
            Message::JobProgress(p) => {
                if let Some(j) = &mut self.job {
                    j.progress = Some(p);
                }
                Task::none()
            }
            Message::JobPause => {
                if let Some(j) = &self.job {
                    j.pause.fetch_xor(true, Ordering::Relaxed);
                }
                Task::none()
            }
            Message::JobBackground => {
                if matches!(self.dialog, Some(Dialog::Progress)) {
                    self.dialog = None;
                }
                Task::none()
            }
            Message::JobCancelCurrent => {
                if let Some(j) = &self.job {
                    j.cancel.store(true, Ordering::Relaxed);
                    j.pause.store(false, Ordering::Relaxed);
                }
                Task::none()
            }
            Message::JobClearQueue => {
                self.job_queue.clear();
                Task::none()
            }
            Message::JobDismissNote => {
                self.job_note = None;
                Task::none()
            }
            Message::JobDone(result) => {
                self.job = None;
                let foreground = matches!(self.dialog, Some(Dialog::Progress));
                if foreground {
                    self.dialog = None;
                }
                match result {
                    // Vom Benutzer abgebrochen ist kein Fehler.
                    Ok(_) => {}
                    Err(e) if e.contains("Abgebrochen") => {}
                    // Im Vordergrund oder bei freiem Bildschirm sofort zeigen, sonst als Hinweis in der Job-Leiste merken.
                    Err(e) if foreground || self.dialog.is_none() => self.dialog = Some(Dialog::Error(e)),
                    Err(e) => self.job_note = Some(e),
                }
                self.panel_mut(side).marked.clear();
                let reload = self.reload_both(None);
                // Nächste wartende Operation starten (im Hintergrund, der Dialog bleibt, wie er ist).
                match self.job_queue.pop_front() {
                    Some((title, job)) => Task::batch([reload, self.spawn_job(title, job)]),
                    None => reload,
                }
            }
            Message::Tick => Task::none(),
            #[cfg(feature = "screenshots")]
            Message::ShotTick => self.shot_tick(),
            #[cfg(feature = "screenshots")]
            Message::ShotTaken(name, shot) => {
                const NAMES: [&str; 5] = ["haupt", "sync", "konvertieren", "betrachter", "darstellung"];
                if NAMES.get(SHOT_STEP.load(Ordering::Relaxed)) != Some(&name) {
                    return Task::none();
                }
                let dir = std::env::var("RCOMMANDER_SHOTS").unwrap_or_else(|_| ".".into());
                let prefix = std::env::var("RCOMMANDER_SHOTS_PREFIX").unwrap_or_default();
                let ppm = format!("{dir}/{prefix}{name}.ppm");
                let mut data = format!("P6\n{} {}\n255\n", shot.size.width, shot.size.height).into_bytes();
                for px in shot.rgba.chunks_exact(4) {
                    data.extend_from_slice(&px[..3]);
                }
                let _ = std::fs::write(&ppm, data);
                let st = std::process::Command::new("convert").arg(&ppm).arg(format!("{dir}/{prefix}{name}.png")).status();
                let _ = st;
                let _ = std::fs::remove_file(&ppm);
                SHOT_STEP.fetch_add(1, Ordering::Relaxed);
                SHOT_TICKS.store(0, Ordering::Relaxed);
                Task::none()
            }
            Message::Quit => iced::exit(),
        }
    }
}

// ============================================================================
// Ansicht
// ============================================================================

/// Kurzform für farbigen Text.
fn t<'a>(s: impl Into<String>, size: f32, color: Color) -> iced::widget::Text<'a> {
    text(s.into()).size(size).color(color)
}

/// Wie `t`, aber ohne Übersetzung: für Nutzerdaten (Dateinamen, Pfade, Inhalte).
fn tu<'a>(s: impl Into<String>, size: f32, color: Color) -> iced::widget::Text<'a> {
    iced::widget::text(s.into()).size(size).color(color)
}

/// Text in der gewählten Oberflächensprache (statt `iced::widget::text`).
fn text<'a>(s: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(i18n::tr(s.into_fragment()))
}

/// Schrift mit Gewicht.
fn weight(w: font::Weight) -> Font {
    Font { weight: w, ..BASIS_SCHRIFT.get().copied().unwrap_or(Font::DEFAULT) }
}

/// Flache Schaltfläche im Leistenstil.
fn flat<'a>(content: impl Into<Element<'a, Message>>, p: Palette, selected: bool) -> iced::widget::Button<'a, Message> {
    button(content).padding([3, 8]).style(move |_t, status| {
        let bg = match status {
            button::Status::Hovered => Some(alpha(p.text, 0.08)),
            button::Status::Pressed => Some(alpha(p.text, 0.16)),
            _ if selected => Some(alpha(p.accent, 0.22)),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: p.text,
            border: Border { radius: p.radius.into(), ..Default::default() },
            ..Default::default()
        }
    })
}

/// Fläche mit Hintergrundfarbe und optionalem Rand.
fn panel_style(color: Color, border: Color, width: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border { color: border, width, radius: 0.0.into() },
        ..Default::default()
    }
}

/// Dünne waagerechte Linie.
fn hline<'a>(color: Color) -> Element<'a, Message> {
    container(Space::new()).width(Length::Fill).height(1).style(panel_style(color, Color::TRANSPARENT, 0.0)).into()
}

/// Dünne senkrechte Trennlinie für Werkzeugleisten.
fn vsep<'a>(color: Color) -> Element<'a, Message> {
    container(Space::new()).width(1).height(20).style(panel_style(color, Color::TRANSPARENT, 0.0)).into()
}

impl App {
    /// Baut die gesamte Oberfläche.
    fn view(&self) -> Element<'_, Message> {
        let p = self.pal;
        let body = row![self.panel_view(Side::Left, p), self.panel_view(Side::Right, p)].spacing(p.gap).height(Length::Fill);
        let mut content = column![
            self.menu_bar(p),
            hline(p.line),
            self.tool_bar(p),
            hline(p.line),
            container(body).padding(p.gap).height(Length::Fill),
            self.command_line(p),
            self.function_bar(p),
        ];
        if let Some(strip) = self.job_strip(p) {
            content = content.push(strip);
        }
        content = content.push(self.status_bar(p));
        let base = container(content).width(Length::Fill).height(Length::Fill).style(panel_style(p.canvas, Color::TRANSPARENT, 0.0));
        // Immer denselben Wurzel-Widgettyp (`Stack`) verwenden, damit iced beim Auf-/Zuklappen
        // von Menüs oder Dialogen den Widget-Baum von `base` (insb. Scroll-Zustände) behält.
        let mut layers = stack![base];
        match &self.dialog {
            None => {
                if let Some(i) = self.menu {
                    // Unsichtbare Fläche fängt Klicks daneben ab und schließt das Menü.
                    layers = layers
                        .push(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::ToggleMenu(i)))
                        .push(self.menu_dropdown(i, p));
                } else if let Some(dp) = &self.drive_popup {
                    layers = layers
                        .push(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::CloseDrives))
                        .push(self.drive_popup_view(dp, p));
                }
            }
            Some(d) => {
                // Abgedunkelter Hintergrund, der Mausklicks nach unten abfängt.
                let wide = matches!(d, Dialog::Requirements { .. } | Dialog::Convert { .. } | Dialog::SyncHistory { .. } | Dialog::Search { .. } | Dialog::Multi { .. } | Dialog::Help | Dialog::View { .. } | Dialog::Diff { .. } | Dialog::Sync { .. });
                let width = if matches!(d, Dialog::View { .. } | Dialog::Diff { .. } | Dialog::Requirements { .. }) { 1100.0 } else if matches!(d, Dialog::Sync { .. }) { 1020.0 } else if matches!(d, Dialog::Trash { .. }) { 900.0 } else if wide { 760.0 } else { 520.0 };
                let card = container(self.dialog_content(d)).padding(20).width(Length::Fixed(width)).style(self.design.flaeche_stil(FlaecheArt::Karte));
                let overlay = opaque(center(card).style(|_| container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.5))), ..Default::default() }));
                layers = layers.push(overlay);
            }
        }
        layers.into()
    }

    /// Inhalt eines Dialogs. Alle Widgets kommen aus dem Stil des gewählten Looks
    /// (Knöpfe, Eingabefeld, Fortschritt, Reihenfolge der Dialogknöpfe).
    fn dialog_content<'a>(&'a self, dlg: &'a Dialog) -> Element<'a, Message> {
        let d = self.design;
        let m = d.metriken;
        // Standardknopf, Hauptknopf und gefährlicher Knopf des Stils.
        let std_knopf = |label: &'static str, msg: Message| d.knopf(label, KnopfArt::Standard).on_press(msg);
        let haupt_knopf = |label: &'static str, msg: Message| d.knopf(label, KnopfArt::Primaer).on_press(msg);
        let gefahr_knopf = |label: &'static str, msg: Message| d.knopf(label, KnopfArt::Gefaehrlich).on_press(msg);
        match dlg {
            Dialog::Confirm { kind, sources, dest, conflicts } => {
                let n = sources.len();
                let what = if n == 1 { sources[0].file_name().map(|s| format!("„{}“", s.to_string_lossy())).unwrap_or_default() } else { format!("{n} Elemente") };
                let head = match kind {
                    OpKind::Copy => format!("{what} kopieren?"),
                    OpKind::Move => format!("{what} verschieben?"),
                    _ => format!("{what} löschen?"),
                };
                let mut col = column![d.ueberschrift(head)].spacing(m.abstand);
                if let Some(dest) = dest {
                    col = col.push(d.beschreibung(format!("Ziel: {}", dest.display())));
                }
                if n > 1 {
                    let mut names = String::new();
                    for s in sources.iter().take(5) {
                        names.push_str(&format!("• {}\n", s.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()));
                    }
                    if n > 5 {
                        names.push_str(&format!("… und {} weitere", n - 5));
                    }
                    col = col.push(d.beschreibung_roh(names.trim_end().to_string()));
                }
                let abbrechen = std_knopf("Abbrechen", Message::DialogCancel);
                let knoepfe: Element<'a, Message> = match kind {
                    OpKind::Delete => {
                        col = col.push(d.beschreibung("Der Papierkorb lässt sich später leeren oder wiederherstellen."));
                        let zeile = d.dialog_knoepfe(abbrechen, haupt_knopf("In den Papierkorb", Message::DialogConfirm(ConfirmChoice::Default)));
                        column![zeile, gefahr_knopf("Endgültig löschen", Message::DialogConfirm(ConfirmChoice::Permanent)).width(Length::Fill)].spacing(m.abstand).into()
                    }
                    _ if *conflicts > 0 => {
                        col = col.push(d.text(format!("{conflicts} Ziel(e) existieren bereits.")).style(d.text_stil(TextArt::Warnung)));
                        let zeile = d.dialog_knoepfe(
                            abbrechen,
                            haupt_knopf("Nichts überschreiben", Message::DialogConfirm(ConfirmChoice::Overwrite(ops::Overwrite::Skip))),
                        );
                        column![
                            zeile,
                            std_knopf("Nur ältere Dateien überschreiben", Message::DialogConfirm(ConfirmChoice::Overwrite(ops::Overwrite::IfNewer))).width(Length::Fill),
                            gefahr_knopf("Alles überschreiben", Message::DialogConfirm(ConfirmChoice::Overwrite(ops::Overwrite::All))).width(Length::Fill),
                        ]
                        .spacing(m.abstand)
                        .into()
                    }
                    _ => d.dialog_knoepfe(abbrechen, haupt_knopf(if *kind == OpKind::Copy { "Kopieren" } else { "Verschieben" }, Message::DialogConfirm(ConfirmChoice::Default))),
                };
                col.push(knoepfe).spacing(m.abstand_gross).into()
            }
            Dialog::Input { kind, text, .. } => {
                let head = if *kind == OpKind::MkDir { "Neuer Ordner" } else { "Umbenennen" };
                column![
                    d.ueberschrift(head),
                    text_input(&i18n::tr("Name"), text)
                        .id(iced::widget::Id::new("dialogfield"))
                        .on_input(Message::DialogInput)
                        .on_submit(Message::DialogSubmit)
                        .size(m.schrift_normal)
                        .padding(m.eingabe_padding)
                        .style(d.eingabe_stil()),
                    d.dialog_knoepfe(std_knopf("Abbrechen", Message::DialogCancel), haupt_knopf("OK", Message::DialogSubmit)),
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Progress => {
                let Some(job) = &self.job else {
                    return column![d.ueberschrift("Fertig"), row![Space::new().width(Length::Fill), haupt_knopf("OK", Message::DialogCancel)]].spacing(m.abstand_gross).into();
                };
                let paused = job.pause.load(Ordering::Relaxed);
                let (frac, detail, current) = match &job.progress {
                    Some(pr) if pr.fraction.is_some() => {
                        let f = pr.fraction.unwrap_or(0.0).clamp(0.0, 1.0);
                        (f, format!("Datei {} von {}  ·  {:.0} %", (pr.items_done + 1).min(pr.items_total), pr.items_total, f * 100.0), pr.current.clone())
                    }
                    Some(pr) if pr.total > 0 => (
                        (pr.done as f32 / pr.total as f32).clamp(0.0, 1.0),
                        format!("{} von {}  ·  {} von {} Elementen", fsops::human_size(pr.done), fsops::human_size(pr.total), pr.items_done, pr.items_total),
                        pr.current.clone(),
                    ),
                    Some(pr) => (
                        if pr.items_total > 0 { pr.items_done as f32 / pr.items_total as f32 } else { 0.0 },
                        format!("{} von {} Elementen", pr.items_done, pr.items_total),
                        pr.current.clone(),
                    ),
                    None => (0.0, "Wird vorbereitet …".to_string(), String::new()),
                };
                let queued = if self.job_queue.is_empty() { String::new() } else { format!("  ·  {} in der Warteschlange", self.job_queue.len()) };
                column![
                    d.ueberschrift(if paused { format!("{} – angehalten", job.title) } else { format!("{} …", job.title) }),
                    d.beschreibung_roh(current).wrapping(iced::widget::text::Wrapping::None),
                    progress_bar(0.0..=1.0, frac).girth(m.fortschritt_dicke).style(d.fortschritt_stil()),
                    d.beschreibung(format!("{detail}{queued}")),
                    row![
                        std_knopf("Im Hintergrund", Message::JobBackground),
                        Space::new().width(Length::Fill),
                        std_knopf(if paused { "Fortsetzen" } else { "Pause" }, Message::JobPause),
                        std_knopf("Abbrechen", Message::DialogCancel),
                    ]
                    .spacing(m.abstand),
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Error(msg) => column![
                d.ueberschrift("Das hat nicht geklappt"),
                d.text(msg.clone()).style(d.text_stil(TextArt::Gefahr)),
                row![Space::new().width(Length::Fill), haupt_knopf("OK", Message::DialogCancel)],
            ]
            .spacing(m.abstand_gross)
            .into(),
            Dialog::Convert { all, ignored, cat, format, level, same_dir, dest, delete, codec, ffmpeg } => {
                use iced::widget::radio;
                let p = self.pal;
                let files: Vec<&(PathBuf, u64)> = all.iter().filter(|(f, _)| convert::Category::of(f) == Some(*cat)).collect();
                let n = files.len();
                let bytes: u64 = files.iter().map(|(_, s)| *s).sum();
                let fmt = &convert::FORMATS[*format];
                let chip = |label: String, on: bool, msg: Message| flat(t(label, 12.5, if on { p.accent } else { p.text }), p, on).padding([5, 11]).on_press(msg);

                let word = match (i18n::get(), n == 1) {
                    (i18n::Lang::En, true) => "file",
                    (i18n::Lang::En, false) => "files",
                    (_, true) => "Datei",
                    (_, false) => "Dateien",
                };
                let mut info = format!("{n} {word} · {}", fsops::human_size(bytes));
                if let Some(c) = codec {
                    info.push_str(&i18n::tr(format!(" · Quellformat: {c}")));
                }
                if *ignored > 0 {
                    info.push_str(&i18n::tr(format!(" · {ignored} Eintrag/Einträge der Auswahl nicht konvertierbar")));
                }
                let mut col = column![d.ueberschrift("Konvertieren"), d.beschreibung(info)].spacing(m.abstand);
                if !*ffmpeg {
                    col = col.push(t("ffmpeg wurde nicht gefunden – bitte installieren (z. B. „sudo apt install ffmpeg“).", 12.5, d.farben.gefahr));
                }

                // Quellart: nur wählbar, wenn die Auswahl gemischt ist.
                let present: Vec<convert::Category> = convert::Category::ALLE.into_iter().filter(|c| all.iter().any(|(f, _)| convert::Category::of(f) == Some(*c))).collect();
                if present.len() > 1 {
                    let mut r = row![d.beschreibung("Auswahl:")].spacing(6).align_y(iced::Alignment::Center);
                    for c in present {
                        let cnt = all.iter().filter(|(f, _)| convert::Category::of(f) == Some(c)).count();
                        r = r.push(chip(format!("{} ({cnt})", c.name()), c == *cat, Message::ConvCat(c)));
                    }
                    col = col.push(r);
                }

                let mut fmts = row![].spacing(6);
                for i in convert::formats_of(*cat) {
                    fmts = fmts.push(chip(convert::FORMATS[i].name.to_string(), i == *format, Message::ConvFormat(i)));
                }
                col = col.push(d.beschreibung("Zielformat")).push(fmts.wrap());

                let mut lv = row![].spacing(6);
                for (i, name) in convert::LEVELS.iter().enumerate() {
                    lv = lv.push(chip(name.to_string(), i == *level && !fmt.lossless, Message::ConvLevel(i)));
                }
                col = col.push(d.beschreibung("Qualität")).push(lv).push(t(convert::level_hint(fmt.kind, *level), 11.5, p.dim));

                // Ehrlicher Hinweis zum Qualitätsverlust: Wer aus verlustbehafteten Quellen verlustbehaftet kodiert, verliert erneut.
                if let Some(c) = codec
                    && convert::codec_is_lossy(c)
                {
                    let (txt, color) = if convert::is_lossy_target(fmt.kind, *level) {
                        (format!("Hinweis: Die Quelle ({c}) ist bereits verlustbehaftet. Die Umwandlung komprimiert erneut und verschlechtert die Qualität etwas – mit „Maximal“ bleibt der Zusatzverlust am kleinsten."), d.farben.warnung)
                    } else {
                        (format!("Hinweis: Aus einer verlustbehafteten Quelle ({c}) wird verlustfrei nichts besser – die Dateien werden nur größer."), p.dim)
                    };
                    col = col.push(t(txt, 11.5, color));
                }

                // Wohin mit dem Ergebnis?
                let rd = |label: &'static str, v: bool, cur: bool, f: fn(bool) -> Message| radio(i18n::tr(label), v, Some(cur), f).size(16).text_size(m.schrift_normal).style(d.radio_stil());
                col = col.push(d.beschreibung("Ergebnis ablegen"));
                col = col.push(rd("Im gleichen Ordner wie das Original", true, *same_dir, Message::ConvSameDir));
                col = col.push(
                    row![
                        rd("In diesem Ordner:", false, *same_dir, Message::ConvSameDir),
                        text_input(&i18n::tr("/Zielordner"), dest).on_input(Message::ConvDest).on_submit(Message::ConvApply).size(m.schrift_normal).padding(m.eingabe_padding).style(d.eingabe_stil()),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                );
                col = col.push(d.beschreibung("Originale"));
                col = col.push(rd("Behalten", false, *delete, Message::ConvDelete));
                col = col.push(rd("Nach erfolgreicher Umwandlung in den Papierkorb verschieben", true, *delete, Message::ConvDelete));
                if *delete {
                    col = col.push(t("Nur Dateien, die fehlerfrei konvertiert wurden, kommen in den Papierkorb – bei Fehlern bleibt das Original.", 11.5, d.farben.warnung));
                }

                let go_label = if n == 1 { "Konvertieren".to_string() } else { format!("{n} Dateien konvertieren") };
                let mut go = button(text(go_label).size(m.schrift_normal)).padding(m.knopf_padding).style(d.knopf_stil(KnopfArt::Primaer));
                if *ffmpeg && n > 0 {
                    go = go.on_press(Message::ConvApply);
                }
                col.push(d.dialog_knoepfe(std_knopf("Abbrechen", Message::DialogCancel), go)).spacing(m.abstand).into()
            }
            Dialog::Requirements { distro, results, focus, reason, expanded } => {
                let p = self.pal;
                let ok_col = d.farben.erfolg;
                let missing = results.iter().filter(|r| !r.found).count();
                let blocker = results.iter().any(|r| !r.found && r.need == deps::Need::Required);
                let bad_col = if blocker { d.farben.gefahr } else { d.farben.warnung };
                let chip = |ic: Icon, txt: String, col: Color| {
                    container(row![icon(ic, 14.0, col), t(txt, 12.5, p.text)].spacing(6).align_y(iced::Alignment::Center))
                        .padding([4, 10])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(alpha(col, 0.14))),
                            border: Border { color: alpha(col, 0.5), width: 1.0, radius: p.radius.into() },
                            ..Default::default()
                        })
                };
                let status_chip = if missing == 0 { chip(Icon::Check, "Alles vorhanden".into(), ok_col) } else { chip(Icon::Alert, format!("{missing} von {} fehlen", results.len()), bad_col) };

                let mut col = column![
                    row![d.ueberschrift("Systemvoraussetzungen"), Space::new().width(Length::Fill), status_chip, chip(Icon::Info, distro.name().to_string(), p.dim)]
                        .spacing(10)
                        .align_y(iced::Alignment::Center),
                ]
                .spacing(m.abstand_gross);
                if let Some(r) = reason {
                    col = col.push(t(r.clone(), 13.0, d.farben.warnung));
                }

                // Tabellenkopf
                let head = container(
                    row![
                        Space::new().width(Length::Fixed(26.0)),
                        t("Programm", 11.5, p.faint).width(Length::Fixed(190.0)),
                        t("Wofür", 11.5, p.faint).width(Length::Fill),
                        t("Fundort", 11.5, p.faint).width(Length::Fixed(330.0)),
                        Space::new().width(Length::Fixed(34.0)),
                    ]
                    .spacing(10),
                )
                .padding([4, 10]);

                let mut rows = column![].spacing(0);
                let shown: Vec<&deps::DepResult> = results.iter().filter(|r| focus.is_empty() || (focus.contains(&r.name) && !r.found)).collect();
                for (i, r) in shown.iter().enumerate() {
                    let (ic, col_s) = if r.found { (Icon::Check, ok_col) } else if r.need == deps::Need::Required { (Icon::Ban, d.farben.gefahr) } else { (Icon::Alert, d.farben.warnung) };
                    let open = expanded.contains(&r.name);
                    let mut name = row![t(r.name, 13.5, p.text).font(weight(font::Weight::Semibold))].spacing(8).align_y(iced::Alignment::Center);
                    if r.need == deps::Need::Required {
                        name = name.push(t("erforderlich", 10.5, d.farben.gefahr));
                    }
                    // Info-Knopf nur bei fehlenden Einträgen: klappt Installationsbefehl und Hinweis auf.
                    let info: Element<'a, Message> = if r.found {
                        Space::new().width(Length::Fixed(34.0)).into()
                    } else {
                        tooltip(
                            flat(icon(Icon::Info, 17.0, if open { p.accent } else { col_s }), p, open).padding(6).on_press(Message::ReqToggle(r.name)),
                            container(t(if open { "Installationshinweis ausblenden" } else { "Wie installiere ich das?" }, 11.5, p.text)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                            tooltip::Position::Left,
                        )
                        .into()
                    };
                    let line = row![
                        container(icon(ic, 16.0, col_s)).width(Length::Fixed(26.0)),
                        container(name).width(Length::Fixed(190.0)),
                        t(r.purpose, 12.0, p.dim).width(Length::Fill),
                        t(shorten_middle(&r.detail, 46), 11.5, if r.found { p.faint } else { col_s }).font(Font::MONOSPACE).width(Length::Fixed(330.0)),
                        info,
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center);
                    let mut cell = column![line].spacing(6);
                    if !r.found && open {
                        let mut det = column![].spacing(6);
                        if !r.install.is_empty() {
                            det = det.push(
                                row![
                                    container(t(r.install.clone(), 12.5, p.text).font(Font::MONOSPACE)).padding([4, 10]).style(panel_style(p.field, p.line, p.radius)),
                                    flat(row![icon(Icon::File, 13.0, p.accent), t("Kopieren", 12.0, p.accent)].spacing(5).align_y(iced::Alignment::Center), p, false).padding([4, 9]).on_press(Message::CopyText(r.install.clone())),
                                ]
                                .spacing(8)
                                .align_y(iced::Alignment::Center),
                            );
                        }
                        if !r.note.is_empty() {
                            det = det.push(t(r.note, 11.5, d.farben.warnung));
                        }
                        cell = cell.push(row![Space::new().width(Length::Fixed(36.0)), det]);
                    }
                    let bg = if i % 2 == 1 { Some(alpha(p.text, 0.04)) } else { None };
                    rows = rows.push(container(cell).padding([7, 10]).width(Length::Fill).style(move |_| container::Style { background: bg.map(Background::Color), ..Default::default() }));
                }
                let table = container(column![head, hline(p.line), scrollable(rows).height(Length::Fixed(if focus.is_empty() { 430.0 } else { 300.0 })).style(d.scroll_stil())])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.list)),
                        border: Border { color: p.line, width: 1.0, radius: p.radius.into() },
                        ..Default::default()
                    });
                col = col.push(table);
                col = col.push(t("Die Installationsbefehle brauchen Administratorrechte (sudo). Nach der Installation hier „Neu prüfen“ drücken.", 11.5, p.faint));
                // Nach „Neu prüfen“ bzw. „Alle anzeigen“ steht die volle Liste da.
                let left = if focus.is_empty() { "Neu prüfen" } else { "Alle anzeigen" };
                col.push(d.dialog_knoepfe(std_knopf(left, Message::OpenRequirements), haupt_knopf("Schließen", Message::DialogCancel))).into()
            }
            Dialog::SyncHistory { lines } => {
                let p = self.pal;
                let body: Element<'a, Message> = if lines.is_empty() {
                    d.beschreibung("Noch keine Sync-Läufe aufgezeichnet.").into()
                } else {
                    let mut col = column![].spacing(2);
                    for l in lines {
                        col = col.push(tu(l.clone(), 12.0, p.text).font(Font::MONOSPACE).wrapping(iced::widget::text::Wrapping::None));
                    }
                    scrollable(col).height(Length::Fixed(380.0)).style(d.scroll_stil()).into()
                };
                column![
                    d.ueberschrift("Verlauf der Sync-Läufe"),
                    d.beschreibung("Neueste zuerst · gespeichert in ~/.local/state/rcommander/sync-verlauf.txt"),
                    body,
                    row![Space::new().width(Length::Fill), haupt_knopf("Schließen", Message::DialogCancel)],
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Look => self.look_dialog(),
            Dialog::View { path, size, content, top, hl, md, mode } => {
                use viewer::Content;
                let p = self.pal;
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // Text und Hex: nur ein Fenster aus VIEW_LINES Zeilen als eigenes Widget; Scrollen per Rad und Tasten.
                let window = |txt: &'a str, sz: f32| -> (Element<'a, Message>, usize) {
                    let total = txt.lines().count();
                    let shown: String = txt.lines().skip(*top).take(VIEW_LINES).collect::<Vec<_>>().join("\n");
                    let body = mouse_area(
                        container(iced::widget::text(shown).size(sz).font(Font::MONOSPACE).color(p.text).wrapping(iced::widget::text::Wrapping::None))
                            .padding(8)
                            .width(Length::Fill)
                            .height(Length::Fixed(540.0))
                            .clip(true),
                    )
                    .on_scroll(|delta| {
                        let lines = match delta {
                            iced::mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
                            iced::mouse::ScrollDelta::Pixels { y, .. } => -y / 6.0,
                        };
                        Message::ViewMove(lines.round() as isize)
                    });
                    (body.into(), total)
                };
                // Farbiger Quelltext: wie `window`, aber mit Farben je Token. Zu blasse Farben werden zum Untergrund hin korrigiert.
                let fix = |c: [u8; 3]| -> Color {
                    let col = Color::from_rgb8(c[0], c[1], c[2]);
                    if iced_stilwahl::farben::kontrast(col, p.list) < 3.5 { iced_stilwahl::farben::mische(col, p.text, 0.65) } else { col }
                };
                let hl_window = |lines: &'a [Vec<viewer::Span>], total_text: &'a str| -> (Element<'a, Message>, usize) {
                    use iced::widget::{rich_text, span};
                    let mut spans: Vec<iced::widget::text::Span<'a, (), Font>> = Vec::new();
                    for line in lines.iter().skip(*top).take(VIEW_LINES) {
                        for sp in line {
                            let mut s = span(sp.text.as_str());
                            if let Some(c) = sp.rgb {
                                s = s.color(fix(c));
                            }
                            if sp.bold || sp.italic {
                                s = s.font(Font {
                                    weight: if sp.bold { font::Weight::Bold } else { font::Weight::Normal },
                                    style: if sp.italic { font::Style::Italic } else { font::Style::Normal },
                                    ..Font::MONOSPACE
                                });
                            }
                            spans.push(s);
                        }
                        spans.push(span("\n"));
                    }
                    let body = mouse_area(
                        container(rich_text(spans).size(13.0).font(Font::MONOSPACE).color(p.text).wrapping(iced::widget::text::Wrapping::None))
                            .padding(8)
                            .width(Length::Fill)
                            .height(Length::Fixed(540.0))
                            .clip(true),
                    )
                    .on_scroll(|delta| {
                        let lines = match delta {
                            iced::mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
                            iced::mouse::ScrollDelta::Pixels { y, .. } => -y / 6.0,
                        };
                        Message::ViewMove(lines.round() as isize)
                    });
                    (body.into(), total_text.lines().count())
                };
                let range = |total: usize| format!("Zeile {}–{} von {}", (*top + 1).min(total.max(1)), (*top + VIEW_LINES).min(total), total);
                let (body, note): (Element<'a, Message>, String) = match content {
                    Content::Text(txt, cut) => {
                        let cut_note = if *cut { " · nur der Anfang (512 KiB)" } else { "" };
                        match (md, mode, hl) {
                            // Gesetzte Markdown-Darstellung: eigener Bildlauf, Links öffnen im Browser.
                            (Some(items), ViewMode::Rendered, _) => {
                                let rendered = iced::widget::markdown::view(items.iter(), iced::widget::markdown::Settings::from(&self.design.theme())).map(Message::ViewLink);
                                (
                                    scrollable(container(rendered).padding(18).width(Length::Fill)).height(Length::Fixed(540.0)).style(d.scroll_stil()).into(),
                                    format!("Markdown (formatiert) · {}{}", fsops::human_size(*size), cut_note),
                                )
                            }
                            (_, _, Some(lines)) => {
                                let (b, total) = hl_window(lines, txt.as_str());
                                let lang = viewer::highlight_token(path).unwrap_or_default();
                                (b, format!("Quelltext ({lang}) · {} · {}{}", fsops::human_size(*size), range(total), cut_note))
                            }
                            _ => {
                                let (b, total) = window(txt.as_str(), 13.0);
                                (b, format!("Text · {} · {}{}", fsops::human_size(*size), range(total), cut_note))
                            }
                        }
                    }
                    Content::Hex(dump, cut) => {
                        let (b, total) = window(dump.as_str(), 12.0);
                        (b, format!("Binär · {} · {}{}", fsops::human_size(*size), range(total), if *cut { " · nur die ersten 64 KiB" } else { "" }))
                    }
                    Content::Image(img) => (
                        container(iced::widget::image(img.clone()).content_fit(iced::ContentFit::Contain).width(Length::Fill).height(Length::Fill)).height(Length::Fixed(540.0)).center_x(Length::Fill).into(),
                        format!("Bild · {}", fsops::human_size(*size)),
                    ),
                    Content::Svg(img) => (
                        container(iced::widget::svg(img.clone()).content_fit(iced::ContentFit::Contain).width(Length::Fill).height(Length::Fill)).height(Length::Fixed(540.0)).center_x(Length::Fill).into(),
                        format!("Vektorgrafik · {}", fsops::human_size(*size)),
                    ),
                    Content::Error(e) => (container(d.text(e.clone()).style(d.text_stil(TextArt::Gefahr))).height(Length::Fixed(540.0)).into(), "Lesefehler".to_string()),
                };
                let ext_path = path.clone();
                // Umschalter nur bei Markdown: formatiert ↔ Quelltext (auch per M oder Tab).
                let mut head = row![d.ueberschrift_roh(name)].spacing(m.abstand).align_y(iced::Alignment::Center);
                if md.is_some() {
                    let seg = |label: &'static str, which: ViewMode| flat(t(label, 12.5, if *mode == which { p.accent } else { p.text }), p, *mode == which).padding([4, 12]).on_press(Message::ViewSetMode(which));
                    head = head.push(row![seg("Formatiert", ViewMode::Rendered), seg("Quelltext", ViewMode::Source)].spacing(4));
                }
                head = head.push(Space::new().width(Length::Fill)).push(d.beschreibung(note));
                column![
                    head,
                    container(body).width(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(p.list)), border: Border { color: p.line, width: 1.0, radius: p.radius.into() }, ..Default::default() }),
                    row![
                        std_knopf("Extern öffnen", Message::OpenExternal(ext_path)),
                        Space::new().width(Length::Fill),
                        std_knopf("Bearbeiten (F4)", Message::Edit),
                        haupt_knopf("Schließen", Message::DialogCancel),
                    ]
                    .spacing(m.abstand),
                ]
                .spacing(m.abstand)
                .into()
            }
            Dialog::History => {
                let p = self.pal;
                let panel = self.panel(self.active);
                let mut list = column![].spacing(1);
                // Neueste zuerst; der aktuelle Eintrag ist hervorgehoben.
                for (i, path) in panel.hist.iter().enumerate().rev() {
                    let on = i == panel.hist_pos;
                    let label = row![icon(Icon::Folder, 14.0, p.folder), tu(path.display().to_string(), 13.0, if on { p.accent } else { p.text })].spacing(8).align_y(iced::Alignment::Center);
                    list = list.push(flat(label, p, on).width(Length::Fill).padding([4, 8]).on_press(Message::HistGo(i)));
                }
                column![
                    d.ueberschrift("Verlauf"),
                    d.beschreibung("Zuletzt besuchte Ordner dieses Panels – Klick springt hin."),
                    scrollable(list).height(Length::Fixed(320.0)).style(d.scroll_stil()),
                    row![Space::new().width(Length::Fill), haupt_knopf("Schließen", Message::DialogCancel)],
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Perms { items, mode, owner, group, recursive, has_dir, .. } => {
                use iced::widget::checkbox;
                let what = if items.len() == 1 { items[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { format!("{} Elemente", items.len()) };
                let cell = |bit: u32| checkbox(mode & bit != 0).on_toggle(move |_| Message::PermBit(bit)).style(d.checkbox_stil());
                let head = |s: &'static str| t(s, 12.0, self.pal.dim).width(Length::Fixed(90.0));
                let mut grid = column![row![t("", 12.0, self.pal.dim).width(Length::Fixed(90.0)), head("Lesen"), head("Schreiben"), head("Ausführen")]].spacing(m.abstand_klein + 2.0);
                for (name, bits) in ["Besitzer", "Gruppe", "Andere"].iter().zip(perms::GRID) {
                    grid = grid.push(row![t(*name, 13.0, self.pal.text).width(Length::Fixed(90.0)), cell(bits[0]), Space::new().width(Length::Fixed(74.0)), cell(bits[1]), Space::new().width(Length::Fixed(74.0)), cell(bits[2])].align_y(iced::Alignment::Center));
                }
                let special = row![
                    t("Besonders", 13.0, self.pal.text).width(Length::Fixed(90.0)),
                    checkbox(mode & 0o4000 != 0).label(i18n::tr("SetUID")).on_toggle(|_| Message::PermBit(0o4000)).style(d.checkbox_stil()),
                    checkbox(mode & 0o2000 != 0).label(i18n::tr("SetGID")).on_toggle(|_| Message::PermBit(0o2000)).style(d.checkbox_stil()),
                    checkbox(mode & 0o1000 != 0).label(i18n::tr("Sticky")).on_toggle(|_| Message::PermBit(0o1000)).style(d.checkbox_stil()),
                ]
                .spacing(m.abstand_gross)
                .align_y(iced::Alignment::Center);
                let field = |label: &'static str, value: &str, f: fn(String) -> Message| {
                    column![d.beschreibung(label), text_input("", value).on_input(f).size(m.schrift_normal).padding(m.eingabe_padding).style(d.eingabe_stil())].spacing(m.abstand_klein).width(Length::Fill)
                };
                let mut col = column![
                    d.ueberschrift(format!("Rechte: {what}")),
                    row![t(format!("{:04o}", mode), 15.0, self.pal.accent).font(Font::MONOSPACE), t(perms::mode_string(*mode), 15.0, self.pal.text).font(Font::MONOSPACE)].spacing(16),
                    grid,
                    special,
                    row![field("Besitzer (Name oder Nummer)", owner, Message::PermOwner), field("Gruppe", group, Message::PermGroup)].spacing(m.abstand),
                ]
                .spacing(m.abstand_gross);
                if *has_dir {
                    col = col.push(checkbox(*recursive).label(i18n::tr("Auch alle Dateien und Unterordner ändern")).on_toggle(Message::PermRecursive).style(d.checkbox_stil()));
                }
                col.push(d.beschreibung("Geändert wird nur, was du anfasst. Besitzer wechseln darf nur root."))
                    .push(d.dialog_knoepfe(std_knopf("Abbrechen", Message::DialogCancel), haupt_knopf("Übernehmen", Message::PermApply)))
                    .into()
            }
            Dialog::Trash { items, sel, confirm } => {
                let p = self.pal;
                let mut list = column![].spacing(1);
                for (i, it) in items.iter().enumerate() {
                    let on = sel[i];
                    let when = chrono::DateTime::from_timestamp(it.time_deleted, 0)
                        .map(|t| t.with_timezone(&chrono::Local).format("%d.%m.%y %H:%M").to_string())
                        .unwrap_or_default();
                    let row_content = row![
                        t(if on { "☑" } else { "☐" }, 15.0, if on { p.accent } else { p.faint }),
                        tu(it.name.to_string_lossy().into_owned(), 13.0, p.text).width(Length::FillPortion(3)),
                        tu(it.original_parent.display().to_string(), 12.0, p.dim).width(Length::FillPortion(4)),
                        t(when, 12.0, p.dim).width(Length::Fixed(110.0)),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center);
                    list = list.push(flat(row_content, p, on).width(Length::Fill).padding([4, 8]).on_press(Message::TrashToggle(i)));
                }
                let n = sel.iter().filter(|s| **s).count();
                let body: Element<'a, Message> = if items.is_empty() {
                    d.beschreibung("Der Papierkorb ist leer.").into()
                } else {
                    scrollable(list).height(Length::Fixed(340.0)).style(d.scroll_stil()).into()
                };
                let mut restore = d.knopf("Wiederherstellen", KnopfArt::Primaer);
                let mut purge = d.knopf("Endgültig löschen", KnopfArt::Standard);
                if n > 0 {
                    restore = restore.on_press(Message::TrashRestore);
                    purge = purge.on_press(Message::TrashPurge);
                }
                let mut empty = d.knopf(if *confirm { "Wirklich alles leeren?" } else { "Papierkorb leeren" }, KnopfArt::Gefaehrlich);
                if !items.is_empty() {
                    empty = empty.on_press(Message::TrashEmpty);
                }
                column![
                    d.ueberschrift("Papierkorb"),
                    d.beschreibung(format!("{} Einträge, {} gewählt – Klick wählt aus (Taste A: alle, Enter: wiederherstellen).", items.len(), n)),
                    body,
                    row![empty, Space::new().width(Length::Fill), purge, restore, std_knopf("Schließen", Message::DialogCancel)].spacing(m.abstand),
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Pack { items, name, format, dest } => {
                let p = self.pal;
                let mut fmts = row![].spacing(4);
                for f in [archive::Format::Zip, archive::Format::TarGz] {
                    fmts = fmts.push(flat(t(f.name(), 13.0, if f == *format { p.accent } else { p.text }), p, f == *format).padding([5, 14]).on_press(Message::PackFormat(f)));
                }
                let what = if items.len() == 1 { items[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { format!("{} Elemente", items.len()) };
                column![
                    d.ueberschrift(format!("Packen: {what}")),
                    d.beschreibung("Archivname (die Endung kommt automatisch dazu)"),
                    row![
                        text_input(&i18n::tr("archiv"), name).id("packname").on_input(Message::PackName).on_submit(Message::PackApply).size(m.schrift_normal).padding(m.eingabe_padding).style(d.eingabe_stil()),
                        t(format.ext(), 14.0, p.dim)
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                    fmts,
                    d.beschreibung(format!("Ziel: {}", dest.display())),
                    d.dialog_knoepfe(std_knopf("Abbrechen", Message::DialogCancel), haupt_knopf("Packen", Message::PackApply)),
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Diff { left, right, diff, top } => {
                use diff::Mark;
                let p = self.pal;
                let nm = |x: &PathBuf| x.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let green = Color::from_rgb(0.30, 0.75, 0.40);
                let red = Color::from_rgb(0.93, 0.35, 0.35);
                let amber = Color::from_rgb(0.95, 0.70, 0.20);
                // Eine Seite einer Zeile: Zeilennummer + Text, Hintergrund nach Art der Änderung.
                let cell = |side: &Option<(usize, String)>, bg: Option<Color>| -> Element<'a, Message> {
                    let (num, txt) = match side {
                        Some((n, s)) => (n.to_string(), s.clone()),
                        None => (String::new(), String::new()),
                    };
                    container(
                        row![
                            tu(num, 11.0, p.faint).font(Font::MONOSPACE).width(Length::Fixed(38.0)),
                            iced::widget::text(txt).size(12).font(Font::MONOSPACE).color(p.text).wrapping(iced::widget::text::Wrapping::None)
                        ]
                        .spacing(6),
                    )
                    .padding([0, 6])
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(17.0))
                    .clip(true)
                    .style(move |_| container::Style { background: bg.map(Background::Color), ..Default::default() })
                    .into()
                };
                let mut rows = column![];
                for r in diff.rows.iter().skip(*top).take(VIEW_LINES) {
                    let (lb, rb) = match r.mark {
                        Mark::Same => (None, None),
                        Mark::Changed => (Some(alpha(amber, 0.20)), Some(alpha(amber, 0.20))),
                        Mark::Removed => (Some(alpha(red, 0.22)), Some(alpha(p.text, 0.04))),
                        Mark::Added => (Some(alpha(p.text, 0.04)), Some(alpha(green, 0.22))),
                    };
                    rows = rows.push(row![cell(&r.left, lb), container(Space::new().width(Length::Fixed(1.0)).height(Length::Fixed(17.0))).style(move |_| container::Style { background: Some(Background::Color(p.line)), ..Default::default() }), cell(&r.right, rb)]);
                }
                let body = mouse_area(container(rows).width(Length::Fill).height(Length::Fixed(540.0)).clip(true)).on_scroll(|delta| {
                    let lines = match delta {
                        iced::mouse::ScrollDelta::Lines { y, .. } => -y * 3.0,
                        iced::mouse::ScrollDelta::Pixels { y, .. } => -y / 6.0,
                    };
                    Message::DiffMove(lines.round() as isize)
                });
                let total = diff.rows.len();
                let note = if diff.identical() {
                    "Die Dateien sind identisch.".to_string()
                } else {
                    format!("{} geändert · {} neu · {} entfernt · {} Stellen · Zeile {}–{} von {}", diff.changed, diff.added, diff.removed, diff.starts.len(), (*top + 1).min(total.max(1)), (*top + VIEW_LINES).min(total), total)
                };
                column![
                    row![d.ueberschrift_roh(format!("{}  ↔  {}", nm(left), nm(right))), Space::new().width(Length::Fill), d.beschreibung(note)].align_y(iced::Alignment::Center),
                    container(body).width(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(p.list)), border: Border { color: p.line, width: 1.0, radius: p.radius.into() }, ..Default::default() }),
                    row![
                        d.beschreibung("N / P: nächster / voriger Unterschied · Bild↑↓, Mausrad: scrollen"),
                        Space::new().width(Length::Fill),
                        std_knopf("Voriger", Message::DiffJump(false)),
                        std_knopf("Nächster", Message::DiffJump(true)),
                        haupt_knopf("Schließen", Message::DialogCancel),
                    ]
                    .spacing(m.abstand)
                    .align_y(iced::Alignment::Center),
                ]
                .spacing(m.abstand)
                .into()
            }
            Dialog::Network { proto, host, user, password, path, status, busy, mounts } => {
                let p = self.pal;
                use netmount::Proto;
                let mut protos = row![].spacing(4);
                for pr in Proto::ALLE {
                    protos = protos.push(flat(t(pr.name(), 13.0, if pr == *proto { p.accent } else { p.text }), p, pr == *proto).padding([5, 14]).on_press(Message::NetProto(pr)));
                }
                let field = |label: &'static str, ph: &'static str, value: &str, which: u8, secret: bool| {
                    column![
                        d.beschreibung(label),
                        text_input(&i18n::tr(ph), value).on_input(move |s| Message::NetField(which, s)).on_submit(Message::NetConnect).secure(secret).size(m.schrift_normal).padding(m.eingabe_padding).style(d.eingabe_stil())
                    ]
                    .spacing(m.abstand_klein)
                    .width(Length::Fill)
                };
                let host_ph = match proto {
                    Proto::Sftp => "server.example.de",
                    Proto::Ftp => "ftp.example.de",
                    Proto::Smb => "nas  (Freigabename unten bei „Pfad“)",
                    Proto::Dav => "cloud.example.de",
                };
                let path_ph = match proto {
                    Proto::Smb => "freigabe/ordner",
                    Proto::Dav => "remote.php/dav/files/name",
                    _ => "/home/name  (leer = Startordner)",
                };
                let mut list = column![].spacing(1);
                for mt in mounts {
                    let label = row![icon(Icon::Globe, 14.0, p.folder), column![tu(mt.label.clone(), 13.0, p.text), tu(mt.path.display().to_string(), 11.0, p.faint)].width(Length::Fill)]
                        .spacing(8)
                        .align_y(iced::Alignment::Center);
                    let mut r = row![flat(label, p, false).width(Length::Fill).padding([4, 8]).on_press(Message::NetGo(mt.path.clone()))];
                    if mt.gvfs {
                        r = r.push(flat(t("Trennen", 12.0, p.dim), p, false).padding([4, 10]).on_press(Message::NetUnmount(mt.path.clone())));
                    }
                    list = list.push(r);
                }
                let connected: Element<'a, Message> = if mounts.is_empty() {
                    d.beschreibung("Noch kein Netzlaufwerk verbunden.").into()
                } else {
                    scrollable(list).height(Length::Fixed(110.0)).style(d.scroll_stil()).into()
                };
                let mut saved = column![].spacing(1);
                for (i, sv) in self.net_saved.iter().enumerate() {
                    let label = row![icon(Icon::Star, 14.0, p.folder), tu(sv.label(), 13.0, p.text)].spacing(8).align_y(iced::Alignment::Center);
                    saved = saved.push(row![
                        flat(label, p, false).width(Length::Fill).padding([4, 8]).on_press(Message::NetSavedGo(i)),
                        flat(t("×", 16.0, p.dim), p, false).padding([4, 10]).on_press(Message::NetSavedRemove(i)),
                    ]);
                }
                let saved_view: Element<'a, Message> = if self.net_saved.is_empty() {
                    d.beschreibung("Noch nichts gemerkt – Eingaben ausfüllen und „Merken“ drücken.").into()
                } else {
                    scrollable(saved).height(Length::Fixed(110.0)).style(d.scroll_stil()).into()
                };
                let status_line: Element<'a, Message> = match status {
                    Some((ok, s)) => t(s.clone(), 12.0, if *ok { p.dim } else { Color::from_rgb(0.93, 0.35, 0.35) }).into(),
                    None => Space::new().height(Length::Fixed(0.0)).into(),
                };
                let go: Element<'a, Message> = if *busy { d.knopf("Verbinde …", KnopfArt::Primaer).into() } else { haupt_knopf("Verbinden", Message::NetConnect).into() };
                column![
                    d.ueberschrift("Netzwerk-Laufwerke"),
                    protos,
                    row![field("Server", host_ph, host, 0, false), field("Pfad", path_ph, path, 3, false)].spacing(m.abstand),
                    row![field("Benutzer", "leer = anonym", user, 1, false), field("Passwort", "", password, 2, true)].spacing(m.abstand),
                    status_line,
                    d.beschreibung("Gemerkt (Klick verbindet)"),
                    saved_view,
                    d.beschreibung("Verbunden"),
                    connected,
                    d.dialog_knoepfe(row![std_knopf("Schließen", Message::DialogCancel), std_knopf("Merken", Message::NetSave)].spacing(m.abstand), go),
                ]
                .spacing(m.abstand_gross)
                .width(Length::Fixed(520.0))
                .into()
            }
            Dialog::Favs => {
                let p = self.pal;
                let mut list = column![].spacing(1);
                for (i, f) in self.favs.iter().enumerate() {
                    let label = row![
                        icon(Icon::Star, 14.0, p.folder),
                        column![tu(fav::kurzname(f), 13.0, p.text), tu(f.display().to_string(), 11.0, p.faint)].width(Length::Fill)
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center);
                    list = list.push(row![
                        flat(label, p, false).width(Length::Fill).padding([4, 8]).on_press(Message::FavGo(f.clone())),
                        flat(t("×", 16.0, p.dim), p, false).padding([4, 10]).on_press(Message::FavRemove(i)),
                    ]);
                }
                let body: Element<'a, Message> = if self.favs.is_empty() {
                    d.beschreibung("Noch keine Favoriten. Mit „Aktuellen Ordner hinzufügen“ legst du den Ordner des aktiven Panels ab.").into()
                } else {
                    scrollable(list).height(Length::Fixed(300.0)).style(d.scroll_stil()).into()
                };
                column![
                    d.ueberschrift("Favoriten"),
                    body,
                    row![std_knopf("Aktuellen Ordner hinzufügen", Message::FavAdd), Space::new().width(Length::Fill), haupt_knopf("Schließen", Message::DialogCancel)],
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Help => {
                let p = self.pal;
                // Kürzel in zwei Spalten: links Dateien/Navigation, rechts Ansicht/Werkzeuge.
                let block = |title: &'static str, rows: &[(&'static str, &'static str)]| {
                    let mut c = column![d.beschreibung(title)].spacing(3);
                    for (k, v) in rows {
                        c = c.push(row![t(*k, 12.0, p.accent).font(Font::MONOSPACE).width(Length::Fixed(110.0)), t(*v, 13.0, p.text)]);
                    }
                    c.spacing(4)
                };
                let left = column![
                    block("Dateien", &[("F3", "Anzeigen / Öffnen"), ("F4", "Bearbeiten"), ("F5 / F6", "Kopieren / Verschieben"), ("F2", "Umbenennen (mehrere: Vorschau)"), ("F7", "Neuer Ordner"), ("F8 / Entf", "In den Papierkorb")]),
                    block("Markieren", &[("Leertaste", "Markieren, weiter"), ("Strg+A", "Alles"), ("Esc", "Aufheben")]),
                    block("Mehr", &[("Alt+Enter", "Rechte ändern"), ("Alt+F5 / F9", "Packen / Entpacken"), ("Alt+F6", "Konvertieren (Audio/Bild/Video)"), ("Alt+T", "Terminal hier öffnen"), ("M / Tab im Betrachter", "Markdown: formatiert ↔ Quelltext"), ("Strg+K", "Ordner vergleichen"), ("Alt+S", "Ordner synchronisieren"), ("Strg+Shift+K", "Dateien vergleichen"), ("Strg+N", "Netzwerk-Laufwerke")]),
                ]
                .spacing(m.abstand_gross)
                .width(Length::Fill);
                let right = column![
                    block("Navigation", &[("Alt+F1 / F2", "Laufwerk links / rechts"), ("Tab", "Panel wechseln"), ("Rücktaste", "Eine Ebene hoch"), ("Strg+L", "Pfad eingeben"), ("Alt+O", "Panels angleichen")]),
                    block("Werkzeuge", &[("Alt+F7", "Suchen"), ("Strg+M", "Mehrfach-Umbenennen"), ("Strg+T / W", "Tab neu / zu"), ("F10", "Menüleiste"), ("Strg+D", "Darstellung"), ("Alt+←/→", "Zurück / Vor"), ("Alt+↓", "Verlauf"), ("Strg+B", "Favoriten"), ("Tippen", "Befehlszeile")]),
                ]
                .spacing(m.abstand_gross)
                .width(Length::Fill);
                column![
                    d.ueberschrift("Tastenkürzel"),
                    row![left, right].spacing(m.abstand_gross),
                    d.beschreibung("RCommander 1.0 · iced 0.14 · GPL-3.0-or-later · nur Wayland"),
                    row![
                        d.knopf("Kaffee spendieren ☕", KnopfArt::Standard).on_press(Message::ViewLink(about::COFFEE_URL.to_string())),
                        d.knopf("Das Buch: rust-werkstatt.de", KnopfArt::Standard).on_press(Message::ViewLink(about::SITE_URL.to_string())),
                        d.beschreibung("RCommander gefällt dir? Unterstütze die Entwicklung oder lies mehr über Rust."),
                    ]
                    .spacing(m.abstand)
                    .align_y(iced::Alignment::Center),
                    row![Space::new().width(Length::Fill), haupt_knopf("Schließen", Message::DialogCancel)],
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Multi { items, set } => {
                use iced::widget::radio;
                use multirename::CaseMode;
                let p = self.pal;
                let names: Vec<String> = items.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
                let new = multirename::preview(&names, set);
                let problems = multirename::check(items, &new);
                let bad = problems.iter().filter(|x| x.is_some()).count();
                let field = |label: &'static str, value: &str, f: MultiField| {
                    column![
                        d.beschreibung(label),
                        text_input("", value).on_input(move |s| Message::MultiField(f, s)).size(m.schrift_normal).padding(m.eingabe_padding).style(d.eingabe_stil())
                    ]
                    .spacing(m.abstand_klein)
                    .width(Length::Fill)
                };
                let mask = column![
                    d.beschreibung("Maske  –  [N] Name, [E] Endung, [C] Zähler"),
                    text_input("", &set.mask)
                        .id(iced::widget::Id::new("multimask"))
                        .on_input(|s| Message::MultiField(MultiField::Mask, s))
                        .on_submit(Message::MultiApply)
                        .size(m.schrift_normal)
                        .padding(m.eingabe_padding)
                        .style(d.eingabe_stil())
                ]
                .spacing(m.abstand_klein);
                let case_radio = |label: &'static str, c: CaseMode| radio(i18n::tr(label), c, Some(set.case), Message::MultiCase).size(16).text_size(m.schrift_normal).style(d.radio_stil());
                let mut list = column![].spacing(1);
                for (i, (old, nw)) in names.iter().zip(&new).enumerate() {
                    let (col_new, note) = match &problems[i] {
                        Some(why) => (p.marked, format!("  ({why})")),
                        None if old != nw => (p.text, String::new()),
                        None => (p.faint, String::new()),
                    };
                    list = list.push(
                        row![
                            tu(old.clone(), 13.0, p.dim).width(Length::FillPortion(1)),
                            t("→", 13.0, p.faint),
                            tu(format!("{nw}{note}"), 13.0, col_new).width(Length::FillPortion(1)),
                        ]
                        .spacing(10)
                        .padding([2, 8]),
                    );
                }
                let ok = if bad > 0 { d.knopf("Umbenennen", KnopfArt::Primaer) } else { d.knopf("Umbenennen", KnopfArt::Primaer).on_press(Message::MultiApply) };
                column![
                    d.ueberschrift(format!("{} Dateien umbenennen", items.len())),
                    mask,
                    row![field("Suchen", &set.find, MultiField::Find), field("Ersetzen durch", &set.replace, MultiField::Replace), field("Zähler ab", &set.start, MultiField::Start).width(Length::Fixed(90.0)), field("Stellen", &set.digits, MultiField::Digits).width(Length::Fixed(80.0))].spacing(m.abstand),
                    row![case_radio("Schreibweise unverändert", CaseMode::Keep), case_radio("klein", CaseMode::Lower), case_radio("GROSS", CaseMode::Upper)].spacing(m.abstand_gross),
                    d.beschreibung(if bad > 0 { format!("{bad} Konflikt(e) – so geht es nicht.") } else { "Vorschau (alt → neu)".to_string() }),
                    scrollable(list).height(Length::Fixed(220.0)).style(d.scroll_stil()),
                    d.dialog_knoepfe(std_knopf("Abbrechen", Message::DialogCancel), ok),
                ]
                .spacing(m.abstand)
                .into()
            }
            Dialog::Search { root, name, content, state } => {
                let running = matches!(state, SearchState::Running(_));
                let mut col = column![
                    d.ueberschrift("Dateien suchen"),
                    d.beschreibung(format!("In {} und allen Unterordnern", root.display())),
                    text_input(&i18n::tr("Name, z. B. *.txt oder Rechnung"), name)
                        .id(iced::widget::Id::new("searchname"))
                        .on_input(Message::SearchName)
                        .on_submit(Message::SearchStart)
                        .size(m.schrift_normal)
                        .padding(m.eingabe_padding)
                        .style(d.eingabe_stil()),
                    text_input(&i18n::tr("Text im Dateiinhalt (optional)"), content)
                        .on_input(Message::SearchContent)
                        .on_submit(Message::SearchStart)
                        .size(m.schrift_normal)
                        .padding(m.eingabe_padding)
                        .style(d.eingabe_stil()),
                ]
                .spacing(m.abstand);
                match state {
                    SearchState::Running(_) => col = col.push(d.beschreibung("Suche läuft …")),
                    SearchState::Done { hits, truncated } => {
                        let p = self.pal;
                        let mut list = column![].spacing(1);
                        for h in hits {
                            let rel = h.path.strip_prefix(root).unwrap_or(&h.path).to_string_lossy().into_owned();
                            let ic = if h.is_dir { icon(Icon::Folder, 14.0, p.folder) } else { icon(Icon::File, 14.0, p.dim) };
                            list = list.push(flat(row![ic, tu(rel, 13.0, p.text)].spacing(8).align_y(iced::Alignment::Center), p, false).width(Length::Fill).padding([3, 8]).on_press(Message::SearchGoto(h.path.clone())));
                        }
                        let summary = match (hits.len(), truncated) {
                            (0, _) => "Nichts gefunden.".to_string(),
                            (n, true) => format!("{n} Treffer, die Suche wurde hier gestoppt (zu viele). Bitte eingrenzen."),
                            (n, false) => format!("{n} Treffer – Klick springt zur Datei."),
                        };
                        col = col.push(d.beschreibung(summary));
                        if !hits.is_empty() {
                            col = col.push(scrollable(list).height(Length::Fixed(260.0)).style(d.scroll_stil()));
                        }
                    }
                    SearchState::Form => {}
                }
                let go = if running { haupt_knopf("Suche läuft …", Message::DialogCancel) } else { haupt_knopf("Suchen", Message::SearchStart) };
                col.push(d.dialog_knoepfe(std_knopf(if running { "Abbrechen" } else { "Schließen" }, Message::DialogCancel), go)).spacing(m.abstand_gross).into()
            }
            Dialog::Cmd { cmd, out } => {
                // Ausgabe auf 60 Zeilen begrenzen, damit der Dialog nicht aus dem Fenster wächst.
                let body = match out {
                    Some(t) => t.lines().take(60).collect::<Vec<_>>().join("\n"),
                    None if cmd.starts_with("Packen: ") || cmd.starts_with("Entpacken: ") => "Läuft …".to_string(),
                    None => "Läuft noch … (GUI-Programme laufen im Hintergrund weiter)".to_string(),
                };
                column![
                    // „$“ nur bei echten Shell-Befehlen; Pack-/Entpack-Meldungen nutzen denselben Dialog.
                    d.ueberschrift(if cmd.starts_with("Packen: ") || cmd.starts_with("Entpacken: ") { cmd.clone() } else { format!("$ {cmd}") }),
                    scrollable(container(iced::widget::text(body).size(12).font(Font::MONOSPACE)).padding(8)).height(Length::Fixed(260.0)),
                    row![Space::new().width(Length::Fill), haupt_knopf("Schließen", Message::DialogCancel)],
                ]
                .spacing(m.abstand_gross)
                .into()
            }
            Dialog::Sync { left, right, panel_pair, selected_pair, use_selected, mode, include_hidden, delete_extra, filter, deep, excludes, confirm, phase } => {
                use iced::widget::checkbox;
                let p = self.pal;
                let busy = matches!(phase, SyncPhase::Scanning { .. } | SyncPhase::Running { .. });
                // Harmonische Semantik-Farben passend zum aktiven Look (NC-Style, Breeze, Adwaita, Fluent).
                let col_left = d.farben.erfolg;
                let col_right = p.accent;
                let col_danger = d.farben.gefahr;
                let col_warn = d.farben.warnung;

                // Kopfzeile mit beiden Wurzelpfaden.
                let path_chip = |tag: String, accent: Color, path: &PathBuf| -> Element<'a, Message> {
                    let full = path.display().to_string();
                    let chip = container(
                        row![
                            t(tag, 11.0, accent).font(weight(font::Weight::Semibold)),
                            tu(shorten_middle(&full, 44), 12.0, p.text).font(Font::MONOSPACE),
                        ]
                        .spacing(6)
                        .align_y(iced::Alignment::Center),
                    )
                    .padding([4, 8])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(p.field)),
                        border: Border { color: alpha(accent, 0.55), width: 1.0, radius: p.radius.into() },
                        ..Default::default()
                    });
                    // Der volle Pfad steht im Tooltip, die Mitte langer Pfade wird nur in der Anzeige gekürzt.
                    container(tooltip(chip, container(tu(full, 11.5, p.text).font(Font::MONOSPACE)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)), tooltip::Position::Bottom))
                        .width(Length::FillPortion(1))
                        .into()
                };
                let (tag_l, tag_r, arrow, arrow_col) = match mode {
                    sync::Mode::Both => ("Links".to_string(), "Rechts".to_string(), "↔", p.dim),
                    sync::Mode::LeftToRight => ("QUELLE · Links".to_string(), "ZIEL · Rechts".to_string(), "→", col_left),
                    sync::Mode::RightToLeft => ("ZIEL · Links".to_string(), "QUELLE · Rechts".to_string(), "←", col_right),
                };
                let head_paths = row![path_chip(tag_l, col_left, left), t(arrow, 22.0, arrow_col).font(weight(font::Weight::Bold)), path_chip(tag_r, col_right, right)]
                    .spacing(8)
                    .align_y(iced::Alignment::Center);

                // Titelzeile; wenn sowohl geöffnete Panels als auch angewählte Unterordner gültig sind,
                // lässt sich der Umfang hier mit einem Klick umschalten.
                let mut title_row = row![icon(Icon::Sync, 18.0, p.accent), d.ueberschrift("Verzeichnisse synchronisieren")]
                    .spacing(8)
                    .align_y(iced::Alignment::Center);
                if panel_pair.is_some()
                    && let Some((sl, sr)) = selected_pair
                {
                    let sn_l = shorten(&fav::kurzname(sl), 14);
                    let sn_r = shorten(&fav::kurzname(sr), 14);
                    let mut b_panels = flat(t("Geöffnete Panels", 11.5, if !*use_selected { p.accent } else { p.dim }), p, !*use_selected).padding([3, 9]);
                    let mut b_sel = flat(t(format!("Gewählte Ordner ({sn_l} ↔ {sn_r})"), 11.5, if *use_selected { p.accent } else { p.dim }), p, *use_selected).padding([3, 9]);
                    if !busy {
                        b_panels = b_panels.on_press(Message::SyncScope(false));
                        b_sel = b_sel.on_press(Message::SyncScope(true));
                    }
                    title_row = title_row.push(Space::new().width(Length::Fill)).push(b_panels).push(b_sel);
                }

                // Modus-Auswahl + Optionen kompakt in einer Zeile.
                let mut modes = row![].spacing(6).align_y(iced::Alignment::Center);
                for mo in sync::Mode::ALLE {
                    let on = mo == *mode;
                    let mut b = flat(t(mo.name(), 12.5, if on { p.accent } else { p.text }), p, on).padding([5, 11]);
                    if !busy {
                        b = b.on_press(Message::SyncMode(mo));
                    }
                    modes = modes.push(b);
                }
                modes = modes.push(Space::new().width(Length::Fill));
                modes = modes.push(
                    checkbox(*include_hidden)
                        .label(i18n::tr("Versteckte"))
                        .text_size(m.schrift_klein)
                        .style(d.checkbox_stil())
                        .on_toggle_maybe((!busy).then_some(Message::SyncHidden)),
                );
                let mut col = column![title_row, head_paths, modes].spacing(m.abstand);
                // Erklärzeile: Richtung und Löschverhalten im Klartext; die Lösch-Option gehört zu den Spiegel-Modi.
                if *mode != sync::Mode::Both {
                    let (src, dst) = if *mode == sync::Mode::LeftToRight { ("links", "rechts") } else { ("rechts", "links") };
                    let del_label = format!("Dateien löschen, die nur {dst} existieren (Papierkorb)");
                    let copy_rule = format!("Kopiert wird nur, was {dst} fehlt oder dort älter ist; neuere Dateien auf {dst} bleiben unberührt.");
                    let note = if *delete_extra {
                        (format!("Quelle ist {src}. {copy_rule} Was nur {dst} liegt, kommt in den Papierkorb."), col_danger)
                    } else {
                        (format!("Quelle ist {src}. {copy_rule} Was nur {dst} liegt, bleibt unverändert."), p.dim)
                    };
                    col = col.push(
                        row![
                            checkbox(*delete_extra)
                                .label(i18n::tr(del_label))
                                .text_size(m.schrift_normal)
                                .style(d.checkbox_stil())
                                .on_toggle_maybe((!busy).then_some(Message::SyncDeleteExtra)),
                            Space::new().width(Length::Fill),
                        ]
                        .align_y(iced::Alignment::Center),
                    );
                    col = col.push(t(note.0, 11.5, note.1));
                }

                // Ausschlüsse (z. B. Rusts `target/`) und gründlicher Vergleich.
                let mut excl_row = row![t("Ausschließen:", 12.0, p.dim)].spacing(6).align_y(iced::Alignment::Center);
                for (i, (name, desc)) in syncprofile::PRESETS.iter().enumerate() {
                    let on = excludes.preset(i);
                    let mut b = flat(t(*name, 12.0, if on { p.accent } else { p.dim }), p, on).padding([3, 8]);
                    if !busy {
                        b = b.on_press(Message::SyncPreset(i));
                    }
                    excl_row = excl_row.push(tooltip(b, container(t(*desc, 11.5, p.text)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)), tooltip::Position::Bottom));
                }
                let mut custom = text_input(&i18n::tr("weitere Muster, z. B. *.tmp, build/ (Enter = neu vergleichen)"), &excludes.custom).size(m.schrift_klein).padding(m.eingabe_padding).style(d.eingabe_stil());
                if !busy {
                    custom = custom.on_input(Message::SyncExcludeInput).on_submit(Message::SyncRescan);
                }
                excl_row = excl_row.push(custom.width(Length::Fill));
                excl_row = excl_row.push(
                    tooltip(
                        checkbox(*deep).label(i18n::tr("Gründlich")).text_size(m.schrift_klein).style(d.checkbox_stil()).on_toggle_maybe((!busy).then_some(Message::SyncDeep)),
                        container(t("Auch bei gleicher Größe und Zeit den Inhalt vergleichen (langsamer, findet stille Beschädigungen)", 11.5, p.text)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                        tooltip::Position::Bottom,
                    ),
                );
                col = col.push(excl_row);

                let (body, actions): (Element<'a, Message>, Element<'a, Message>) = match phase {
                    SyncPhase::Scanning { snap, .. } => {
                        // Schritt 1 (Einlesen): Gesamtmenge unbekannt → pendelnder Balken. Schritt 2 (Vergleich): echter Fortschritt.
                        let (title, frac) = if snap.total > 0 {
                            (format!("Vergleiche Einträge … {} von {}", fsops::thousands(snap.compared.min(snap.total) as u64), fsops::thousands(snap.total as u64)), (snap.compared as f32 / snap.total as f32).clamp(0.0, 1.0))
                        } else {
                            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) % 1600;
                            let ping = if ms < 800 { ms as f32 / 800.0 } else { (1600 - ms) as f32 / 800.0 };
                            ("Lese Verzeichnisse inklusive Unterverzeichnisse …".to_string(), 0.08 + 0.92 * ping)
                        };
                        let body = container(
                            column![
                                row![icon(Icon::Sync, 16.0, p.accent), d.beschreibung(title)].spacing(8).align_y(iced::Alignment::Center),
                                progress_bar(0.0..=1.0, frac).girth(8).style(d.fortschritt_stil()),
                                t(format!("Links: {} Einträge   ·   Rechts: {} Einträge", fsops::thousands(snap.left as u64), fsops::thousands(snap.right as u64)), 13.0, p.text),
                            ]
                            .spacing(12)
                            .width(Length::Fill)
                            .align_x(iced::Alignment::Center),
                        )
                        .padding(20)
                        .width(Length::Fill)
                        .height(Length::Fixed(340.0))
                        .center_x(Length::Fill)
                        .center_y(Length::Fixed(340.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(p.list)),
                            border: Border { color: p.line, width: 1.0, radius: p.radius.into() },
                            ..Default::default()
                        })
                        .into();
                        let actions = row![Space::new().width(Length::Fill), std_knopf("Abbrechen", Message::DialogCancel)].into();
                        (body, actions)
                    }
                    SyncPhase::Running { progress, .. } => {
                        let frac = if progress.total_bytes > 0 {
                            (progress.done_bytes as f32 / progress.total_bytes as f32).clamp(0.0, 1.0)
                        } else if progress.total_items > 0 {
                            (progress.done_items as f32 / progress.total_items as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let detail = if progress.total_bytes > 0 {
                            format!(
                                "{} von {} Elementen  ·  {} von {}",
                                progress.done_items,
                                progress.total_items,
                                fsops::human_size(progress.done_bytes),
                                fsops::human_size(progress.total_bytes),
                            )
                        } else {
                            format!("{} von {} Elementen", progress.done_items, progress.total_items)
                        };
                        let body = container(
                            column![
                                d.text("Synchronisiere …"),
                                progress_bar(0.0..=1.0, frac).girth(8).style(d.fortschritt_stil()),
                                d.beschreibung(detail),
                                tu(shorten(&progress.current, 88), 12.0, p.dim).font(Font::MONOSPACE),
                            ]
                            .width(Length::Fill)
                            .spacing(m.abstand),
                        )
                        .padding(20)
                        .width(Length::Fill)
                        .height(Length::Fixed(340.0))
                        .center_y(Length::Fixed(340.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(p.list)),
                            border: Border { color: p.line, width: 1.0, radius: p.radius.into() },
                            ..Default::default()
                        })
                        .into();
                        let actions = row![Space::new().width(Length::Fill), std_knopf("Abbrechen", Message::DialogCancel)].into();
                        (body, actions)
                    }
                    SyncPhase::Ready { entries, status } => {
                        // `sum`: Kategorie-Zähler (alle Einträge); `run`: was beim Start wirklich passiert (nur Sichtbares).
                        let sum = sync::summarize(entries);
                        let run = sync::summarize_filtered(entries, Some(filter));
                        let allow_delete = *mode != sync::Mode::Both;

                        // Kategorie-Filter-Leiste im FreeFileSync-Stil (klickbar mit Live-Zählern).
                        let filter_btn = |ic: Icon, label: &'static str, count: usize, on: bool, accent: Color, kind: SyncFilterKind| -> Element<'a, Message> {
                            let fg = if on { accent } else { p.faint };
                            button(
                                row![
                                    icon(ic, 13.0, fg),
                                    t(format!("{label} ({count})"), 11.5, if on { p.text } else { p.faint }).font(weight(if on { font::Weight::Semibold } else { font::Weight::Normal })),
                                ]
                                .spacing(5)
                                .align_y(iced::Alignment::Center),
                            )
                            .padding([4, 8])
                            .on_press(Message::SyncFilter(kind))
                            .style(move |_t, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                let bg = if on {
                                    alpha(accent, if hov { 0.24 } else { 0.16 })
                                } else if hov {
                                    alpha(p.text, 0.08)
                                } else {
                                    alpha(p.text, 0.03)
                                };
                                button::Style {
                                    background: Some(Background::Color(bg)),
                                    text_color: fg,
                                    border: Border {
                                        color: if on { alpha(accent, 0.55) } else { alpha(p.line, 0.6) },
                                        width: 1.0,
                                        radius: p.radius.into(),
                                    },
                                    ..Default::default()
                                }
                            })
                            .into()
                        };

                        let mut filter_bar = row![
                            filter_btn(Icon::Plus, "Nur links", sum.only_left, filter.only_left, col_left, SyncFilterKind::OnlyLeft),
                            filter_btn(Icon::ArrowRight, "Links neuer", sum.left_newer, filter.left_newer, col_left, SyncFilterKind::LeftNewer),
                            filter_btn(Icon::ArrowLeft, "Rechts neuer", sum.right_newer, filter.right_newer, col_right, SyncFilterKind::RightNewer),
                            filter_btn(Icon::Plus, "Nur rechts", sum.only_right, filter.only_right, col_right, SyncFilterKind::OnlyRight),
                        ]
                        .spacing(5)
                        .align_y(iced::Alignment::Center);
                        if sum.conflicts > 0 {
                            filter_bar = filter_bar.push(filter_btn(Icon::Alert, "Konflikte", sum.conflicts, filter.conflicts, col_warn, SyncFilterKind::Conflicts));
                        }
                        filter_bar = filter_bar.push(filter_btn(Icon::Equal, "Identisch", sum.equal, filter.equal, p.dim, SyncFilterKind::Equal));
                        col = col.push(t("Kategorien – nur eingeschaltete werden angezeigt und synchronisiert:", 11.5, p.dim));
                        col = col.push(filter_bar);

                        // Aktions-Bilanz: genau das, was „Synchronisieren" ausführt (nur sichtbare Kategorien), getrennt nach Dateien/Ordnern.
                        let cnt = |total: usize, dirs: usize| -> String {
                            match (total - dirs, dirs) {
                                (f, 0) => format!("{f} Dateien"),
                                (0, d) => format!("{d} Ordner"),
                                (f, d) => format!("{f} Dateien + {d} Ordner"),
                            }
                        };
                        let mut plan_bar = row![t("Beim Start:", 11.5, p.dim).font(weight(font::Weight::Semibold))].spacing(12).align_y(iced::Alignment::Center);
                        plan_bar = plan_bar.push(
                            row![
                                icon(Icon::ArrowRight, 13.0, col_left),
                                t(format!("links → rechts: {} ({})", cnt(run.to_right, run.to_right_dirs), fsops::human_size(run.to_right_bytes)), 11.5, if run.to_right > 0 { p.text } else { p.faint }),
                            ]
                            .spacing(4)
                            .align_y(iced::Alignment::Center),
                        );
                        plan_bar = plan_bar.push(
                            row![
                                icon(Icon::ArrowLeft, 13.0, col_right),
                                t(format!("rechts → links: {} ({})", cnt(run.to_left, run.to_left_dirs), fsops::human_size(run.to_left_bytes)), 11.5, if run.to_left > 0 { p.text } else { p.faint }),
                            ]
                            .spacing(4)
                            .align_y(iced::Alignment::Center),
                        );
                        if run.delete_right + run.delete_left > 0 {
                            let mut parts = Vec::new();
                            if run.delete_right > 0 {
                                parts.push(format!("rechts {}", cnt(run.delete_right, run.delete_right_dirs)));
                            }
                            if run.delete_left > 0 {
                                parts.push(format!("links {}", cnt(run.delete_left, run.delete_left_dirs)));
                            }
                            plan_bar = plan_bar.push(
                                row![icon(Icon::Trash, 13.0, col_danger), t(format!("Papierkorb: {}", parts.join(", ")), 11.5, col_danger)]
                                    .spacing(4)
                                    .align_y(iced::Alignment::Center),
                            );
                        }
                        if run.ignored > 0 {
                            plan_bar = plan_bar.push(
                                row![icon(Icon::Ban, 13.0, p.dim), t(format!("{} ignoriert", run.ignored), 11.5, p.dim)].spacing(4).align_y(iced::Alignment::Center),
                            );
                        }
                        col = col.push(plan_bar);
                        // Warnhinweis, wenn ausgeblendete Kategorien eigentlich Aktionen hätten: diese laufen NICHT mit.
                        let hidden_actions = sync::summarize(entries).active_actions().saturating_sub(run.active_actions());
                        if hidden_actions > 0 {
                            col = col.push(t(format!("⚠ {hidden_actions} Einträge in ausgeblendeten Kategorien werden NICHT synchronisiert."), 11.5, col_warn));
                        }

                        if let Some((ok, msg)) = status {
                            let st_col = if *ok { col_left } else { col_danger };
                            col = col.push(
                                container(t(msg.clone(), 12.5, st_col))
                                    .padding([5, 10])
                                    .width(Length::Fill)
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(alpha(st_col, 0.12))),
                                        border: Border { color: alpha(st_col, 0.4), width: 1.0, radius: p.radius.into() },
                                        ..Default::default()
                                    }),
                            );
                        }

                        // Sichtbare Einträge filtern (auf max. 500 gerenderte Zeilen begrenzen).
                        let visible: Vec<(usize, &sync::Entry)> = entries
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| filter.matches(e))
                            .collect();
                        let total_visible = visible.len();
                        let any_diff = entries.iter().any(|e| e.reason != sync::Reason::Equal);

                        let table: Element<'a, Message> = if visible.is_empty() {
                            let empty_msg = if !any_diff {
                                "Beide Verzeichnisse (inkl. Unterverzeichnisse) sind identisch."
                            } else {
                                "Keine Einträge für die aktuell gewählten Kategorie-Filter."
                            };
                            container(
                                row![icon(if !any_diff { Icon::Equal } else { Icon::Sync }, 18.0, col_left), t(empty_msg, 13.5, p.text)]
                                    .spacing(10)
                                    .align_y(iced::Alignment::Center),
                            )
                            .padding(24)
                            .width(Length::Fill)
                            .height(Length::Fixed(300.0))
                            .center_x(Length::Fill)
                            .center_y(Length::Fixed(300.0))
                            .style(move |_| container::Style {
                                background: Some(Background::Color(p.list)),
                                border: Border { color: p.line, width: 1.0, radius: p.radius.into() },
                                ..Default::default()
                            })
                            .into()
                        } else {
                            let mid_w = if allow_delete { 172.0 } else { 142.0 };
                            let head_row = container(
                                row![
                                    t("Linkes Verzeichnis", 11.5, col_left).font(weight(font::Weight::Semibold)).width(Length::FillPortion(1)),
                                    t("Aktion (→ / ⊘ / ←)", 11.5, p.dim).width(Length::Fixed(mid_w)).align_x(iced::alignment::Horizontal::Center),
                                    t("Rechtes Verzeichnis", 11.5, col_right).font(weight(font::Weight::Semibold)).width(Length::FillPortion(1)),
                                ]
                                .spacing(10)
                                .align_y(iced::Alignment::Center),
                            )
                            .padding([6, 10])
                            .width(Length::Fill)
                            .style(panel_style(p.bar, Color::TRANSPARENT, 0.0));

                            let badge = |txt: String, col_fg: Color| {
                                container(t(txt, 10.0, col_fg).font(weight(font::Weight::Bold)))
                                    .padding([1, 5])
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(alpha(col_fg, 0.18))),
                                        border: Border { color: alpha(col_fg, 0.45), width: 1.0, radius: p.radius.into() },
                                        ..Default::default()
                                    })
                            };

                            let side_cell = |e: &sync::Entry, is_left: bool, dimmed: bool| -> Element<'a, Message> {
                                let present = if is_left { e.has_left() } else { e.has_right() };
                                if !present {
                                    return container(t("—", 12.0, p.faint))
                                        .width(Length::FillPortion(1))
                                        .padding([0, 4])
                                        .into();
                                }
                                let is_winner = (is_left && matches!(e.reason, sync::Reason::OnlyLeft | sync::Reason::LeftNewer))
                                    || (!is_left && matches!(e.reason, sync::Reason::OnlyRight | sync::Reason::RightNewer));
                                let win_col = if is_left { col_left } else { col_right };
                                let ic = if e.is_dir {
                                    icon(Icon::Folder, 14.0, if dimmed { p.faint } else { p.folder })
                                } else {
                                    icon(Icon::File, 14.0, if dimmed { p.faint } else if is_winner { win_col } else { p.dim })
                                };
                                let rel_txt = shorten_middle(&e.rel.display().to_string(), 40);
                                let mut top = row![
                                    ic,
                                    tu(rel_txt, 12.5, if dimmed { p.faint } else if is_winner { p.text } else { p.dim })
                                        .font(weight(if is_winner && !dimmed { font::Weight::Semibold } else { font::Weight::Normal })),
                                ]
                                .spacing(6)
                                .align_y(iced::Alignment::Center);

                                // Klares NEU / NEUER-Badge auf der aktuelleren Seite (FreeFileSync-Prinzip).
                                if !dimmed {
                                    if is_left && e.reason == sync::Reason::OnlyLeft {
                                        top = top.push(badge("NEU".into(), col_left));
                                    } else if !is_left && e.reason == sync::Reason::OnlyRight {
                                        top = top.push(badge("NEU".into(), col_right));
                                    } else if is_left && e.reason == sync::Reason::LeftNewer {
                                        let lbl = e.newer_diff_label().map(|dt| format!("NEUER {dt}")).unwrap_or_else(|| "NEUER".into());
                                        top = top.push(badge(lbl, col_left));
                                    } else if !is_left && e.reason == sync::Reason::RightNewer {
                                        let lbl = e.newer_diff_label().map(|dt| format!("NEUER {dt}")).unwrap_or_else(|| "NEUER".into());
                                        top = top.push(badge(lbl, col_right));
                                    }
                                }

                                let (size, mtime) = if is_left { (e.left_size, e.left_mtime) } else { (e.right_size, e.right_mtime) };
                                let meta_txt = if e.is_dir {
                                    "<DIR>".to_string()
                                } else {
                                    let sz = size.map(fsops::human_size).unwrap_or_default();
                                    let dt = fsops::format_date(mtime);
                                    if dt.is_empty() { sz } else { format!("{sz}  ·  {dt}") }
                                };
                                let meta_col = if dimmed { p.faint } else if is_winner { p.dim } else { p.faint };
                                column![top, t(meta_txt, 11.0, meta_col)].spacing(2).width(Length::FillPortion(1)).into()
                            };

                            // Einzelner direkter Aktionsknopf (→, ⊘, ←, 🗑) mit klarem Aktiv-Zustand.
                            let act_btn = |idx: usize, ic: Icon, tip: &'static str, target: sync::Action, active: bool, enabled: bool, col_on: Color| -> Element<'a, Message> {
                                let ic_col = if active { col_on } else if enabled { p.dim } else { alpha(p.faint, 0.35) };
                                let mut b = button(icon(ic, 14.0, ic_col))
                                    .padding([5, 7])
                                    .style(move |_t, st| {
                                        let hov = enabled && matches!(st, button::Status::Hovered);
                                        let bg = if active {
                                            Some(alpha(col_on, 0.22))
                                        } else if hov {
                                            Some(alpha(p.text, 0.12))
                                        } else {
                                            None
                                        };
                                        button::Style {
                                            background: bg.map(Background::Color),
                                            text_color: ic_col,
                                            border: Border {
                                                color: if active { col_on } else if enabled { alpha(p.line, 0.55) } else { Color::TRANSPARENT },
                                                width: if active { 1.5 } else { 1.0 },
                                                radius: p.radius.into(),
                                            },
                                            ..Default::default()
                                        }
                                    });
                                if enabled {
                                    b = b.on_press(Message::SyncSetAction(idx, target));
                                }
                                tooltip(
                                    b,
                                    container(t(tip, 11.5, p.text)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                                    tooltip::Position::Top,
                                )
                                .into()
                            };

                            let mut rows = Column::new().spacing(1);
                            for (row_no, (idx, e)) in visible.into_iter().take(500).enumerate() {
                                let is_ignored = e.reason != sync::Reason::Equal && e.action == sync::Action::Skip;
                                let can_r = e.can_action(sync::Action::CopyRight, allow_delete);
                                let can_l = e.can_action(sync::Action::CopyLeft, allow_delete);
                                let can_skip = e.reason != sync::Reason::Equal;
                                let del_target = if e.can_action(sync::Action::DeleteRight, allow_delete) {
                                    Some((sync::Action::DeleteRight, "Rechts in Papierkorb löschen"))
                                } else if e.can_action(sync::Action::DeleteLeft, allow_delete) {
                                    Some((sync::Action::DeleteLeft, "Links in Papierkorb löschen"))
                                } else {
                                    None
                                };

                                let mut mid_btns = row![
                                    act_btn(idx, Icon::ArrowRight, "Nach rechts kopieren", sync::Action::CopyRight, e.action == sync::Action::CopyRight, can_r, col_left),
                                    act_btn(idx, Icon::Ban, "Ignorieren (nichts tun)", sync::Action::Skip, is_ignored, can_skip, col_danger),
                                    act_btn(idx, Icon::ArrowLeft, "Nach links kopieren", sync::Action::CopyLeft, e.action == sync::Action::CopyLeft, can_l, col_right),
                                ]
                                .spacing(4)
                                .align_y(iced::Alignment::Center);
                                if let Some((dt, dtip)) = del_target {
                                    mid_btns = mid_btns.push(act_btn(idx, Icon::Trash, dtip, dt, e.action == dt, true, col_danger));
                                }

                                let (hint_txt, hint_col) = match e.action {
                                    sync::Action::CopyRight => ("→ nach rechts", col_left),
                                    sync::Action::CopyLeft => ("← nach links", col_right),
                                    sync::Action::DeleteRight => ("rechts löschen", col_danger),
                                    sync::Action::DeleteLeft => ("links löschen", col_danger),
                                    sync::Action::Skip => match e.reason {
                                        sync::Reason::Equal => ("identisch", p.faint),
                                        sync::Reason::DifferentSize => ("Konflikt: Größe", col_warn),
                                        sync::Reason::DifferentContent => ("Konflikt: Inhalt", col_warn),
                                        sync::Reason::TypeMismatch => ("Konflikt: Datei/Ordner", col_warn),
                                        sync::Reason::NameClash => ("Namenskollision (FAT)", col_warn),
                                        sync::Reason::NameInvalid => ("Name auf FAT unzulässig", col_warn),
                                        sync::Reason::LeftNewer | sync::Reason::RightNewer if *mode != sync::Mode::Both => ("Ziel neuer – bleibt", p.dim),
                                        _ => ("ignoriert", col_danger),
                                    },
                                };

                                let mid_col = column![mid_btns, t(hint_txt, 10.0, hint_col)]
                                    .spacing(2)
                                    .width(Length::Fixed(mid_w))
                                    .align_x(iced::Alignment::Center);

                                let row_bg = if row_no % 2 == 1 { Some(alpha(p.text, 0.03)) } else { None };
                                let line = row![side_cell(e, true, is_ignored), mid_col, side_cell(e, false, is_ignored)]
                                    .spacing(10)
                                    .align_y(iced::Alignment::Center);
                                rows = rows.push(
                                    container(line)
                                        .padding([5, 10])
                                        .width(Length::Fill)
                                        .style(move |_| container::Style { background: row_bg.map(Background::Color), ..Default::default() }),
                                );
                            }
                            if total_visible > 500 {
                                rows = rows.push(container(t(format!("… und {} weitere Einträge (werden alle mit synchronisiert)", total_visible - 500), 11.5, p.faint)).padding([6, 10]));
                            }
                            container(column![
                                head_row,
                                hline(p.line),
                                scrollable(rows).height(Length::Fixed(262.0)).style(d.scroll_stil()),
                            ])
                            .width(Length::Fill)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(p.list)),
                                border: Border { color: p.line, width: 1.0, radius: p.radius.into() },
                                ..Default::default()
                            })
                            .into()
                        };

                        let active = run.active_actions();
                        let run_label = if *confirm { format!("Ja, jetzt ausführen ({active})") } else if active > 0 { format!("Synchronisieren ({active})") } else { "Synchronisieren".into() };
                        let mut run_btn = button(text(run_label).size(m.schrift_normal)).padding(m.knopf_padding).style(d.knopf_stil(KnopfArt::Primaer));
                        if active > 0 {
                            run_btn = run_btn.on_press(Message::SyncRun);
                        }
                        let mut buttons = row![
                            std_knopf("Neu vergleichen", Message::SyncRescan),
                            std_knopf("Plan speichern", Message::SyncExportPlan),
                            std_knopf("Verlauf", Message::SyncShowHistory),
                            Space::new().width(Length::Fill),
                        ]
                        .spacing(m.abstand)
                        .align_y(iced::Alignment::Center);
                        if *confirm {
                            buttons = buttons.push(std_knopf("Zurück", Message::SyncConfirmBack));
                        } else {
                            buttons = buttons.push(std_knopf("Schließen", Message::DialogCancel));
                        }
                        buttons = buttons.push(run_btn);
                        // Bestätigung: genau sagen, was gleich passiert.
                        let actions: Element<'a, Message> = if *confirm {
                            let mut what = Vec::new();
                            if run.to_right > 0 {
                                what.push(format!("{} nach rechts kopieren ({})", run.to_right, fsops::human_size(run.to_right_bytes)));
                            }
                            if run.to_left > 0 {
                                what.push(format!("{} nach links kopieren ({})", run.to_left, fsops::human_size(run.to_left_bytes)));
                            }
                            if run.delete_right > 0 {
                                what.push(format!("{} rechts in den Papierkorb", run.delete_right));
                            }
                            if run.delete_left > 0 {
                                what.push(format!("{} links in den Papierkorb", run.delete_left));
                            }
                            let warn = container(t(format!("Wirklich starten? {}.", what.join(", ")), 13.0, col_danger).font(weight(font::Weight::Semibold)))
                                .padding([6, 10])
                                .width(Length::Fill)
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(alpha(col_danger, 0.12))),
                                    border: Border { color: alpha(col_danger, 0.5), width: 1.0, radius: p.radius.into() },
                                    ..Default::default()
                                });
                            column![warn, buttons].spacing(m.abstand).into()
                        } else {
                            buttons.into()
                        };
                        (table, actions)
                    }
                };

                col.push(body).push(actions).spacing(m.abstand).into()
            }
        }
    }

    /// Darstellungsdialog: Look, Hell/Dunkel, Akzentfarbe und Zeilendichte. Jede Änderung
    /// gilt sofort, der Dialog selbst ist die Vorschau.
    fn look_dialog(&self) -> Element<'_, Message> {
        use iced::widget::radio;
        let d = self.design;
        let m = d.metriken;
        let e = self.einst;
        // Ein Abschnitt mit Überschrift (als Funktion, damit die Lebensdauer des Inhalts stimmt).
        // Beschrifteter Abschnitt im Darstellungs-Dialog.
        fn abschnitt<'a>(d: &Design, titel: &'static str, inhalt: Element<'a, Message>) -> Element<'a, Message> {
            column![d.beschreibung(titel), inhalt].spacing(d.metriken.abstand_klein + 2.0).into()
        }
        let mut looks = column![].spacing(m.abstand_klein);
        for l in Look::ALLE {
            looks = looks.push(radio(i18n::tr(l.name()), l, Some(e.look), Message::SetLook).size(16).text_size(m.schrift_normal).style(d.radio_stil()));
        }
        let modus = row![
            radio(i18n::tr("Wie das System"), Modus::System, Some(e.modus), Message::SetModus).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
            radio(i18n::tr("Hell"), Modus::Hell, Some(e.modus), Message::SetModus).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
            radio(i18n::tr("Dunkel"), Modus::Dunkel, Some(e.modus), Message::SetModus).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
        ]
        .spacing(m.abstand_gross);
        // Akzentfarben als runde Farbfelder; „Auto“ nimmt den Akzent des Looks bzw. Systems.
        let mut akzente = row![].spacing(m.abstand).align_y(iced::Alignment::Center);
        let auto_gewaehlt = e.akzent.is_none();
        akzente = akzente.push(
            button(text("Auto").size(m.schrift_klein).color(if auto_gewaehlt { d.farben.akzent_text } else { d.farben.text })).padding([3, 10]).on_press(Message::SetAkzent(None)).style(if auto_gewaehlt { d.knopf_stil(KnopfArt::Primaer) } else { d.knopf_stil(KnopfArt::Standard) }),
        );
        for (i, (name, farbe)) in AKZENTE.iter().enumerate() {
            let c = iced_stilwahl::farben::hex(*farbe);
            let gewaehlt = e.akzent == Some(i);
            let _ = name;
            akzente = akzente.push(
                button(Space::new().width(18).height(18))
                    .padding(3)
                    .on_press(Message::SetAkzent(Some(i)))
                    .style(move |_t, _s| button::Style {
                        background: Some(Background::Color(c)),
                        border: Border { color: if gewaehlt { d.farben.text } else { Color::TRANSPARENT }, width: 2.0, radius: 20.0.into() },
                        ..Default::default()
                    }),
            );
        }
        let dichte = row![
            radio(i18n::tr("Kompakt"), Dichte::Kompakt, Some(e.dichte), Message::SetDichte).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
            radio(i18n::tr("Normal"), Dichte::Normal, Some(e.dichte), Message::SetDichte).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
            radio(i18n::tr("Luftig"), Dichte::Luftig, Some(e.dichte), Message::SetDichte).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
        ]
        .spacing(m.abstand_gross);
        let sprache = row![
            radio("Deutsch", i18n::Lang::De, Some(e.sprache), Message::SetSprache).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
            radio("English", i18n::Lang::En, Some(e.sprache), Message::SetSprache).size(16).text_size(m.schrift_normal).style(d.radio_stil()),
        ]
        .spacing(m.abstand_gross);
        column![
            d.ueberschrift("Darstellung"),
            abschnitt(&d, "Look", looks.into()),
            abschnitt(&d, "Helligkeit", modus.into()),
            abschnitt(&d, "Akzentfarbe", akzente.into()),
            abschnitt(&d, "Zeilendichte", dichte.into()),
            abschnitt(&d, "Sprache / Language", sprache.into()),
            row![Space::new().width(Length::Fill), d.knopf("Fertig", KnopfArt::Primaer).on_press(Message::DialogCancel)],
        ]
        .spacing(m.abstand_gross)
        .into()
    }

    /// Menüleiste (die Menüs selbst folgen später).
    fn menu_bar(&self, p: Palette) -> Element<'_, Message> {
        let mut r = row![].spacing(2).align_y(iced::Alignment::Center);
        for (i, name) in MENU_NAMES.iter().enumerate() {
            let open = self.menu == Some(i);
            r = r.push(
                button(t(*name, 13.0, if open { p.text } else { p.dim }))
                    .padding([3, 10])
                    .on_press(Message::ToggleMenu(i))
                    .style(move |_t, s| button::Style {
                        background: (open || matches!(s, button::Status::Hovered)).then(|| Background::Color(alpha(p.text, if open { 0.14 } else { 0.08 }))),
                        text_color: p.dim,
                        border: Border { radius: p.radius.into(), ..Default::default() },
                        ..Default::default()
                    }),
            );
        }
        container(r).padding([2, 6]).width(Length::Fill).style(panel_style(p.bar, Color::TRANSPARENT, 0.0)).into()
    }

    /// Einträge eines Menüs: (Beschriftung, Tastenkürzel, Nachricht); `None` als Beschriftung = Trennlinie.
    fn menu_items(&self, idx: usize) -> Vec<(Option<String>, &'static str, Message)> {
        use Message as M;
        let side = self.active;
        let sep = || (None, "", M::Tick);
        let it = |l: &str, k: &'static str, msg: Message| (Some(l.to_string()), k, msg);
        match idx {
            0 => vec![
                it("Anzeigen / Öffnen", "F3", M::Op(OpKind::View)),
                it("Bearbeiten", "F4", M::Edit),
                sep(),
                it("Kopieren", "F5", M::Op(OpKind::Copy)),
                it("Verschieben", "F6", M::Op(OpKind::Move)),
                it("Umbenennen", "F2", M::Op(OpKind::Rename)),
                it("Mehrfach-Umbenennen …", "Strg+M", M::OpenMulti),
                it("Rechte ändern …", "Alt+Enter", M::OpenPerms),
                it("Packen …", "Alt+F5", M::OpenPack),
                it("Entpacken", "Alt+F9", M::Unpack),
                it("Konvertieren …", "Alt+F6", M::OpenConvert),
                it("Neuer Ordner", "F7", M::Op(OpKind::MkDir)),
                it("Löschen", "F8", M::Op(OpKind::Delete)),
                sep(),
                it("Beenden", "Alt+F4", M::Quit),
            ],
            1 => vec![
                it("Pfad kopieren", "", M::CopyPath),
                it("Name kopieren", "", M::CopyName),
                sep(),
                it("Pfad bearbeiten", "Strg+L", M::EditPath(side)),
            ],
            2 => vec![
                it("Alle markieren", "Strg+A", M::SelectAll),
                it("Markierung aufheben", "Esc", M::ClearMarks),
                it("Markierung umkehren", "", M::InvertMarks),
                sep(),
                it("Verzeichnisse vergleichen", "Strg+K", M::CompareDirs),
            ],
            3 => vec![
                it("Terminal hier öffnen", "Alt+T", M::OpenTerminal),
                it("Dateien suchen …", "Alt+F7", M::OpenSearch),
                it("Papierkorb …", "Strg+Shift+Entf", M::OpenTrash),
                it("Dateien vergleichen …", "Strg+Shift+K", M::OpenDiff),
                it("Verzeichnisse synchronisieren …", "Alt+S", M::OpenSync),
                it("Laufwerk links …", "Alt+F1", M::ToggleDrives(Side::Left)),
                it("Laufwerk rechts …", "Alt+F2", M::ToggleDrives(Side::Right)),
                it("Netzwerk-Laufwerke …", "Strg+N", M::OpenNetwork),
                sep(),
                it("Eine Ebene hoch", "Rücktaste", M::Up),
                it("Heimordner", "", M::Home),
                it("Neu einlesen", "", M::Refresh),
                it("Zurück", "Alt+←", M::Back),
                it("Vor", "Alt+→", M::Forward),
                it("Verlauf …", "Alt+↓", M::OpenHistory),
                sep(),
                it("Panels tauschen", "", M::Swap),
                it("Panels angleichen", "Alt+O", M::Mirror),
            ],
            4 => vec![
                it("Versteckte Dateien", "Strg+H", M::ToggleHidden),
                sep(),
                it("Neuer Tab", "Strg+T", M::NewTab(side)),
                it("Tab schließen", "Strg+W", M::CloseTab(side)),
                it("Nächster Tab", "Strg+Tab", M::NextTab),
                sep(),
                it("Hell / Dunkel", "Strg+Shift+T", M::ToggleTheme),
            ],
            5 => {
                let mut v = vec![it("Aktuellen Ordner hinzufügen", "Strg+Shift+B", M::FavAdd), it("Favoriten verwalten …", "Strg+B", M::OpenFavs)];
                if !self.favs.is_empty() {
                    v.push(sep());
                }
                for f in &self.favs {
                    v.push(it(&fav::kurzname(f), "", M::FavGo(f.clone())));
                }
                v
            }
            6 => vec![it("Darstellung …", "Strg+D", M::OpenLook), it("Systemvoraussetzungen …", "", M::OpenRequirements)],
            _ => vec![it("Tastenkürzel und Info", "F1", M::OpenHelp), (None, "", M::OpenHelp), it("Kaffee spendieren ☕", "", M::ViewLink(about::COFFEE_URL.to_string()))],
        }
    }

    /// Aufgeklapptes Menü als schwebende Karte unter dem Menütitel.
    fn menu_dropdown(&self, idx: usize, p: Palette) -> Element<'_, Message> {
        // Linke Kante: Rand + Breite der Titel davor (grobe Schätzung nach Zeichenzahl).
        let x: f32 = 6.0 + MENU_NAMES.iter().take(idx).map(|n| i18n::tr(*n).chars().count() as f32 * 7.0 + 22.0).sum::<f32>();
        let mut col = column![].spacing(1);
        for (label, key, msg) in self.menu_items(idx) {
            match label {
                None => col = col.push(container(hline(p.line)).padding([4, 6])),
                Some(label) => {
                    let content = row![t(label.clone(), 13.0, p.text).width(Length::Fill), t(key, 12.0, p.faint)].spacing(24).align_y(iced::Alignment::Center);
                    col = col.push(flat(content, p, false).width(Length::Fill).padding([5, 10]).on_press(msg));
                }
            }
        }
        let card = opaque(container(col).padding(4).width(Length::Fixed(300.0)).style(self.design.flaeche_stil(FlaecheArt::Karte)));
        container(card).padding(iced::Padding { top: 28.0, right: 0.0, bottom: 0.0, left: x }).into()
    }

    /// Werkzeugleiste mit Symbolen.
    fn tool_bar(&self, p: Palette) -> Element<'_, Message> {
        // Knopf mit Symbol und Tooltip; ohne Nachricht ist er abgeblendet (Funktion folgt).
        let tool = |ic: Icon, tip: &'static str, msg: Option<Message>, on: bool| -> Element<'_, Message> {
            let color = if msg.is_some() { p.text } else { p.faint };
            let mut b = flat(icon(ic, 18.0, color), p, on).padding(7);
            if let Some(m) = msg {
                b = b.on_press(m);
            }
            tooltip(b, container(t(tip, 12.0, p.text)).padding([3, 8]).style(self.design.flaeche_stil(FlaecheArt::Karte)), tooltip::Position::Bottom)
            .into()
        };
        let r = row![
            tool(Icon::Back, "Zurück (Alt+←)", (self.panel(self.active).hist_pos > 0).then_some(Message::Back), false),
            tool(Icon::Forward, "Vor (Alt+→)", (self.panel(self.active).hist_pos + 1 < self.panel(self.active).hist.len()).then_some(Message::Forward), false),
            tool(Icon::Up, "Eine Ebene hoch (Rücktaste)", Some(Message::Up), false),
            tool(Icon::Home, "Heimordner", Some(Message::Home), false),
            tool(Icon::Refresh, "Neu einlesen", Some(Message::Refresh), false),
            tool(Icon::History, "Verlauf (Alt+↓)", Some(Message::OpenHistory), false),
            tool(Icon::Star, "Favoriten (Strg+B)", Some(Message::OpenFavs), false),
            vsep(p.line),
            tool(Icon::Mirror, "Ordner im anderen Panel öffnen (Alt+O)", Some(Message::Mirror), false),
            tool(Icon::Swap, "Panels tauschen", Some(Message::Swap), false),
            tool(Icon::Sync, "Verzeichnisse synchronisieren (Alt+S)", Some(Message::OpenSync), false),
            vsep(p.line),
            tool(Icon::Eye, "Versteckte Dateien (Strg+H)", Some(Message::ToggleHidden), self.show_hidden),
            tool(Icon::Globe, "Netzwerk-Laufwerke: SFTP, FTP, SMB, WebDAV (Strg+N)", Some(Message::OpenNetwork), false),
            tool(Icon::Palette, "Darstellung: Look, Hell/Dunkel, Akzent (Strg+D)", Some(Message::OpenLook), false),
            vsep(p.line),
            tool(Icon::Copy, "Kopieren (F5)", Some(Message::Op(OpKind::Copy)), false),
            tool(Icon::Move, "Verschieben (F6)", Some(Message::Op(OpKind::Move)), false),
            tool(Icon::NewFolder, "Neuer Ordner (F7)", Some(Message::Op(OpKind::MkDir)), false),
            tool(Icon::Trash, "Löschen (F8)", Some(Message::Op(OpKind::Delete)), false),
            tool(Icon::Edit, "Umbenennen (F2)", Some(Message::Op(OpKind::Rename)), false),
            tool(Icon::Search, "Suchen (Alt+F7)", Some(Message::OpenSearch), false),
            tool(Icon::Terminal, "Terminal im aktuellen Ordner öffnen (Alt+T)", Some(Message::OpenTerminal), false),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        container(r).padding([3, 8]).width(Length::Fill).style(panel_style(p.bar, Color::TRANSPARENT, 0.0)).into()
    }

    /// Ein komplettes Panel.
    fn panel_view(&self, side: Side, p: Palette) -> Element<'_, Message> {
        let panel = self.panel(side);
        let active = self.active == side;
        let parts = column![
            self.places_bar(side, p),
            self.tab_strip(panel, side, active, p),
            self.address_bar(panel, side, p),
            hline(p.line),
            self.file_list(panel, side, active, p),
            hline(p.line),
            self.panel_status(panel, p),
        ];
        // Der Rand des aktiven Panels leuchtet in der Akzentfarbe.
        let border = if active { p.accent } else { p.line };
        let (list, radius) = (p.list, p.radius_panel);
        mouse_area(
            container(parts)
                .width(Length::FillPortion(1))
                .height(Length::Fill)
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(Background::Color(list)),
                    border: Border { color: border, width: if active { 2.0 } else { 1.0 }, radius: radius.into() },
                    ..Default::default()
                }),
        )
        .on_press(Message::Focus(side))
        .into()
    }

    /// Ortsleiste: Laufwerke und häufige Ordner als kleine Schaltflächen.
    fn places_bar(&self, side: Side, p: Palette) -> Element<'_, Message> {
        let current = &self.panel(side).dir;
        let mut r = row![].spacing(2).align_y(iced::Alignment::Center);
        for pl in &self.places {
            let on = current == &pl.path;
            let color = if on { p.accent } else { p.dim };
            r = r.push(flat(row![icon(pl.icon, 14.0, color), tu(pl.label.clone(), 12.0, if on { p.text } else { p.dim })].spacing(5).align_y(iced::Alignment::Center), p, on)
                .padding([3, 7])
                .on_press(Message::Goto(side, pl.path.clone())));
        }
        // Eingehängte Wechselmedien (USB-Sticks, SD-Karten) direkt hinter den festen Orten.
        for (idx, d) in self.drives.iter().enumerate().filter(|(_, d)| d.kind == drives::DriveKind::Usb) {
            let on = drives::active_for(&self.drives, current).is_some_and(|a| a.path == d.path);
            let color = if on { p.accent } else { p.folder };
            r = r.push(flat(row![icon(Icon::Usb, 14.0, color), tu(d.label.clone(), 12.0, if on { p.text } else { p.dim })].spacing(5).align_y(iced::Alignment::Center), p, on)
                .padding([3, 7])
                .on_press(Message::Goto(side, d.path.clone())));
            // Direkt auswerfen, ohne das Laufwerk-Menü zu öffnen.
            if d.ejectable {
                r = r.push(tooltip(
                    flat(icon(Icon::Eject, 13.0, p.dim), p, false).padding([3, 5]).on_press(Message::EjectDrive(idx)),
                    container(t(format!("„{}“ sicher auswerfen", d.label), 11.5, p.text)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                    tooltip::Position::Bottom,
                ));
            }
        }
        // Gemerkte Netzlaufwerke: verbunden (Klick öffnet) oder nicht verbunden (Klick verbindet).
        for (i, sv) in self.net_saved.iter().enumerate() {
            let mounted = self.drives.iter().find(|d| d.kind == drives::DriveKind::Network && d.label.starts_with(&format!("{}://", sv.proto.key())) && d.label.contains(sv.host.as_str()));
            let on = mounted.is_some_and(|d| current.starts_with(&d.path));
            let name = match sv.path.trim_matches('/').rsplit('/').next() {
                Some(last) if !last.is_empty() => format!("{}/{last}", sv.host),
                _ => sv.host.clone(),
            };
            let color = if on { p.accent } else if mounted.is_some() { p.folder } else { p.faint };
            let msg = match mounted {
                Some(d) => Message::Goto(side, d.path.clone()),
                None => Message::NetSavedBar(i),
            };
            let tip = if mounted.is_some() { sv.label() } else { format!("{} – nicht verbunden, Klick verbindet", sv.label()) };
            r = r.push(tooltip(
                flat(row![icon(Icon::Globe, 14.0, color), tu(name, 12.0, if on { p.text } else if mounted.is_some() { p.dim } else { p.faint })].spacing(5).align_y(iced::Alignment::Center), p, on)
                    .padding([3, 7])
                    .on_press(msg),
                container(t(tip, 11.5, p.text)).padding([3, 7]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                tooltip::Position::Bottom,
            ));
        }
        // Favoriten als Chips mit Stern hinter den festen Orten.
        for f in &self.favs {
            let on = current == f;
            r = r.push(
                flat(row![icon(Icon::Star, 13.0, if on { p.accent } else { p.folder }), tu(fav::kurzname(f), 12.0, if on { p.text } else { p.dim })].spacing(5).align_y(iced::Alignment::Center), p, on)
                    .padding([3, 7])
                    .on_press(Message::Goto(side, f.clone())),
            );
        }
        container(scrollable(r).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(0).scroller_width(0))))
            .padding([3, 4])
            .width(Length::Fill)
            .style(panel_style(p.bar, Color::TRANSPARENT, 0.0))
            .into()
    }

    /// Tab-Leiste mit einem Tab für den aktuellen Ordner.
    fn tab_strip<'a>(&'a self, panel: &'a Panel, side: Side, active: bool, p: Palette) -> Element<'a, Message> {
        let mut tabs = row![].align_y(iced::Alignment::End).spacing(2);
        let many = panel.tabs.len() > 1;
        for i in 0..panel.tabs.len() {
            let is_cur = i == panel.tab;
            let name = panel.tab_name(i);
            let hot = is_cur && active;
            let tab_bg = if is_cur { p.list } else { alpha(p.text, 0.04) };
            let label = row![icon(Icon::Folder, 14.0, p.folder), tu(name, 13.0, if is_cur { p.text } else { p.dim })].spacing(6).align_y(iced::Alignment::Center);
            let tab = button(label)
                .padding(iced::Padding { top: 5.0, right: if is_cur && many { 4.0 } else { 12.0 }, bottom: 5.0, left: 12.0 })
                .on_press(Message::SelectTab(side, i))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(tab_bg)),
                    text_color: p.text,
                    border: Border { radius: 0.0.into(), ..Default::default() },
                    ..Default::default()
                });
            // Schließen-Kreuz nur am aktiven Tab und nur, wenn es mehrere gibt.
            let mut inner = row![tab].align_y(iced::Alignment::Center);
            if is_cur && many {
                inner = inner.push(flat(t("×", 14.0, p.dim), p, false).padding([2, 6]).on_press(Message::CloseTab(side)));
            }
            let stripe = container(Space::new()).width(Length::Fill).height(2).style(panel_style(if hot { p.accent } else if is_cur { p.dim } else { Color::TRANSPARENT }, Color::TRANSPARENT, 0.0));
            // Feste Breite nach Namenslänge, sonst dehnt der Streifen (Fill) den Tab auf die ganze Leiste.
            let w = 40.0 + panel.tab_name(i).chars().count() as f32 * 7.5 + if is_cur && many { 22.0 } else { 0.0 };
            tabs = tabs.push(column![stripe, container(inner).style(move |_| container::Style { background: Some(Background::Color(tab_bg)), border: Border { radius: iced::border::top(p.radius), ..Default::default() }, ..Default::default() })].width(Length::Fixed(w)));
        }
        let plus = flat(icon(Icon::Plus, 14.0, p.faint), p, false).padding(6).on_press(Message::NewTab(side));
        container(row![tabs, plus, Space::new().width(Length::Fill)].align_y(iced::Alignment::End).spacing(4))
            .padding(iced::Padding { top: 2.0, right: 4.0, bottom: 0.0, left: 4.0 })
            .width(Length::Fill)
            .style(panel_style(p.bar, Color::TRANSPARENT, 0.0))
            .into()
    }

    /// Aufgeklapptes Laufwerks-Menü (Alt+F1 links, Alt+F2 rechts) direkt über dem jeweiligen Panel.
    fn drive_popup_view<'a>(&'a self, dp: &'a DrivePopup, p: Palette) -> Element<'a, Message> {
        let side = dp.side;
        let current_path = drives::active_for(&self.drives, &self.panel(side).dir).map(|d| d.path.as_path());
        let side_tag = match side {
            Side::Left => "Links · Alt+F1",
            Side::Right => "Rechts · Alt+F2",
        };
        let header = row![
            icon(Icon::Drive, 16.0, p.accent),
            t("Laufwerk wählen", 14.0, p.text).font(weight(font::Weight::Semibold)),
            container(t(side_tag, 11.0, p.accent).font(Font::MONOSPACE))
                .padding([2, 7])
                .style(move |_| container::Style {
                    background: Some(Background::Color(alpha(p.accent, 0.14))),
                    border: Border { color: alpha(p.accent, 0.35), width: 1.0, radius: p.radius.into() },
                    ..Default::default()
                }),
            Space::new().width(Length::Fill),
            tooltip(
                flat(icon(Icon::Refresh, 15.0, p.dim), p, false).padding(5).on_press(Message::RefreshDrives),
                container(t("Laufwerke neu einlesen", 12.0, p.text)).padding([3, 8]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        let mut list = column![].spacing(4);
        let mut last_kind: Option<drives::DriveKind> = None;
        for (idx, dr) in self.drives.iter().enumerate() {
            if last_kind != Some(dr.kind) {
                if last_kind.is_some() {
                    list = list.push(Space::new().height(4));
                }
                last_kind = Some(dr.kind);
                list = list.push(
                    row![
                        t(dr.kind.heading().to_uppercase(), 10.5, p.dim).font(weight(font::Weight::Semibold)),
                        container(hline(alpha(p.line, 0.7))).width(Length::Fill).padding([0, 4]),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                );
            }
            let selected = idx == dp.selected;
            let is_current = current_path == Some(dr.path.as_path());
            let (ic, ic_color) = match dr.kind {
                drives::DriveKind::Local => (Icon::Drive, p.accent),
                drives::DriveKind::Usb => (Icon::Usb, p.folder),
                drives::DriveKind::Network => (Icon::Globe, p.accent),
            };
            let badge = container(icon(ic, 17.0, ic_color))
                .width(32)
                .height(32)
                .center_x(32)
                .center_y(32)
                .style(move |_| container::Style {
                    background: Some(Background::Color(alpha(ic_color, 0.14))),
                    border: Border { color: alpha(ic_color, 0.30), width: 1.0, radius: p.radius.into() },
                    ..Default::default()
                });

            let mut title_row = row![
                tu(shorten(&dr.label, 26), 13.0, p.text).font(weight(font::Weight::Semibold)),
                container(tu(dr.fs_type.clone(), 10.0, p.dim).font(Font::MONOSPACE))
                    .padding([1, 5])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(alpha(p.text, 0.08))),
                        border: Border { radius: p.radius.into(), ..Default::default() },
                        ..Default::default()
                    }),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center);
            if is_current {
                title_row = title_row.push(t("●", 9.0, p.accent));
            }

            let path_text = shorten(&dr.path.to_string_lossy(), 36);
            let top_line: Element<'a, Message> = if idx < 9 {
                // Dezente Ziffern-Direktwahl (1–9) wie bei klassischen Dateimanagern.
                let key_badge = container(t(format!("{}", idx + 1), 10.5, p.faint).font(Font::MONOSPACE))
                    .padding([1, 4])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(alpha(p.text, 0.06))),
                        border: Border { color: alpha(p.line, 0.6), width: 1.0, radius: p.radius.into() },
                        ..Default::default()
                    });
                row![key_badge, title_row].spacing(6).align_y(iced::Alignment::Center).into()
            } else {
                title_row.into()
            };
            let info_col = column![top_line, tu(path_text, 11.5, p.dim)].spacing(2).width(Length::Fill);

            let space_col: Element<'a, Message> = match dr.space {
                Some((free, total)) if total > 0 => {
                    let used = (100 - (free * 100).checked_div(total).unwrap_or(100).min(100)) as u16;
                    let bar_color = if used > 90 { p.marked } else { p.accent };
                    let bar = row![
                        container(Space::new()).width(Length::FillPortion(used.max(1))).height(5).style(panel_style(bar_color, Color::TRANSPARENT, 0.0)),
                        container(Space::new()).width(Length::FillPortion(100 - used.min(99))).height(5).style(panel_style(alpha(p.text, 0.16), Color::TRANSPARENT, 0.0)),
                    ]
                    .width(82);
                    column![
                        t(format!("{} frei", fsops::human_size(free)), 11.5, p.text),
                        bar,
                        t(format!("von {}", fsops::human_size(total)), 10.5, p.faint),
                    ]
                    .spacing(2)
                    .align_x(iced::Alignment::End)
                    .into()
                }
                _ => Space::new().into(),
            };

            let item_btn = button(
                row![badge, info_col, space_col]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .on_press(Message::SelectDrive(side, dr.path.clone()))
            .style(move |_t, status| {
                let hovered = matches!(status, button::Status::Hovered);
                let pressed = matches!(status, button::Status::Pressed);
                let bg = if pressed {
                    Some(alpha(p.accent, 0.28))
                } else if selected {
                    Some(alpha(p.accent, 0.20))
                } else if hovered {
                    Some(alpha(p.text, 0.08))
                } else {
                    None
                };
                button::Style {
                    background: bg.map(Background::Color),
                    text_color: p.text,
                    border: Border {
                        color: if selected { p.accent } else { Color::TRANSPARENT },
                        width: if selected { 1.0 } else { 0.0 },
                        radius: p.radius.into(),
                    },
                    ..Default::default()
                }
            });

            if dr.ejectable {
                let eject_btn = tooltip(
                    flat(icon(Icon::Eject, 14.0, p.dim), p, false).padding(7).on_press(Message::EjectDrive(idx)),
                    container(t("Sicher auswerfen / Trennen", 12.0, p.text)).padding([3, 8]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
                    tooltip::Position::Left,
                );
                list = list.push(row![item_btn, eject_btn].spacing(4).align_y(iced::Alignment::Center));
            } else {
                list = list.push(item_btn);
            }
        }

        let mut body = column![header, hline(p.line)].spacing(8);
        body = body.push(
            scrollable(list)
                .height(Length::Shrink)
                .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6)))
                .style(self.design.scroll_stil()),
        );
        if let Some((ok, msg)) = &dp.status {
            body = body.push(
                container(t(msg.clone(), 12.0, if *ok { p.accent } else { p.marked }))
                    .padding([4, 8])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(alpha(if *ok { p.accent } else { p.marked }, 0.12))),
                        border: Border { radius: p.radius.into(), ..Default::default() },
                        ..Default::default()
                    }),
            );
        }
        let footer = row![
            t("↑↓ · Enter · 1–9 · Esc", 11.0, p.faint),
            Space::new().width(Length::Fill),
            flat(
                row![icon(Icon::Globe, 13.0, p.accent), t("Netzlaufwerk …", 12.0, p.text)].spacing(5).align_y(iced::Alignment::Center),
                p,
                false,
            )
            .padding([4, 8])
            .on_press(Message::OpenNetwork),
        ]
        .align_y(iced::Alignment::Center);
        body = body.push(hline(p.line)).push(footer);

        let card = opaque(
            container(body)
                .padding(12)
                .width(Length::Fill)
                .max_width(470.0)
                .max_height(500.0)
                .style(self.design.flaeche_stil(FlaecheArt::Karte)),
        );
        // Exakt unterhalb der Adresszeile über dem jeweiligen Panel ausrichten.
        let panel_slot = container(card)
            .width(Length::FillPortion(1))
            .padding(iced::Padding { top: 132.0, right: 12.0, bottom: 16.0, left: 12.0 });
        match side {
            Side::Left => row![panel_slot, Space::new().width(Length::FillPortion(1))].width(Length::Fill).into(),
            Side::Right => row![Space::new().width(Length::FillPortion(1)), panel_slot].width(Length::Fill).into(),
        }
    }

    /// Adresszeile: Laufwerks-Auswahlknopf (Alt+F1 / Alt+F2) plus klickbare Brotkrumen oder Texteingabe.
    fn address_bar<'a>(&'a self, panel: &'a Panel, side: Side, p: Palette) -> Element<'a, Message> {
        let active_drive = drives::active_for(&self.drives, &panel.dir);
        let (drive_icon, drive_color, drive_label) = match active_drive {
            Some(d) => {
                let (ic, col) = match d.kind {
                    drives::DriveKind::Local => (Icon::Drive, p.accent),
                    drives::DriveKind::Usb => (Icon::Usb, p.folder),
                    drives::DriveKind::Network => (Icon::Globe, p.accent),
                };
                (ic, col, shorten(&d.label, 18))
            }
            None => (Icon::Drive, p.accent, "/".to_string()),
        };
        let popup_open = self.drive_popup.as_ref().is_some_and(|dp| dp.side == side);
        let tip = if side == Side::Left { "Laufwerk wechseln (Alt+F1)" } else { "Laufwerk wechseln (Alt+F2)" };
        let drive_btn = tooltip(
            button(
                row![
                    icon(drive_icon, 14.0, drive_color),
                    tu(drive_label, 12.0, p.text).font(weight(font::Weight::Semibold)),
                    icon(Icon::ChevronDown, 12.0, p.dim),
                ]
                .spacing(5)
                .align_y(iced::Alignment::Center),
            )
            .padding([3, 8])
            .on_press(Message::ToggleDrives(side))
            .style(move |_t, status| {
                let hovered = matches!(status, button::Status::Hovered);
                let bg = if popup_open {
                    alpha(p.accent, 0.24)
                } else if hovered {
                    alpha(p.text, 0.12)
                } else {
                    alpha(p.text, 0.06)
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: p.text,
                    border: Border {
                        color: if popup_open { p.accent } else { alpha(p.line, 0.85) },
                        width: 1.0,
                        radius: p.radius.into(),
                    },
                    ..Default::default()
                }
            }),
            container(t(tip, 12.0, p.text)).padding([3, 8]).style(self.design.flaeche_stil(FlaecheArt::Karte)),
            tooltip::Position::Bottom,
        );

        let inner: Element<'a, Message> = if let Some(txt) = &panel.editing {
            text_input(&i18n::tr("Pfad"), txt)
                .id(iced::widget::Id::new("pathfield"))
                .on_input(move |s| Message::PathInput(side, s))
                .on_submit(Message::PathSubmit(side))
                .size(13)
                .padding([5, 8])
                .into()
        } else {
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            // Kette aus (Beschriftung, Ziel) bauen; unter Home beginnt sie mit "Home".
            let mut crumbs: Vec<(String, PathBuf)> = Vec::new();
            let mut acc;
            let rest: Vec<_> = if let Ok(r) = panel.dir.strip_prefix(&home) {
                acc = home.clone();
                crumbs.push(("Home".into(), home.clone()));
                r.components().collect()
            } else {
                acc = PathBuf::from("/");
                crumbs.push(("/".into(), acc.clone()));
                panel.dir.components().skip(1).collect()
            };
            for c in rest {
                acc.push(c);
                crumbs.push((c.as_os_str().to_string_lossy().into_owned(), acc.clone()));
            }
            // Sehr lange Pfade: vorne kürzen.
            let skipped = crumbs.len().saturating_sub(6);
            let mut r = row![].spacing(0).align_y(iced::Alignment::Center);
            if skipped > 0 {
                r = r.push(t("…  ›", 13.0, p.faint));
            }
            let n = crumbs.len();
            for (i, (label, path)) in crumbs.into_iter().enumerate().skip(skipped) {
                let last = i + 1 == n;
                let is_home = label == "Home" && i == 0;
                let content: Element<'a, Message> = if is_home {
                    row![icon(Icon::Home, 14.0, p.dim), tu(label, 13.0, p.text)].spacing(5).align_y(iced::Alignment::Center).into()
                } else {
                    tu(label, 13.0, if last { p.text } else { p.dim }).font(weight(if last { font::Weight::Semibold } else { font::Weight::Normal })).into()
                };
                r = r.push(flat(content, p, false).padding([2, 6]).on_press(Message::Goto(side, path)));
                if !last {
                    r = r.push(t("›", 14.0, p.faint));
                }
            }
            // Klick in den freien Bereich schaltet auf Texteingabe.
            let fill = mouse_area(Space::new().width(Length::Fill).height(24)).on_press(Message::EditPath(side));
            row![r, fill].align_y(iced::Alignment::Center).into()
        };
        container(row![drive_btn, vsep(p.line), inner].spacing(6).align_y(iced::Alignment::Center))
            .padding([2, 6])
            .width(Length::Fill)
            .height(32)
            .center_y(32)
            .style(move |_| container::Style {
                background: Some(Background::Color(p.field)),
                border: Border { color: p.line, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            })
            .into()
    }

    /// Kopfzeile plus Dateiliste, spaltenabhängig vom verfügbaren Platz.
    fn file_list<'a>(&'a self, panel: &'a Panel, side: Side, active: bool, p: Palette) -> Element<'a, Message> {
        let rh = self.row_h;
        let design = self.design;
        responsive(move |size| {
            let show_ext = size.width > 360.0;
            let show_date = size.width > 520.0;
            let show_attr = size.width > 680.0;

            // --- Kopfzeile ---
            let head = |label: &'static str, col: SortCol, width: Length, right: bool| -> Element<'a, Message> {
                let pad = if right { [4, 6] } else { [4, 0] };
                let arrow = if panel.sort == col { if panel.ascending { " ▲" } else { " ▼" } } else { "" };
                let color = if panel.sort == col { p.accent } else { p.dim };
                let align = if right { iced::alignment::Horizontal::Right } else { iced::alignment::Horizontal::Left };
                button(t(format!("{label}{arrow}"), 12.0, color).width(Length::Fill).align_x(align))
                    .padding(pad)
                    .width(width)
                    .style(move |_t, s| button::Style {
                        background: matches!(s, button::Status::Hovered).then(|| Background::Color(alpha(p.text, 0.07))),
                        text_color: color,
                        ..Default::default()
                    })
                    .on_press(Message::Sort(side, col))
                    .into()
            };
            let mut h = row![Space::new().width(26), head("Name", SortCol::Name, Length::Fill, false)];
            if show_ext {
                h = h.push(head("Erw.", SortCol::Ext, Length::Fixed(64.0), false));
            }
            h = h.push(head("Größe", SortCol::Size, Length::Fixed(92.0), true));
            if show_date {
                h = h.push(head("Datum", SortCol::Date, Length::Fixed(124.0), true));
            }
            if show_attr {
                h = h.push(container(t("Attr", 12.0, p.dim)).padding([4, 6]).width(Length::Fixed(96.0)).align_x(iced::alignment::Horizontal::Right));
            }
            let head_row = container(h.align_y(iced::Alignment::Center).padding(iced::Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 0.0 })).width(Length::Fill).style(panel_style(p.bar, Color::TRANSPARENT, 0.0));

            // --- Zeilen ---
            let mut rows = Column::new();
            for (i, e) in panel.entries.iter().enumerate() {
                let current = i == panel.cursor;
                let marked = panel.marked.contains(&e.path);
                let cur_active = current && active;
                let ic = if e.is_link && !e.is_dir { Icon::Link } else { kind_icon(e.kind) };
                let (bg, name_color, dim, faint, icon_color, row_border) = if cur_active && marked {
                    (Some(p.row_active_marked), p.marked, p.marked, p.marked, p.marked, p.marked)
                } else if cur_active {
                    (
                        Some(p.row_active),
                        p.row_active_text.unwrap_or(if e.is_dir { p.dir_text } else { p.text }),
                        p.row_active_dim.unwrap_or(p.dim),
                        p.row_active_dim.unwrap_or(p.faint),
                        p.row_active_text.unwrap_or_else(|| p.kind_color(e.kind)),
                        p.accent,
                    )
                } else {
                    let row_bg = if current {
                        Some(p.row_inactive)
                    } else if i % 2 == 1 {
                        Some(alpha(p.text, if p.dark { 0.025 } else { 0.03 }))
                    } else {
                        None
                    };
                    (
                        row_bg,
                        if marked { p.marked } else if e.is_dir { p.dir_text } else { p.text },
                        if marked { p.marked } else { p.dim },
                        if marked { p.marked } else { p.faint },
                        p.kind_color(e.kind),
                        Color::TRANSPARENT,
                    )
                };
                let name_font = weight(if marked { font::Weight::Semibold } else { font::Weight::Normal });
                let mut r = row![
                    container(icon(ic, 16.0, icon_color)).width(26).center_x(26),
                    tu(if e.is_dir { e.name.clone() } else { e.stem.clone() }, 13.0, name_color).font(name_font).width(Length::Fill).wrapping(iced::widget::text::Wrapping::None),
                ]
                .align_y(iced::Alignment::Center);
                if show_ext {
                    r = r.push(container(tu(e.ext.clone(), 13.0, dim)).width(64).padding([0, 6]));
                }
                let size_text = if e.is_dir { "<DIR>".to_string() } else { fsops::thousands(e.size) };
                r = r.push(container(t(size_text, 13.0, dim)).width(92).padding([0, 6]).align_x(iced::alignment::Horizontal::Right));
                if show_date {
                    r = r.push(container(t(fsops::format_date(e.modified), 13.0, dim)).width(124).padding([0, 6]).align_x(iced::alignment::Horizontal::Right));
                }
                if show_attr {
                    r = r.push(container(t(fsops::attr_string(e.mode, e.is_dir, e.is_link), 12.0, faint).font(Font::MONOSPACE)).width(96).padding([0, 6]).align_x(iced::alignment::Horizontal::Right));
                }
                let cell = container(r.padding(iced::Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 0.0 }))
                    .height(rh)
                    .width(Length::Fill)
                    .center_y(rh)
                    .style(move |_| container::Style {
                        background: bg.map(Background::Color),
                        border: Border { color: row_border, width: if cur_active { 1.0 } else { 0.0 }, radius: 0.0.into() },
                        ..Default::default()
                    });
                rows = rows.push(
                    mouse_area(cell)
                        .on_press(Message::Click(side, i, false))
                        .on_double_click(Message::Open(side, i)),
                );
            }
            let list: Element<'a, Message> = if let Some(err) = &panel.error {
                container(t(format!("Ordner nicht lesbar: {err}"), 13.0, p.marked)).padding(16).into()
            } else if panel.entries.is_empty() {
                // Leerer Ordner: eine „..“-Zeile dient als sichtbarer Cursor, damit man sieht, welches Panel
                // die Tastatur hat (Enter oder Klick geht eine Ebene hoch).
                let (bg, border, fg) = if active { (p.row_active, p.accent, p.row_active_text.unwrap_or(p.dir_text)) } else { (p.row_inactive, Color::TRANSPARENT, p.dir_text) };
                let up = container(
                    row![container(icon(Icon::Up, 16.0, fg)).width(26).center_x(26), t("..  (eine Ebene hoch)", 13.0, fg)].align_y(iced::Alignment::Center),
                )
                .height(rh)
                .width(Length::Fill)
                .center_y(rh)
                .style(move |_| container::Style {
                    background: Some(Background::Color(bg)),
                    border: Border { color: border, width: if active { 1.0 } else { 0.0 }, radius: 0.0.into() },
                    ..Default::default()
                });
                column![mouse_area(up).on_press(Message::Click(side, 0, false)).on_double_click(Message::Open(side, 0)), container(t("Dieser Ordner ist leer", 13.0, p.faint)).padding(16)].into()
            } else {
                scrollable(rows)
                    .id(panel.scroll_id.clone())
                    .on_scroll(move |v| Message::Scrolled(side, v))
                    .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(8).scroller_width(8).margin(1)))
                    .style(design.scroll_stil())
                    .height(Length::Fill)
                    .into()
            };
            column![head_row, hline(p.line), list].into()
        })
        .into()
    }

    /// Statuszeile eines Panels: Auswahlsumme links, freier Platz rechts.
    fn panel_status<'a>(&'a self, panel: &'a Panel, p: Palette) -> Element<'a, Message> {
        let (dirs, files) = panel.counts();
        let marked: Vec<&Entry> = panel.entries.iter().filter(|e| panel.marked.contains(&e.path)).collect();
        let left = if marked.is_empty() {
            t(format!("{files} Dateien, {dirs} Ordner"), 12.0, p.dim)
        } else {
            let bytes: u64 = marked.iter().map(|e| e.size).sum();
            t(format!("{} von {} markiert · {}", marked.len(), panel.entries.len(), fsops::human_size(bytes)), 12.0, p.marked).font(weight(font::Weight::Semibold))
        };
        let right: Element<'a, Message> = match panel.space {
            Some((free, total)) => {
                let used = (100 - (free * 100).checked_div(total).unwrap_or(100).min(100)) as u16;
                let bar = row![
                    container(Space::new()).width(Length::FillPortion(used.max(1))).height(5).style(panel_style(if used > 90 { p.marked } else { p.accent }, Color::TRANSPARENT, 0.0)),
                    container(Space::new()).width(Length::FillPortion(100 - used.min(99))).height(5).style(panel_style(alpha(p.text, 0.14), Color::TRANSPARENT, 0.0)),
                ]
                .width(70);
                row![t(format!("{} frei von {}", fsops::human_size(free), fsops::human_size(total)), 12.0, p.dim), bar].spacing(8).align_y(iced::Alignment::Center).into()
            }
            None => Space::new().into(),
        };
        container(row![left, Space::new().width(Length::Fill), right].align_y(iced::Alignment::Center))
            .padding([4, 10])
            .width(Length::Fill)
            .style(panel_style(p.bar, Color::TRANSPARENT, 0.0))
            .into()
    }

    /// Kommandozeile (Eingabe folgt später).
    fn command_line(&self, p: Palette) -> Element<'_, Message> {
        let dir = self.panel(self.active).dir.to_string_lossy().into_owned();
        let field = text_input(&i18n::tr("Befehl eingeben … (einfach lostippen, Enter führt aus)"), &self.cmd)
            .id(iced::widget::Id::new("cmdfield"))
            .on_input(Message::CmdInput)
            .on_submit(Message::CmdSubmit)
            .size(13)
            .padding([4, 8])
            .style(self.design.eingabe_stil());
        container(row![tu(format!("{dir}>"), 13.0, p.dim).font(Font::MONOSPACE), field].spacing(8).align_y(iced::Alignment::Center))
            .padding([4, 10])
            .width(Length::Fill)
            .style(panel_style(p.bar, Color::TRANSPARENT, 0.0))
            .into()
    }

    /// Funktionstastenleiste: flache Knöpfe wie im SpeedCommander.
    fn function_bar(&self, p: Palette) -> Element<'_, Message> {
        let d = self.design;
        let key = |k: &'static str, label: &'static str, msg: Option<Message>| -> Element<'_, Message> {
            let on = msg.is_some();
            // Die Beschriftung bekommt die Farbe vom Knopfstil (abgeblendet, wenn deaktiviert);
            // nur die Taste selbst ist in der Akzentfarbe.
            let content = row![
                text(k).size(12).font(weight(font::Weight::Bold)).color(if on { p.accent } else { p.faint }),
                text(label).size(d.metriken.schrift_normal)
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center);
            let mut b = button(container(content).center_x(Length::Fill)).width(Length::Fill).padding([8, 6]).style(d.knopf_stil(KnopfArt::Standard));
            if let Some(msg) = msg {
                b = b.on_press(msg);
            }
            b.into()
        };
        let r = row![
            key("F3", "Anzeigen", Some(Message::Op(OpKind::View))),
            key("F4", "Bearbeiten", Some(Message::Edit)),
            key("F5", "Kopieren", Some(Message::Op(OpKind::Copy))),
            key("F6", "Verschieben", Some(Message::Op(OpKind::Move))),
            key("F7", "Ordner", Some(Message::Op(OpKind::MkDir))),
            key("F8", "Löschen", Some(Message::Op(OpKind::Delete))),
            key("Alt+F4", "Beenden", Some(Message::Quit)),
        ]
        .spacing(4);
        container(r).padding([4, 10]).width(Length::Fill).style(panel_style(p.bar, Color::TRANSPARENT, 0.0)).into()
    }

    /// Statusleiste: Infos zur aktuellen Zeile.
    /// Schmale Leiste über der Statusleiste: laufende Operation im Hintergrund, Warteschlange, Pause/Abbrechen.
    fn job_strip(&self, p: Palette) -> Option<Element<'_, Message>> {
        // Im Vordergrund-Dialog steht dasselbe schon groß da.
        let show_job = self.job.is_some() && !matches!(self.dialog, Some(Dialog::Progress));
        if !show_job && self.job_note.is_none() {
            return None;
        }
        let mut r = row![].spacing(10).align_y(iced::Alignment::Center);
        if let (true, Some(job)) = (show_job, &self.job) {
            let paused = job.pause.load(Ordering::Relaxed);
            let (frac, label) = match &job.progress {
                Some(pr) if pr.fraction.is_some() => {
                    let f = pr.fraction.unwrap_or(0.0).clamp(0.0, 1.0);
                    (f, format!("{:.0} % · Datei {}/{}", f * 100.0, (pr.items_done + 1).min(pr.items_total), pr.items_total))
                }
                Some(pr) if pr.total > 0 => ((pr.done as f32 / pr.total as f32).clamp(0.0, 1.0), format!("{} / {}", fsops::human_size(pr.done), fsops::human_size(pr.total))),
                Some(pr) => (if pr.items_total > 0 { pr.items_done as f32 / pr.items_total as f32 } else { 0.0 }, format!("{} / {} Elemente", pr.items_done, pr.items_total)),
                None => (0.0, "Wird vorbereitet …".to_string()),
            };
            let cur = job.progress.as_ref().map(|pr| shorten_middle(&pr.current, 40)).unwrap_or_default();
            r = r.push(icon(Icon::Sync, 14.0, p.accent));
            r = r.push(t(if paused { format!("{} (angehalten)", job.title) } else { job.title.to_string() }, 12.0, p.text).font(weight(font::Weight::Semibold)));
            r = r.push(tu(cur, 12.0, p.dim));
            r = r.push(progress_bar(0.0..=1.0, frac).girth(6).style(self.design.fortschritt_stil()).length(Length::Fixed(220.0)));
            r = r.push(t(label, 12.0, p.dim));
            if !self.job_queue.is_empty() {
                r = r.push(t(format!("{} wartend", self.job_queue.len()), 12.0, p.faint));
                r = r.push(flat(t("Warteschlange leeren", 11.5, p.dim), p, false).padding([2, 8]).on_press(Message::JobClearQueue));
            }
            r = r.push(Space::new().width(Length::Fill));
            r = r.push(flat(t(if paused { "Fortsetzen" } else { "Pause" }, 12.0, p.text), p, false).padding([2, 10]).on_press(Message::JobPause));
            r = r.push(flat(t("Abbrechen", 12.0, p.text), p, false).padding([2, 10]).on_press(Message::JobCancelCurrent));
        }
        if let Some(note) = &self.job_note {
            r = r.push(t(format!("Fehler: {}", shorten_middle(note, 90)), 12.0, self.design.farben.gefahr));
            r = r.push(flat(t("×", 14.0, p.dim), p, false).padding([0, 8]).on_press(Message::JobDismissNote));
        }
        Some(container(r).padding([3, 10]).width(Length::Fill).style(panel_style(p.bar, Color::TRANSPARENT, 0.0)).into())
    }

    /// Fußzeile: Name, Größe und Datum des Eintrags unter dem Cursor links, Programmversion rechts.
    fn status_bar(&self, p: Palette) -> Element<'_, Message> {
        let info = match self.panel(self.active).current() {
            Some(e) if e.is_dir => format!("{}  ·  Ordner  ·  {}", e.name, fsops::format_date(e.modified)),
            Some(e) => format!("{}  ·  {} ({} Bytes)  ·  {}", e.name, fsops::human_size(e.size), fsops::thousands(e.size), fsops::format_date(e.modified)),
            None => "Bereit".to_string(),
        };
        container(row![t(info, 12.0, p.dim), Space::new().width(Length::Fill), t("RCommander 1.0 · iced 0.14", 12.0, p.faint)])
            .padding([3, 10])
            .width(Length::Fill)
            .style(panel_style(p.bar, Color::TRANSPARENT, 0.0))
            .into()
    }
}

/// Kürzt einen Text auf höchstens `max` Zeichen (mit „…“), ohne UTF-8-Zeichen zu teilen.
fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Kürzt in der Mitte und behält Anfang und Ende (bei Pfaden ist das Ende, also der Dateiname, das Wichtige).
fn shorten_middle(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max || max < 5 {
        return s.to_string();
    }
    let keep = max - 1;
    let tail = keep * 2 / 3;
    let head = keep - tail;
    let a: String = s.chars().take(head).collect();
    let b: String = s.chars().skip(n - tail).collect();
    format!("{a}…{b}")
}

/// Symbol zur Dateiart.
fn kind_icon(kind: fsops::Kind) -> Icon {
    use fsops::Kind::*;
    match kind {
        Folder => Icon::Folder,
        Image => Icon::Image,
        Video => Icon::Video,
        Audio => Icon::Music,
        Archive => Icon::Archive,
        Document => Icon::Doc,
        Code => Icon::Code,
        Text => Icon::Doc,
        Binary | Other => Icon::File,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verlauf: Neuer Ordner hängt an, nach einem Zurück schneidet ein neuer Ordner den „Vor“-Teil ab,
    /// derselbe Ordner zweimal erzeugt keinen doppelten Eintrag.
    #[test]
    fn verlauf_wie_im_browser() {
        let mut p = Panel::new(PathBuf::from("/a"));
        for d in ["/b", "/c"] {
            p.dir = PathBuf::from(d);
            p.visit();
        }
        p.visit(); // gleicher Ordner: kein Doppeleintrag
        assert_eq!(p.hist, vec![PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("/c")]);
        // zwei Schritte zurück nach /a, dann nach /d: /b und /c verfallen.
        p.hist_pos = 0;
        p.dir = PathBuf::from("/a");
        p.dir = PathBuf::from("/d");
        p.visit();
        assert_eq!(p.hist, vec![PathBuf::from("/a"), PathBuf::from("/d")]);
        assert_eq!(p.hist_pos, 1);
    }

    /// Der Verlauf bleibt bei 100 Einträgen gedeckelt.
    #[test]
    fn verlauf_ist_begrenzt() {
        let mut p = Panel::new(PathBuf::from("/0"));
        for i in 1..150 {
            p.dir = PathBuf::from(format!("/{i}"));
            p.visit();
        }
        assert_eq!(p.hist.len(), 100);
        assert_eq!(p.hist_pos, 99);
        assert_eq!(p.hist.last(), Some(&PathBuf::from("/149")));
    }

    /// Nach dem Wechsel auf `/` darf das Menü durch passive Nachrichten nicht geschlossen werden,
    /// während Escape nur das Menü schließt (ohne Markierungen zu löschen) und echte Aktionen es schließen.
    #[test]
    fn menue_bleibt_auf_wurzel_stabil() {
        let (mut app, _) = App::new();
        let _ = app.update(Message::Goto(Side::Left, PathBuf::from("/")));
        assert_eq!(app.left.dir, PathBuf::from("/"));

        let _ = app.update(Message::ToggleMenu(0));
        assert_eq!(app.menu, Some(0));

        // Passive Nachrichten dürfen das offene Menü nicht schließen.
        assert!(!App::closes_menu(&Message::ToggleMenu(0)));
        assert!(!App::closes_menu(&Message::Tick));
        assert!(!App::closes_menu(&Message::CmdDone(String::new())));
        assert!(App::closes_menu(&Message::ToggleHidden));
        let _ = app.update(Message::Tick);
        assert_eq!(app.menu, Some(0));

        // Escape schließt nur das Menü, ohne bestehende Markierungen im Panel zu löschen.
        let mark = PathBuf::from("/etc");
        app.left.marked.insert(mark.clone());
        let _ = app.update(Message::Key(Key::Named(Named::Escape), Modifiers::NONE));
        assert_eq!(app.menu, None);
        assert!(app.left.marked.contains(&mark));

        // Echte Benutzeraktionen klappen ein offenes Menü weiterhin zu.
        let _ = app.update(Message::ToggleMenu(4));
        assert_eq!(app.menu, Some(4));
        let _ = app.update(Message::ToggleHidden);
        assert_eq!(app.menu, None);
    }

    /// Alt+F1 / Alt+F2 öffnen das Laufwerks-Popup fürs linke bzw. rechte Panel;
    /// Pfeiltasten, Ziffern-Direktwahl, Enter und Escape funktionieren per Tastatur.
    #[test]
    fn laufwerks_popup_per_alt_f1_f2_und_tastatur() {
        let (mut app, _) = App::new();
        // Alt+F1 öffnet links, Alt+F2 schaltet auf rechts um.
        let _ = app.update(Message::Key(Key::Named(Named::F1), Modifiers::ALT));
        assert_eq!(app.drive_popup.as_ref().map(|p| p.side), Some(Side::Left));
        assert_eq!(app.active, Side::Left);

        let _ = app.update(Message::Key(Key::Named(Named::F2), Modifiers::ALT));
        assert_eq!(app.drive_popup.as_ref().map(|p| p.side), Some(Side::Right));
        assert_eq!(app.active, Side::Right);

        // Zwei Test-Laufwerke hinterlegen und per Pfeil + Enter auswählen.
        app.drives = vec![
            drives::Drive {
                label: "System".into(),
                path: PathBuf::from("/"),
                kind: drives::DriveKind::Local,
                fs_type: "ext4".into(),
                device: None,
                space: None,
                ejectable: false,
                gvfs: false,
            },
            drives::Drive {
                label: "Temp".into(),
                path: PathBuf::from("/tmp"),
                kind: drives::DriveKind::Usb,
                fs_type: "exfat".into(),
                device: None,
                space: None,
                ejectable: true,
                gvfs: false,
            },
        ];
        app.drive_popup.as_mut().unwrap().selected = 0;
        let _ = app.update(Message::Key(Key::Named(Named::ArrowDown), Modifiers::NONE));
        assert_eq!(app.drive_popup.as_ref().map(|p| p.selected), Some(1));

        let _ = app.update(Message::Key(Key::Named(Named::Enter), Modifiers::NONE));
        assert!(app.drive_popup.is_none());
        assert_eq!(app.right.dir, PathBuf::from("/tmp"));

        // Direktwahl per Taste „1“ wechselt links auf „/“.
        let _ = app.update(Message::Key(Key::Named(Named::F1), Modifiers::ALT));
        app.drives.insert(
            0,
            drives::Drive {
                label: "System".into(),
                path: PathBuf::from("/"),
                kind: drives::DriveKind::Local,
                fs_type: "ext4".into(),
                device: None,
                space: None,
                ejectable: false,
                gvfs: false,
            },
        );
        let _ = app.update(Message::Key(Key::Character("1".into()), Modifiers::NONE));
        assert!(app.drive_popup.is_none());
        assert_eq!(app.left.dir, PathBuf::from("/"));

        // Escape schließt das Popup ohne Panelwechsel.
        let _ = app.update(Message::Key(Key::Named(Named::F1), Modifiers::ALT));
        assert!(app.drive_popup.is_some());
        let _ = app.update(Message::Key(Key::Named(Named::Escape), Modifiers::NONE));
        assert!(app.drive_popup.is_none());
    }

    /// Synchronisation erkennt gezielt markierte oder per Cursor angewählte Unterordner
    /// und erlaubt sogar den Abgleich zweier verschiedener Unterordner im selben Elternverzeichnis.
    #[test]
    fn sync_waehlt_markierte_oder_angewaehlte_unterordner() {
        let base = std::env::temp_dir().join(format!("rcommander-sync-scope-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let p_left = base.join("links");
        let p_right = base.join("rechts");
        let sub_l = p_left.join("projekte");
        let sub_r = p_right.join("projekte");
        let sub_a = p_left.join("ordner_a");
        let sub_b = p_left.join("ordner_b");
        for d in [&sub_l, &sub_r, &sub_a, &sub_b] {
            std::fs::create_dir_all(d).unwrap();
        }

        let (mut app, _) = App::new();
        let _ = app.navigate(Side::Left, p_left.clone(), Some(sub_l.clone()));
        let _ = app.navigate(Side::Right, p_right.clone(), Some(sub_r.clone()));

        // Fall 1: Nichts markiert, Cursor steht auf zwei Ordnern -> Panels sind Standard, Unterordner per 1 Klick wählbar.
        let (panel_pair, selected_pair, use_sel) = app.sync_targets();
        assert_eq!(panel_pair, Some((p_left.clone(), p_right.clone())));
        assert_eq!(selected_pair, Some((sub_l.clone(), sub_r.clone())));
        assert!(!use_sel);

        // Fall 2: Links ein Unterordner explizit markiert -> Unterordner-Paar wird sofort aktiv gewählt.
        app.left.marked.insert(sub_l.clone());
        let (_, selected_pair, use_sel) = app.sync_targets();
        assert_eq!(selected_pair, Some((sub_l.clone(), sub_r.clone())));
        assert!(use_sel);

        // Fall 3: Beide Panels im selben Elternordner, aber zwei verschiedene Unterordner angewählt -> trotzdem synchronisierbar!
        app.left.marked.clear();
        let _ = app.navigate(Side::Left, p_left.clone(), Some(sub_a.clone()));
        let _ = app.navigate(Side::Right, p_left.clone(), Some(sub_b.clone()));
        let (panel_pair, selected_pair, use_sel) = app.sync_targets();
        assert_eq!(panel_pair, None);
        assert_eq!(selected_pair, Some((sub_a, sub_b)));
        assert!(use_sel);

        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod shorten_tests {
    use super::shorten_middle;

    #[test]
    fn mitte_kuerzen_behaelt_ende() {
        assert_eq!(shorten_middle("kurz", 10), "kurz");
        let r = shorten_middle("Development/Hacker_Terminal/target/debug/build/datei.rs", 30);
        assert_eq!(r.chars().count(), 30);
        assert!(r.ends_with("datei.rs") && r.starts_with("Develop") && r.contains('…'));
    }
}
