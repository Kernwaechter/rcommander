//! Eingebettete SVG-Symbole (Linienstil, 24×24). Die Farbe wird beim Zeichnen gesetzt,
//! deshalb sind die Quellen weiß; so passen sie zu hellem und dunklem Schema.

use iced::widget::svg;
use iced::{Color, Element, Length};

/// Linien-Symbol aus einem Pfad-Inneren.
macro_rules! line {
    ($inner:expr) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"##,
            $inner,
            "</svg>"
        )
        .as_bytes()
    };
}

/// Gefülltes Symbol.
macro_rules! solid {
    ($inner:expr) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff">"##,
            $inner,
            "</svg>"
        )
        .as_bytes()
    };
}

/// Alle Symbole der Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Folder,
    File,
    Image,
    Music,
    Video,
    Archive,
    Code,
    Doc,
    Up,
    Home,
    Swap,
    Mirror,
    Eye,
    Refresh,
    Plus,
    Drive,
    Link,
    Trash,
    Copy,
    Move,
    NewFolder,
    Edit,
    Search,
    Terminal,
    Download,
    Desktop,
    Palette,
    Back,
    Forward,
    Star,
    History,
    Globe,
    Usb,
    Eject,
    ChevronDown,
    Sync,
    ArrowRight,
    ArrowLeft,
    Ban,
    Alert,
    Equal,
    Info,
    Check,
}

impl Icon {
    /// Die SVG-Quelle des Symbols.
    fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Folder => solid!(r#"<path d="M2 6.5A2.5 2.5 0 0 1 4.5 4H9l2 2.2h8.5A2.5 2.5 0 0 1 22 8.7v9A2.5 2.5 0 0 1 19.5 20h-15A2.5 2.5 0 0 1 2 17.5z"/>"#),
            Icon::File => line!(r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>"#),
            Icon::Image => line!(r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="m21 16-5-5-8 8"/>"#),
            Icon::Music => line!(r#"<path d="M9 18V5l11-2v13"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="17.5" cy="16" r="2.5"/>"#),
            Icon::Video => line!(r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m10 9.5 5 2.5-5 2.5z"/>"#),
            Icon::Archive => line!(r#"<rect x="3" y="3" width="18" height="5" rx="1"/><path d="M5 8v11a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8M10 12h4"/>"#),
            Icon::Code => line!(r#"<path d="m8 8-5 4 5 4M16 8l5 4-5 4M14 5l-4 14"/>"#),
            Icon::Doc => line!(r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M9 13h6M9 17h6"/>"#),
            Icon::Up => line!(r#"<path d="m5 12 7-7 7 7M12 19V5"/>"#),
            Icon::Home => line!(r#"<path d="M3 11 12 3l9 8M5 10v10h5v-6h4v6h5V10"/>"#),
            Icon::Swap => line!(r#"<path d="M7 4 3 8l4 4M3 8h14M17 20l4-4-4-4M21 16H7"/>"#),
            Icon::Mirror => line!(r#"<rect x="3" y="4" width="8" height="16" rx="1.5"/><rect x="13" y="4" width="8" height="16" rx="1.5"/><path d="M8 12h8m-3-3 3 3-3 3"/>"#),
            Icon::Eye => line!(r#"<path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>"#),
            Icon::Refresh => line!(r#"<path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/>"#),
            Icon::Back => line!(r#"<path d="M19 12H5M12 19l-7-7 7-7"/>"#),
            Icon::Forward => line!(r#"<path d="M5 12h14M12 5l7 7-7 7"/>"#),
            Icon::Star => line!(r#"<path d="M12 2l3.1 6.3 6.9 1-5 4.9 1.2 6.9L12 17.8 5.8 21.1 7 14.2 2 9.3l6.9-1z"/>"#),
            Icon::Globe => line!(r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>"#),
            Icon::Usb => line!(r#"<rect x="7" y="8" width="10" height="12" rx="2"/><path d="M9 8V4h6v4M11 6h2"/>"#),
            Icon::Eject => line!(r#"<path d="M12 5 5 14h14zM5 18h14"/>"#),
            Icon::ChevronDown => line!(r#"<path d="m6 9 6 6 6-6"/>"#),
            Icon::Sync => line!(r#"<path d="M21 12a9 9 0 0 0-15.5-6.3L3 8m0-5v5h5M3 12a9 9 0 0 0 15.5 6.3L21 16m0 5v-5h-5"/>"#),
            Icon::ArrowRight => line!(r#"<path d="M5 12h14m-6-6 6 6-6 6"/>"#),
            Icon::ArrowLeft => line!(r#"<path d="M19 12H5m6-6-6 6 6 6"/>"#),
            Icon::Ban => line!(r#"<circle cx="12" cy="12" r="9"/><path d="M5.6 5.6 18.4 18.4"/>"#),
            Icon::Info => line!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5h.01"/>"#),
            Icon::Check => line!(r#"<path d="m5 12.5 4.5 4.5L19 7.5"/>"#),
            Icon::Alert => line!(r#"<path d="M12 3 2.5 19.5h19zM12 9v5M12 17h.01"/>"#),
            Icon::Equal => line!(r#"<path d="M5 9h14M5 15h14"/>"#),
            Icon::History => line!(r#"<path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/>"#),
            Icon::Plus => line!(r#"<path d="M12 5v14M5 12h14"/>"#),
            Icon::Drive => line!(r#"<rect x="3" y="13" width="18" height="7" rx="2"/><path d="M3 13 6 5h12l3 8M7 16.5h.01"/>"#),
            Icon::Link => line!(r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#),
            Icon::Trash => line!(r#"<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>"#),
            Icon::Copy => line!(r#"<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/>"#),
            Icon::Move => line!(r#"<path d="M5 12h14m-5-5 5 5-5 5M3 5v14"/>"#),
            Icon::NewFolder => line!(r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 11v5M9.5 13.5h5"/>"#),
            Icon::Edit => line!(r#"<path d="M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16z"/>"#),
            Icon::Search => line!(r#"<circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/>"#),
            Icon::Terminal => line!(r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M12 15h5"/>"#),
            Icon::Download => line!(r#"<path d="M12 4v11m-5-5 5 5 5-5M4 20h16"/>"#),
            Icon::Palette => line!(r#"<circle cx="13.5" cy="6.5" r="1"/><circle cx="17.5" cy="10.5" r="1"/><circle cx="8.5" cy="7.5" r="1"/><circle cx="6.5" cy="12.5" r="1"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.9 0 1.6-.7 1.6-1.6 0-.4-.2-.8-.5-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.6 1.6-1.6H16c3 0 5.5-2.5 5.5-5.5C21.5 6 17.4 2 12 2z"/>"#),
            Icon::Desktop => line!(r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>"#),
        }
    }
}

/// Zeichnet ein Symbol in gegebener Größe und Farbe.
pub fn icon<'a, M: 'a>(icon: Icon, size: f32, color: Color) -> Element<'a, M> {
    svg(svg::Handle::from_memory(icon.bytes()))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}
