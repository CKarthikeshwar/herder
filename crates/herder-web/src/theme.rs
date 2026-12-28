//! Light or dark, as the person picks it: kept in this browser, never following the system.

use leptos::prelude::*;

use crate::icons::Icon;

/// Where the pick is kept in this browser.
const KEY: &str = "herder-theme";

/// The window's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    fn name(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// The kept pick; dark when there is none.
pub fn kept() -> Theme {
    match storage().and_then(|s| s.get_item(KEY).ok().flatten()).as_deref() {
        Some("light") => Theme::Light,
        _ => Theme::Dark,
    }
}

/// Puts `theme` on the page, and keeps it.
pub fn apply(theme: Theme) {
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = root.set_attribute("data-theme", theme.name());
    }
    if let Some(storage) = storage() {
        let _ = storage.set_item(KEY, theme.name());
    }
}

/// The two-way switch at the sidebar's foot.
// screen: theme-switch
#[component]
pub fn ThemeSwitch() -> impl IntoView {
    let theme = RwSignal::new(kept());
    Effect::new(move |_| apply(theme.get()));
    let pick = move |which: Theme, label: &'static str, icon: &'static str| {
        view! {
            <button
                role="radio"
                aria-checked=move || (theme.get() == which).to_string()
                data-theme-pick=which.name()
                on:click=move |_| theme.set(which)
            >
                <Icon name=icon />
                {label}
            </button>
        }
    };
    view! {
        <div class="theme-switch" role="radiogroup" aria-label="Theme">
            {pick(Theme::Light, "Light", "sun")}
            {pick(Theme::Dark, "Dark", "moon")}
        </div>
    }
}
