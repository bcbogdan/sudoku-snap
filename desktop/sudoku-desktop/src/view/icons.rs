//! The web app's icons, from `app/components/Icon.tsx`.

use rune::Icon;

macro_rules! icon {
    ($name:ident, $label:literal, $body:literal) => {
        pub static $name: Icon = Icon {
            name: $label,
            view: 24.0,
            body: concat!(
                "<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" ",
                "stroke-linecap=\"round\" stroke-linejoin=\"round\">",
                $body,
                "</g>"
            ),
        };
    };
}

icon!(PLUS, "plus", r#"<path d="M12 4v16M4 12h16"/>"#);
icon!(
    CAMERA,
    "camera",
    r#"<path d="M8 5l1-2h6l1 2h3a2 2 0 012 2v12a2 2 0 01-2 2H5a2 2 0 01-2-2V7a2 2 0 012-2z"/><circle cx="12" cy="12" r="4"/>"#
);
icon!(
    PENCIL,
    "pencil",
    r#"<path d="M4 16L16 4a2.1 2.1 0 013 3L7 19l-4 1zM14 6l3 3"/>"#
);
icon!(
    UNDO,
    "undo",
    r#"<path d="M9 4L4 9l5 5M4 9h10a6 6 0 010 12h-3"/>"#
);
icon!(
    DELETE,
    "delete",
    r#"<path d="M9 5h11v14H9l-6-7zM12 9l5 6M17 9l-5 6"/>"#
);
icon!(CHECK, "check", r#"<path d="M5 12l4 4L19 6"/>"#);
icon!(
    ALERT,
    "alert",
    r#"<path d="M12 3l10 18H2zM12 9v5"/><circle cx="12" cy="17" r="1" fill="currentColor" stroke="none"/>"#
);
icon!(
    COPY,
    "copy",
    r#"<rect x="8" y="3" width="12" height="15" rx="2"/><path d="M8 6H6a2 2 0 00-2 2v11a2 2 0 002 2h8a2 2 0 002-2v-1"/>"#
);
icon!(
    ARROW_RIGHT,
    "arrow-right",
    r#"<path d="M4 12h16M14 6l6 6-6 6"/>"#
);
icon!(
    CHEVRON_LEFT,
    "chevron-left",
    r#"<path d="M15 4l-8 8 8 8"/>"#
);
icon!(
    HALF_DISC,
    "half-disc",
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 3a9 9 0 000 18z" fill="currentColor" stroke="none"/>"#
);
icon!(CIRCLE, "circle", r#"<circle cx="12" cy="12" r="9"/>"#);
icon!(MINUS, "minus", r#"<path d="M4 12h16"/>"#);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_match_the_web_app() {
        let web = include_str!("../../../../app/components/Icon.tsx");
        for icon in [
            &PLUS,
            &CAMERA,
            &PENCIL,
            &UNDO,
            &DELETE,
            &CHECK,
            &ALERT,
            &COPY,
            &ARROW_RIGHT,
            &CHEVRON_LEFT,
            &HALF_DISC,
        ] {
            for path in icon.body.split(" d=\"").skip(1) {
                let path = path.split('"').next().unwrap();
                assert!(web.contains(path), "{}: {path}", icon.name);
            }
        }
    }
}
