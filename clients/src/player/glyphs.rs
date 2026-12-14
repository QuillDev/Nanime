use rune::Icon;

macro_rules! glyph {
    ($name:ident, $paths:literal) => {
        pub static $name:Icon=Icon {
            name:concat!("player-",stringify!($name)), view:24.,
            body:concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" stroke-linecap="round">"#,$paths,"</g>"),
        };
    }
}

glyph!(
    PLAY,
    r#"<path fill="currentColor" d="M6 4Q6 2 8 3L21 11Q22 12 21 13L8 21Q6 22 6 20Z"/>"#
);
glyph!(
    PAUSE,
    r#"<path fill="currentColor" d="M5 4h4v16H5zM15 4h4v16h-4z"/>"#
);
glyph!(
    REWIND,
    r#"<path d="M3 2.5V7h4.5M3 7l2.5-2A9.5 9.5 0 1 1 2.5 12"/>"#
);
glyph!(
    FORWARD,
    r#"<path d="M21 2.5V7h-4.5M21 7l-2.5-2A9.5 9.5 0 1 0 21.5 12"/>"#
);
glyph!(NEXT, r#"<path d="M5 4l12 8-12 8zM20 4v16"/>"#);
glyph!(
    EPISODES,
    r#"<path d="M2 5h20M2 12h10M2 19h7M16 11l6 4.5-6 4.5z"/>"#
);
glyph!(
    CC,
    r#"<rect x="2" y="4" width="20" height="16" rx="3"/><path d="M10 10c-5-5-5 9 0 4M18 10c-5-5-5 9 0 4"/>"#
);
glyph!(
    VOLUME,
    r#"<path d="M2 9h4l5-5v16l-5-5H2zM15 8q4 4 0 8M18 4q8 8 0 16"/>"#
);
glyph!(
    MUTED,
    r#"<path d="M2 9h4l5-5v16l-5-5H2zM16 9l6 6M16 15l6-6"/>"#
);
glyph!(FULL, r#"<path d="M4 9V4h5M15 4h5v5M4 15v5h5M15 20h5v-5"/>"#);
glyph!(EXIT, r#"<path d="M4 9h5V4M15 4v5h5M4 15h5v5M15 20v-5h5"/>"#);
