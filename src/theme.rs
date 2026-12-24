//! Colours, type sizes and icons.

use rune::{Color, Icon, TextStyle};
use std::sync::LazyLock;

pub struct Theme {
    pub canvas: Color,
    pub paper: Color,
    pub ink: Color,
    pub soft: Color,
    pub faint: Color,
    /// The line through done tasks: lighter than their words, which stay readable.
    pub strike: Color,
    pub line: Color,
    /// Around the field at the bottom, which is to be seen first.
    pub rim: Color,
    pub hover: Color,
    /// Behind a choice of several, and behind the one chosen.
    pub track: Color,
    pub raised: Color,
    /// Behind the open note and the current place. Without colour: that marks what can be used.
    pub pick: Color,
    /// The accent as text and icons, as a fill with its border and what is drawn on it, and faint.
    pub accent: Color,
    pub fill: Color,
    pub edge: Color,
    pub on_fill: Color,
    pub tint: Color,
    pub code: Color,
    pub pop: Color,
    pub shade: Color,
    pub danger: Color,
    pub on_danger: Color,
    /// The check in a box filled with `edge`.
    pub check: Color,
}

pub struct Accent {
    pub name: &'static str,
    /// What is filled with it, on dark and on light.
    pub dark: u32,
    pub light: u32,
    /// On light only: the border such a fill needs, and the deeper shade that reads as text.
    edge: u32,
    text: u32,
}

/// The first is the app's own: between the beak and the book of its penguin.
pub const ACCENTS: [Accent; 6] = [
    Accent { name: "Apricot", dark: 0xffb35c, light: 0xffab4a, edge: 0xb86a0c, text: 0x955000 },
    Accent { name: "Citron", dark: 0xd5e35b, light: 0xd0de4c, edge: 0x7a8614, text: 0x5a6500 },
    Accent { name: "Coral", dark: 0xff9a85, light: 0xff8d76, edge: 0xc04c34, text: 0xad3a22 },
    Accent { name: "Mint", dark: 0x7fe0b4, light: 0x62d3a1, edge: 0x1f8a60, text: 0x0e6a46 },
    Accent { name: "Glacier", dark: 0x78dbe6, light: 0x5dcedb, edge: 0x17808d, text: 0x0c6470 },
    Accent { name: "Yellow", dark: 0xffcd42, light: 0xffcd42, edge: 0xb57f0c, text: 0x855a00 },
];

fn rgb(hex: u32, a: f32) -> Color {
    Color::srgb(hex).alpha(a)
}

fn light(accent: &Accent) -> Theme {
    Theme {
        canvas: rgb(0xf4f4f6, 1.0),
        paper: rgb(0xffffff, 1.0),
        ink: rgb(0x1b1c1f, 1.0),
        soft: rgb(0x5c5d64, 1.0),
        faint: rgb(0x696a71, 1.0),
        strike: rgb(0x696a71, 0.5),
        line: rgb(0xe2e2e6, 1.0),
        rim: rgb(0xc3c4cb, 1.0),
        hover: rgb(0x1b1c1f, 0.045),
        track: rgb(0x1b1c1f, 0.08),
        raised: rgb(0xffffff, 1.0),
        pick: rgb(0x1b1c1f, 0.11),
        accent: rgb(accent.text, 1.0),
        fill: rgb(accent.light, 1.0),
        edge: rgb(accent.edge, 1.0),
        on_fill: rgb(0x22242a, 1.0),
        tint: rgb(accent.light, 0.22),
        code: rgb(0xf3f3f5, 1.0),
        pop: rgb(0xffffff, 1.0),
        shade: rgb(0x1b1c1f, 0.12),
        danger: rgb(0xc62f3b, 1.0),
        on_danger: rgb(0xffffff, 1.0),
        check: rgb(0xffffff, 1.0),
    }
}

fn dark(accent: &Accent) -> Theme {
    Theme {
        canvas: rgb(0x131416, 1.0),
        paper: rgb(0x1c1d20, 1.0),
        ink: rgb(0xf1f1f3, 1.0),
        soft: rgb(0xaaabb1, 1.0),
        faint: rgb(0x96979d, 1.0),
        strike: rgb(0x96979d, 0.5),
        line: rgb(0x303135, 1.0),
        rim: rgb(0x4d4e55, 1.0),
        hover: rgb(0xffffff, 0.06),
        track: rgb(0xffffff, 0.12),
        raised: rgb(0x55565b, 1.0),
        pick: rgb(0xffffff, 0.12),
        accent: rgb(accent.dark, 1.0),
        fill: rgb(accent.dark, 1.0),
        edge: rgb(accent.dark, 1.0),
        on_fill: rgb(0x22242a, 1.0),
        tint: rgb(accent.dark, 0.2),
        code: rgb(0x26272b, 1.0),
        pop: rgb(0x26272b, 1.0),
        shade: rgb(0x000000, 0.4),
        danger: rgb(0xff8a90, 1.0),
        on_danger: rgb(0x2a0d10, 1.0),
        check: rgb(0x22242a, 1.0),
    }
}

/// The theme for an index into `ACCENTS`.
pub fn theme(is_dark: bool, accent: usize) -> &'static Theme {
    static ALL: LazyLock<[[Theme; ACCENTS.len()]; 2]> = LazyLock::new(|| [ACCENTS.each_ref().map(light), ACCENTS.each_ref().map(dark)]);
    &ALL[usize::from(is_dark)][accent.min(ACCENTS.len() - 1)]
}

pub fn style(size: f32, weight: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(line)
}

pub const BODY_SIZE: f32 = 16.0;
pub const BODY_LINE: f32 = 27.0;

/// Outline icons on a 24-unit grid.
macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {
        $(pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">"#,
                $body, "</g>"
            ),
        };)*
    };
}

icons! {
    NOTE = r#"<path d="M6 3h9l4 4v14H6zM9 12h7M9 16h5"/>"#;
    TASKS = r#"<path d="m4 7 1.5 1.5L8.5 5M4 16l1.5 1.5L8.5 14M12 7h8M12 16h8"/>"#;
    FOLDER = r#"<path d="M3.5 7a2 2 0 0 1 2-2H9l2 2.5h7.5a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>"#;
    NEW = r#"<path d="M12 5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-6M10 14l.6-3L18 3.6 20.4 6 13 13.4z"/>"#;
    SEARCH = r#"<circle cx="11" cy="11" r="6"/><path d="m20 20-4.6-4.6"/>"#;
    TRASH = r#"<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.8 12.5h9.4L17.5 7M10 10.5v5.5M14 10.5v5.5"/>"#;
    RESTORE = r#"<path d="M8.500 5.500 4.800 9.200l3.700 3.700M5 9.200h9a5 5 0 0 1 0 10H9"/>"#;
    MORE = r#"<path stroke-width="2.6" d="M6 12h.01M12 12h.01M18 12h.01"/>"#;
    CHECK = r#"<path stroke-width="3.4" d="m5 12.6 4.7 4.7 9.3-10"/>"#;
    PIN = r#"<path d="M9 4h6l-.8 6 3.3 3.5h-11L9.8 10zM12 13.5V20"/>"#;
    COPY = r#"<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 5.5v-.2a.8.8 0 0 0-.8-.8H6.3A1.8 1.8 0 0 0 4.500 6.300v8.4a.8.8 0 0 0 .8.8h.2"/>"#;
    CLOCK = r#"<circle cx="12" cy="12" r="7.8"/><path d="M12 7.600V12l3 1.800"/>"#;
    OUT = r#"<path d="M10.500 5.500H7a1.500 1.500 0 0 0-1.500 1.500v10A1.500 1.500 0 0 0 7 18.500h10a1.500 1.500 0 0 0 1.500-1.500v-3.500M14 5h5v5M19 5l-7.500 7.500"/>"#;
    RENAME = r#"<path d="m5 19 .7-3.700L15.500 5.500l3 3L8.700 18.300zM13.300 7.700l3 3"/>"#;
    NEW_FOLDER = r#"<path d="M3.500 7a2 2 0 0 1 2-2H9l2 2.500h7.500a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2zM12 10.700v5M9.500 13.200h5"/>"#;
    SHELF = r#"<path d="M5 4.500h4v15H5zM9 4.500h4v15H9zM13.300 5.600l3.700-1 3.200 14-3.700 1z"/>"#;
    LINK = r#"<path d="M10 14a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.7-5.7L12 7M14 10a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.7 5.7L12 17"/>"#;
    PICTURE = r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path d="m4.500 16.500 4.500-4.500 3.500 3.500 2.500-2.500 4.500 4.500"/><circle cx="15" cy="9.300" r="1.300"/>"#;
    PEN = r#"<path d="M4 20.5h16M8 16.5l-.5-4 8-8.5 4 4-8.5 8zM12 7.7l4 4"/>"#;
    PLUS = r#"<path d="M7 12h10M12 7v10"/>"#;
    GEAR = r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/>"#;
    // The shape of the "feather" icon of Feather Icons (MIT).
    FEATHER = r#"<path d="M20.240 12.240a6 6 0 0 0-8.490-8.490L5 10.500V19h8.500zM16 8 2.500 21.500M17.500 15H9"/>"#;
    // The line under it is drawn on its own: it fills up.
    GET = r#"<path d="M12 4.5v10M7.800 10.300 12 14.500l4.200-4.200"/>"#;
    HOME = r#"<path d="M4.500 11 12 4.500 19.500 11M6.500 9.500V19h11V9.500"/>"#;
    HASH = r#"<path d="M9.700 4.500 8 19.500M16 4.500l-1.700 15M5 9.300h14.500M4.500 14.700H19"/>"#;
    SUN = r#"<circle cx="12" cy="12" r="3.700"/><path d="M12 4v1.200M12 18.800V20M4 12h1.200M18.800 12H20M6.300 6.300l.9.9M16.800 16.800l.9.9M17.700 6.300l-.9.9M7.200 16.800l-.9.9"/>"#;
    MOON = r#"<path d="M19 14.200A7.500 7.500 0 0 1 9.800 5a7.500 7.500 0 1 0 9.200 9.200z"/>"#;
    // For today and for later. The sun and the moon are the light and the dark theme.
    STAR = r#"<path d="M12.00 4.60L14.29 9.44L19.61 10.13L15.71 13.81L16.70 19.07L12.00 16.50L7.30 19.07L8.29 13.81L4.39 10.13L9.71 9.44z"/>"#;
    HOURGLASS = r#"<path d="M7 4.500h10M7 19.500h10M8.500 4.500v3.200c0 1.900 3.500 2.900 3.500 4.300s-3.500 2.400-3.500 4.300v3.200M15.500 4.500v3.200c0 1.900-3.500 2.900-3.500 4.300s3.500 2.400 3.500 4.300v3.200"/>"#;
    BELL = r#"<path d="M6.500 16.500c1.200-1.300 1.500-2.700 1.500-5.500a4 4 0 0 1 8 0c0 2.800.3 4.200 1.500 5.500zM10.500 19.200a1.700 1.700 0 0 0 3 0"/>"#;
    CALENDAR = r#"<path d="M6 6h12a1.500 1.500 0 0 1 1.500 1.500v10.500a1.500 1.500 0 0 1-1.500 1.500H6A1.500 1.500 0 0 1 4.500 18V7.500A1.500 1.500 0 0 1 6 6zM4.500 10.500h15M8.500 4v3.500M15.500 4v3.500"/>"#;
    CHECKBOX = r#"<rect x="4.500" y="4.500" width="15" height="15" rx="3.500"/><path d="m8.500 12.300 2.500 2.500 4.800-5.200"/>"#;
    BULLETS = r#"<path d="M10 7h9.500M10 12h9.500M10 17h9.500"/><path stroke-width="2.800" d="M5.500 7h.01M5.500 12h.01M5.500 17h.01"/>"#;
    NUMBERS = r#"<path d="M11 7h8.500M11 17h8.500M4.800 5.200 6.300 4.500V9.500M4.700 15.500c.3-1.500 3-1.500 3 .1 0 1.200-1.500 2-3 3.900h3.200"/>"#;
    HEADING = r#"<path stroke-width="2" d="M6.500 5v14M17.500 5v14M6.500 12h11"/>"#;
    SUBHEADING = r#"<path d="M7.500 7v10.500M16.500 7v10.500M7.500 12.200h9"/>"#;
    QUOTE = r#"<path stroke-width="2.400" d="M5.500 5.500v13"/><path d="M10 8h9.500M10 12h9.500M10 16h6"/>"#;
    TABLE = r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 10h16M12 10v9"/>"#;
    CODE = r#"<path d="m8.500 7.500-4.500 4.500 4.500 4.500M15.500 7.500l4.500 4.500-4.500 4.500"/>"#;
    RULE = r#"<path d="M4 12h16"/><path stroke-opacity="0.450" d="M7 7h10M7 17h10"/>"#;
    ROW = r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path fill="currentColor" fill-opacity="0.300" d="M4 9.700h16v4.600H4z"/>"#;
    COLUMN = r#"<rect x="4" y="5" width="16" height="14" rx="2"/><path fill="currentColor" fill-opacity="0.300" d="M9.300 5h5.400v14H9.300z"/>"#;
    MINIMIZE = r#"<path d="M7 12h10"/>"#;
    MAXIMIZE = r#"<rect x="7" y="7" width="10" height="10" rx="1.5"/>"#;
    UNMAXIMIZE = r#"<path d="M9.5 7h6A1.5 1.5 0 0 1 17 8.5v6"/><rect x="7" y="9.5" width="7.5" height="7.5" rx="1.5"/>"#;
    BACK = r#"<path d="m14.5 6-6 6 6 6"/>"#;
    FORWARD = r#"<path d="m9.5 6 6 6-6 6"/>"#;
    UP = r#"<path d="m7 14 5-5 5 5"/>"#;
    DOWN = r#"<path d="m7 10 5 5 5-5"/>"#;
    CLOSE = r#"<path d="m7.5 7.5 9 9M16.5 7.5l-9 9"/>"#;
}

pub static PENGUIN: Icon = Icon::svg("penguin", include_str!("../assets/penguin.svg"));
