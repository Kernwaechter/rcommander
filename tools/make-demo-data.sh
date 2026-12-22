#!/bin/sh
# Erzeugt die Demo-Daten für tools/make-screenshots.sh (Standard: /tmp/rc-demo).
set -eu
D=${DEMO:-/tmp/rc-demo}
H=$D/home
P=$H/Projekte/wetterstation
B=$H/Backup/wetterstation
mkdir -p "$P"/src "$P"/docs "$P"/assets "$P"/target/debug "$P"/tests "$P"/examples "$P"/benches "$B"/src "$B"/docs "$H"/Musik/Album "$H"/.config
for d in Dokumente Downloads Bilder Videos Schreibtisch; do mkdir -p "$H/$d"; done
cat > "$P/README.md" <<'EOF'
# Wetterstation

Kleines Rust-Projekt, das Messwerte eines **BME280**-Sensors ausliest und als
JSON bereitstellt.

## Features

- Temperatur, Luftfeuchte und Luftdruck alle 10 Sekunden
- Ausgabe als JSON oder CSV
- Läuft auf dem Raspberry Pi und auf dem Desktop

## Schnellstart

```rust
fn main() {
    let werte = sensor::lesen().expect("Sensor nicht erreichbar");
    println!("{:.1} °C", werte.temperatur);
}
```

| Größe      | Einheit | Genauigkeit |
|------------|---------|-------------|
| Temperatur | °C      | ±0,5        |
| Luftdruck  | hPa     | ±1          |

> Tipp: Mit `cargo run --release` startet die Station im Dauerbetrieb.
EOF
printf '[package]\nname = "wetterstation"\nversion = "0.3.0"\nedition = "2024"\n\n[dependencies]\nserde = { version = "1", features = ["derive"] }\nserde_json = "1"\n' > "$P/Cargo.toml"
printf 'mod sensor;\n\nfn main() {\n    let werte = sensor::lesen().expect("Sensor nicht erreichbar");\n    println!("{}", serde_json::to_string(&werte).unwrap());\n}\n' > "$P/src/main.rs"
echo "pub fn lesen() {}" > "$P/src/sensor.rs"
echo "Messreihen 2026" > "$P/docs/messreihen.txt"
for f in notizen.txt .gitignore LICENSE CHANGELOG.md build.sh Makefile tests/sensor.rs; do echo "$f" > "$P/$f"; done
head -c 3000 /dev/urandom > "$P/assets/logo.png"
head -c 52000 /dev/zero > "$P/target/debug/wetterstation"
cp "$P/Cargo.toml" "$B/"; sed -i 's/0.3.0/0.2.0/' "$B/Cargo.toml"
cp "$P/src/main.rs" "$B/src/"; echo alt > "$B/src/sensor.rs"
echo "Messreihen 2025" > "$B/docs/messreihen.txt"; echo z > "$B/docs/archiv.txt"; cp "$P/README.md" "$B/"
touch -d '2026-12-01' "$B/docs/messreihen.txt" "$B/src/sensor.rs"
for i in 1 2 3 4 5 6; do
    ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=$((300+i*80)):duration=2" -c:a aac "$H/Musik/Album/0$i - Titel $i.m4a"
done
echo "Demo-Daten in $D"
