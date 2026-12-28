//! Telling the person when a session needs them: the count in the tab's title, and, once they
//! turn it on, a browser notification while the tab is out of sight, which opens the session.

use std::collections::HashMap;

use herder_protocol::{SessionId, SessionStatus};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Notification, NotificationOptions, NotificationPermission};

use crate::fleet::Place;
use crate::icons::Icon;
use crate::session_view::Opened;

/// What changed in a session that is worth a notification.
fn news(before: Option<SessionStatus>, now: SessionStatus) -> Option<&'static str> {
    let waits = |s: SessionStatus| matches!(s, SessionStatus::NeedsYou | SessionStatus::NeedsLogin);
    match (before, now) {
        (Some(b), n) if waits(n) && !waits(b) => Some(if n == SessionStatus::NeedsLogin {
            "Needs a login"
        } else {
            "Needs you"
        }),
        (Some(b), SessionStatus::Error) if b != SessionStatus::Error => Some("Failed"),
        (Some(SessionStatus::Running), SessionStatus::Idle) => Some("Finished"),
        _ => None,
    }
}

/// Whether the browser lets this page notify.
fn allowed() -> bool {
    Notification::permission() == NotificationPermission::Granted
}

/// Whether the browser can notify at all, which a page not on https or localhost cannot.
fn supported() -> bool {
    web_sys::window()
        .is_some_and(|w| js_sys::Reflect::has(&w, &"Notification".into()).unwrap_or(false))
}

/// Watches `places`: keeps the waiting count in the tab's title, and notifies of what changed
/// while the tab is hidden; a notification opens its session.
pub fn watch(places: Memo<Vec<Place>>, open: Callback<Opened>) {
    let seen = StoredValue::new(None::<HashMap<String, SessionStatus>>);
    Effect::new(move |_| {
        places.with(|places| {
            let waiting: usize = places.iter().map(Place::waiting).sum();
            if let Some(document) = web_sys::window().and_then(|w| w.document()) {
                document.set_title(&match waiting {
                    0 => "herder-ck".to_owned(),
                    n => format!("({n}) herder-ck"),
                });
            }
            let now: HashMap<String, SessionStatus> = places
                .iter()
                .flat_map(|p| p.sessions.iter().map(|row| (row.id.clone(), row.status)))
                .collect();
            let hidden = web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| d.hidden());
            seen.update_value(|seen| {
                if let Some(before) = seen.as_ref()
                    && hidden
                    && supported()
                    && allowed()
                {
                    for place in places {
                        for row in &place.sessions {
                            if let Some(what) = news(before.get(&row.id).copied(), row.status) {
                                show(&row.title, &format!("{what} · {}", place.name), Opened {
                                    via: row.via.clone(),
                                    session_id: SessionId::new(row.id.clone()),
                                }, open);
                            }
                        }
                    }
                }
                *seen = Some(now);
            });
        });
    });
}

fn show(title: &str, body: &str, opened: Opened, open: Callback<Opened>) {
    let options = NotificationOptions::new();
    options.set_body(body);
    options.set_tag(opened.session_id.as_str());
    let Ok(notification) = Notification::new_with_options(title, &options) else {
        return;
    };
    let click = Closure::<dyn FnMut()>::new(move || {
        if let Some(w) = web_sys::window() {
            let _ = w.focus();
        }
        open.run(opened.clone());
    });
    notification.set_onclick(Some(click.as_ref().unchecked_ref()));
    click.forget();
}

/// The sidebar's row that turns notifications on, while the browser has not been asked.
// screen: notify-row
#[component]
pub fn NotifyRow() -> impl IntoView {
    let asked = RwSignal::new(!supported() || Notification::permission() != NotificationPermission::Default);
    let ask = move |_| {
        if let Ok(promise) = Notification::request_permission() {
            leptos::task::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
                asked.set(true);
            });
        }
    };
    view! {
        <Show when=move || !asked.get()>
            <button class="row notify-row" data-action="notifications" on:click=ask>
                <span class="row-icon" aria-hidden="true"><Icon name="bell" /></span>
                <span class="row-name">"Turn on notifications"</span>
            </button>
        </Show>
    }
}
