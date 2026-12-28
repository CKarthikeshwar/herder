//! The window's icons: line drawings on a 24-unit grid, stroked in the text's colour, so they
//! sit with the type in either theme.

use leptos::prelude::*;

/// The drawing an icon is made of, by name; an unknown name draws nothing.
fn drawing(name: &str) -> &'static str {
    match name {
        "edit" => r#"<path d="M4 20h4l10.5-10.5a2.1 2.1 0 0 0-4-4L4 16v4ZM13.5 6.5l4 4"/>"#,
        "board" => r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M9 4v16M15 4v16"/>"#,
        "chat" => r#"<path d="M20 12.5a7.5 7.5 0 0 1-11.2 6.5L4 20l1.1-4.4A7.5 7.5 0 1 1 20 12.5Z"/>"#,
        "plug" => r#"<path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0V8ZM12 17v4"/>"#,
        "bot" => r#"<rect x="4" y="8" width="16" height="12" rx="3"/><path d="M12 8V4M9 14h.01M15 14h.01"/>"#,
        "spark" => r#"<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8L12 3Z"/>"#,
        "hub" => r#"<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="8.5"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>"#,
        "people" => r#"<circle cx="9" cy="9" r="3.5"/><path d="M3 20a6 6 0 0 1 12 0M16 5.5a3.5 3.5 0 0 1 0 7M18 14.5a6 6 0 0 1 3 5.5"/>"#,
        "user" => r#"<circle cx="12" cy="9" r="4"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/>"#,
        "keys" => r#"<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6.5 10h.01M10 10h.01M13.5 10h.01M17 10h.01M8 14h8"/>"#,
        "server" => r#"<rect x="3.5" y="4" width="17" height="7" rx="2"/><rect x="3.5" y="13" width="17" height="7" rx="2"/><path d="M7.5 7.5h.01M7.5 16.5h.01"/>"#,
        "folder" => r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2.5h7a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-10Z"/>"#,
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "chev-d" => r#"<path d="M6 9l6 6 6-6"/>"#,
        "chev-l" => r#"<path d="M15 6l-6 6 6 6"/>"#,
        "sun" => r#"<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M4.2 4.2l1.4 1.4M18.4 18.4l1.4 1.4M2.5 12h2M19.5 12h2M4.2 19.8l1.4-1.4M18.4 5.6l1.4-1.4"/>"#,
        "moon" => r#"<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z"/>"#,
        "pulse" => r#"<path d="M3 12h4l2.5-6 5 12 2.5-6h4"/>"#,
        "sort" => r#"<path d="M7 4v16M4 7l3-3 3 3M17 20V4M14 17l3 3 3-3"/>"#,
        "bell" => r#"<path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15L6 16ZM10 20.5a2 2 0 0 0 4 0"/>"#,
        "search" => r#"<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>"#,
        _ => "",
    }
}

/// An icon, beside a label that names it: hidden from screen readers.
#[component]
pub fn Icon(name: &'static str) -> impl IntoView {
    view! {
        <svg class="ico" viewBox="0 0 24 24" aria-hidden="true" inner_html=drawing(name)></svg>
    }
}
