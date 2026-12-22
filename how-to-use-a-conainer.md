# Container Schritt für Schritt – am Beispiel RCommander

Diese Anleitung erklärt, was ein Container ist, warum wir RCommander in einem bauen
und wie du selbst einen Container baust und benutzt. Alle Beispiele stammen aus
diesem Projekt und lassen sich direkt ausprobieren.

## 1. Wozu das Ganze?

Ein Programm, das du auf deinem Rechner kompiliert hast, ist an die **glibc**
(die C-Standardbibliothek) deines Systems gebunden. Dein Debian hat eine sehr neue
glibc (2.43). Das fertige Binary verlangte deshalb genau diese Version und lief
auf Ubuntu 24.04, Debian 12 oder Fedora nicht:

```
libm.so.6: version `GLIBC_2.43' not found
```

Die Regel: **Man baut auf einem alten System, damit das Programm auf alten und
neuen läuft.** Ein altes System als zweiten Rechner zu pflegen ist mühsam. Ein
Container ist die einfache Lösung: ein kleines, isoliertes Linux (hier Ubuntu 22.04
mit glibc 2.35), das du in Sekunden startest und wieder wegwirfst.

## 2. Die wichtigsten Begriffe

| Begriff | Bedeutung |
|---|---|
| **Image** | Die fertige „Vorlage“: ein Dateisystem mit Ubuntu, Compiler usw. Schreibgeschützt. |
| **Container** | Ein laufender Prozess, der aus einem Image gestartet wurde. Nach `--rm` verschwindet er wieder. |
| **Containerfile** | Das Rezept, aus dem ein Image gebaut wird (bei Docker heißt es *Dockerfile*). |
| **Volume** | Ein Speicherbereich, der Container überlebt, z. B. für den Cargo-Cache. |
| **Bind-Mount** | Ein Ordner deines Rechners, der im Container sichtbar ist (`-v ordner:/ziel`). |
| **podman** | Das Programm, das Images baut und Container startet. Läuft ohne Root-Rechte und ohne Hintergrunddienst. Die Befehle entsprechen denen von Docker. |

Ein Container ist **keine virtuelle Maschine**: Er nutzt den Kernel deines Rechners
und startet deshalb in Sekundenbruchteilen.

## 3. Installation

```sh
sudo apt install podman        # Debian / Ubuntu
podman --version               # zur Kontrolle
podman run --rm docker.io/library/hello-world    # Testlauf
```

Der Testlauf lädt ein winziges Image aus dem Internet und gibt eine Begrüßung aus.
Das beweist, dass alles funktioniert.

## 4. Das Containerfile von RCommander

Datei: `packaging/container/Containerfile`

```dockerfile
FROM docker.io/library/ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential pkg-config curl ca-certificates git \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
WORKDIR /src
```

Zeile für Zeile:

- `FROM …ubuntu:22.04` – Startpunkt ist ein sauberes Ubuntu 22.04. **Hier steckt die
  alte glibc.** Willst du noch ältere Systeme erreichen, nimm z. B. `ubuntu:20.04`.
- `ENV DEBIAN_FRONTEND=noninteractive` – verhindert, dass `apt` Rückfragen stellt
  (im Container kann niemand antworten).
- `RUN apt-get install …` – installiert Compiler (`build-essential`), `curl` zum
  Herunterladen von rustup und Zertifikate für HTTPS. Danach wird der apt-Cache
  gelöscht, damit das Image klein bleibt.
- `ENV RUSTUP_HOME … CARGO_HOME … PATH` – legt fest, wo Rust installiert wird und
  dass `cargo` im Suchpfad liegt.
- `RUN curl … | sh` – installiert Rust über rustup. Die Version stable ist neu
  genug für Edition 2024.
- `WORKDIR /src` – hier wird später dein Projekt eingehängt.

Jede Zeile `RUN`, `ENV` usw. erzeugt eine **Schicht**. Podman merkt sich Schichten
und baut beim zweiten Mal nur das neu, was sich geändert hat.

## 5. Image bauen

Im Projektordner:

```sh
podman build -t rcommander-build:22.04 -f packaging/container/Containerfile packaging/container
```

- `-t` gibt dem Image einen Namen (`name:tag`).
- `-f` zeigt auf das Containerfile.
- Das letzte Argument ist der **Build-Kontext**, ein Ordner, auf den `COPY`-Befehle
  zugreifen dürften (wir kopieren nichts, deshalb reicht der kleine Ordner).

Beim ersten Mal lädt podman Ubuntu und Rust herunter (ein paar Minuten). Danach
geht es in Sekunden. Kontrolle:

```sh
podman images
```

## 6. Container starten und etwas darin tun

Interaktiv hineinschauen:

```sh
podman run --rm -it rcommander-build:22.04 bash
```

Du hast jetzt eine Shell in Ubuntu 22.04. Probiere:

```sh
ldd --version      # zeigt glibc 2.35
cargo --version
exit
```

- `--rm` löscht den Container nach dem Beenden.
- `-it` verbindet dein Terminal mit dem Container (interaktiv).

Alles, was du im Container änderst, ist beim nächsten Start weg. Genau das ist
gewollt: jeder Build beginnt sauber.

## 7. Das Projekt im Container bauen

Der Container sieht deinen Quelltext nur, wenn du den Ordner einhängst:

```sh
podman run --rm \
    -v "$PWD":/src:Z \
    -v rc-cargo-registry:/opt/cargo/registry \
    -e CARGO_TARGET_DIR=/src/target/container \
    rcommander-build:22.04 cargo build --release
```

Die Bausteine:

- `-v "$PWD":/src:Z` – dein Projektordner erscheint im Container unter `/src`.
  Das `:Z` setzt bei Systemen mit SELinux (Fedora) die nötigen Rechte; unter Debian
  schadet es nicht.
- `-v rc-cargo-registry:/opt/cargo/registry` – ein **benanntes Volume** für die
  heruntergeladenen Crates. Ohne das müsste jeder Lauf alle Abhängigkeiten neu
  laden. Das Volume legt podman selbst an.
- `-e CARGO_TARGET_DIR=…` – das Ergebnis landet in `target/container/`. So
  vermischen sich die Container-Builds nicht mit deinen normalen `target/debug`-
  und `target/release`-Ordnern.
- `cargo build --release` – der Befehl, der im Container läuft.

Das Binary liegt danach auf **deinem** Rechner unter
`target/container/release/rcommander`, weil `/src` dein Projektordner ist.

Prüfen, welche glibc es braucht:

```sh
objdump -T target/container/release/rcommander | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1
```

Erwartet: `GLIBC_2.35` (statt vorher 2.43).

## 8. Alles zusammen: das Skript

Diese Schritte stecken fertig in `tools/build-binary-container.sh`:

```sh
tools/build-binary-container.sh
```

Es baut das Image (aus dem Cache, wenn unverändert), kompiliert im Container,
kopiert das Binary nach `target/release/rcommander` und gibt die höchste benötigte
glibc aus. `tools/build-release.sh` ruft es automatisch auf und erzeugt danach
deb, rpm, AppImage, USB-Version, Flatpak und Quelltext-Archiv aus diesem Binary.

## 9. Das Ergebnis auf einem anderen System testen

Der Container taugt auch als Testrechner. Beispiel: das deb auf einem frischen
Ubuntu 22.04 entpacken und starten:

```sh
podman run --rm -v "$PWD/dist":/d:Z docker.io/library/ubuntu:22.04 sh -c \
  'cd /tmp && dpkg-deb -x /d/rcommander_1.0.0_amd64.deb x && x/usr/bin/rcommander --version'
```

Erwartet: `RCommander 1.0.0`. Andere Systeme testest du, indem du das Image
austauschst: `docker.io/library/debian:12`, `docker.io/library/fedora:latest`,
`docker.io/library/archlinux:latest`. Das Fenster selbst öffnet sich so nicht
(kein Display im Container), aber „startet das Binary überhaupt?“ ist damit
geklärt.

## 10. Aufräumen

```sh
podman images                       # Images auflisten
podman ps -a                        # Container auflisten (mit --rm meist leer)
podman volume ls                    # Volumes auflisten
podman rmi rcommander-build:22.04   # Image löschen
podman volume rm rc-cargo-registry  # Cargo-Cache löschen
podman system prune                 # ungenutzte Reste entfernen
```

Der Platz wächst schnell (mehrere GB). Mit diesen Befehlen holst du ihn zurück.
Der nächste Build lädt dann alles neu.

## 11. Häufige Probleme

| Problem | Ursache und Lösung |
|---|---|
| `permission denied` beim Schreiben nach `/src` | SELinux: `:Z` am Bind-Mount fehlt. Oder Dateien gehören root von einem früheren Lauf: `sudo chown -R $USER target/`. |
| Image lässt sich nicht laden (`unauthorized`/Timeout) | Kein Netz oder Proxy. Die Registry-Adresse `docker.io/library/…` immer voll ausschreiben. |
| Build ist jedes Mal langsam | Das Volume `rc-cargo-registry` fehlt oder wurde gelöscht. Auch ändert jede Zeile oberhalb in der Containerfile alle Schichten darunter. |
| `cargo`: „edition 2024 is not stable“ | Rust im Image zu alt. Image mit `podman build --no-cache …` neu bauen. |
| Programm läuft trotzdem nicht auf Distribution X | Es braucht weitere Bibliotheken (z. B. Wayland, Vulkan). Im Container mit dem passenden Basisimage testen (Abschnitt 9). |

## 12. Merkregeln

1. **Image = Rezept-Ergebnis, Container = Lauf davon.** Nichts im Container bleibt.
2. **Alles, was bleiben soll, liegt in einem eingehängten Ordner oder Volume.**
3. **Baue auf dem ältesten System, das du unterstützen willst.**
4. Das Containerfile gehört ins Repository: Wer es hat, baut identisch.
