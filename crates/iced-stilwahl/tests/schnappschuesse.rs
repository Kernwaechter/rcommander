//! Rendert die Demo-Oberfläche headless (tiny-skia, ohne Fenster und GPU)
//! in allen sechs Kombinationen aus Stil und Helligkeit als PNG.
//!
//! Läuft nur auf Wunsch:
//!
//! ```text
//! ICED_BACKEND=tiny-skia cargo test --test schnappschuesse -- --ignored
//! ```
//!
//! Die Bilder landen in `schnappschuesse/`. Existiert ein Bild schon, wird
//! das neue damit verglichen (Regressionstest); zum Neuerzeugen das Bild
//! löschen.

#[allow(dead_code)]
#[path = "../examples/demo.rs"]
mod demo;

use iced::Settings;
use iced_stilwahl::{Design, Helligkeit, Stil};
use iced_test::Simulator;

#[test]
#[ignore = "erzeugt Bilder; nur auf Wunsch laufen lassen"]
fn schnappschuesse_aller_stile() {
    for stil in Stil::ALLE {
        for hell in [Helligkeit::Hell, Helligkeit::Dunkel] {
            let mut anwendung = demo::Demo::neu();
            anwendung.design = Design::neu(stil, hell);

            let mut simulator =
                Simulator::with_size(Settings::default(), (900.0, 1500.0), anwendung.view());
            let bild = simulator
                .snapshot(&anwendung.design.theme())
                .expect("Rendern muss klappen");

            let name = format!(
                "schnappschuesse/{}-{}",
                stil.kurzname().to_lowercase(),
                if hell.ist_dunkel() { "dunkel" } else { "hell" }
            );
            assert!(
                bild.matches_image(&name).expect("PNG lesen oder schreiben"),
                "{name} weicht vom gespeicherten Bild ab"
            );
        }
    }
}
