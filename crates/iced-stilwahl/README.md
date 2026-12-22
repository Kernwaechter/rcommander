# iced-stilwahl

Fluent-, Adwaita- (GNOME) und Breeze-Stil (KDE) für **iced 0.14**.
Erkennt den Desktop selbst und liefert Farben, Maße, Widget-Styles und
Layout-Bausteine, die sich auch in der Struktur unterscheiden (mittiger Titel
bei GNOME, rechtsbündige Formularbeschriftungen bei KDE, Reihenfolge der
Dialogknöpfe).

```toml
[dependencies]
iced-stilwahl = { path = "../iced-stilwahl" }   # Standard: nur Wayland, kein X11
# iced-stilwahl = { path = "...", features = ["x11"] }   # X11 zusätzlich
```

```rust
let design = Design::automatisch();            // Desktop, hell/dunkel, Akzent, Schrift
button("OK").style(design.knopf_stil(KnopfArt::Primaer))
iced::application(...).theme(|s| s.design.theme()).default_font(design.schrift())
```

* Beispiel: `cargo run --example demo` (Umschalter für Stil, hell/dunkel, Akzent)
* Überschreiben per Umgebung: `ICED_STILWAHL`, `ICED_STILWAHL_HELLIGKEIT`, `ICED_STILWAHL_AKZENT`
* Bilder ohne Fenster: `ICED_BACKEND=tiny-skia cargo test --test schnappschuesse -- --ignored`
* Live-Wechsel hell/dunkel: `iced::system::theme_changes()` (siehe Demo)
