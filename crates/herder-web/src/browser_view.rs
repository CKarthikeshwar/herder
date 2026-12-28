//! The session's browser, live: the page its agent has open in the browser herder runs for it,
//! as pictures that come as the page changes; a click, a key, a scroll or an address here
//! acts in that browser, so the person can take over, to sign in, say, and hand it back.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use herder_protocol::{BrowserInput, CommandBody, CommandResult, HostId, SessionId};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use crate::app::Ctx;

/// What the panel shows.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    /// Asking for the first time.
    Loading,
    /// The agent has not opened a browser.
    Closed,
    /// The page, as a picture's object URL, with the page's size in CSS pixels.
    Page { src: Option<String>, width: u32, height: u32 },
    /// The machine could not be asked.
    Failed(String),
}

/// A picture's bytes as an object URL the page may show under its CSP.
fn object_url(bytes: &[u8]) -> Option<String> {
    object_url_typed(bytes, "image/jpeg")
}

fn object_url_typed(bytes: &[u8], media_type: &str) -> Option<String> {
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(media_type);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    web_sys::Url::create_object_url_with_blob(&blob).ok()
}

/// The browser panel of the session `session_id` on `host`.
// screen: browser-pane
#[component]
pub fn BrowserPane(ctx: Ctx, host: HostId, session_id: SessionId, comment: Callback<String>) -> impl IntoView {
    let shown = RwSignal::new(Shown::Loading);
    // Whether the next click points at an element, for the prompt, instead of clicking it.
    let pointing = RwSignal::new(false);
    let note = RwSignal::new(None::<String>);
    let url = RwSignal::new(String::new());
    let title = RwSignal::new(String::new());
    let typed = RwSignal::new(String::new());
    let editing = RwSignal::new(false);
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = Arc::clone(&alive);
        on_cleanup(move || alive.store(false, Ordering::SeqCst));
    }
    // Asks for pictures while the panel shows: the machine answers with a new one, or after a
    // moment with none.
    {
        let (client, host, session_id, alive) = (ctx.client.clone(), host.clone(), session_id.clone(), Arc::clone(&alive));
        spawn_local(async move {
            let mut seq = 0u64;
            let mut last_src: Option<String> = None;
            while alive.load(Ordering::SeqCst) {
                let asked = client
                    .send(host.clone(), CommandBody::ViewBrowser { session_id: session_id.clone(), after: seq })
                    .await;
                if !alive.load(Ordering::SeqCst) {
                    break;
                }
                match asked {
                    Ok(CommandResult::BrowserView { open: false, .. }) => {
                        seq = 0;
                        shown.set(Shown::Closed);
                        gloo_timers::future::sleep(Duration::from_secs(2)).await;
                    }
                    Ok(CommandResult::BrowserView { seq: latest, frame, url: at, title: named, .. }) => {
                        seq = latest;
                        if !editing.get_untracked() {
                            url.set(at.clone());
                        }
                        title.set(named);
                        match frame {
                            Some(frame) => {
                                let src = object_url(&frame.data.0);
                                if let Some(old) = last_src.take() {
                                    let _ = web_sys::Url::revoke_object_url(&old);
                                }
                                last_src.clone_from(&src);
                                shown.set(Shown::Page { src, width: frame.width, height: frame.height });
                            }
                            None => {
                                if matches!(shown.get_untracked(), Shown::Loading | Shown::Closed | Shown::Failed(_)) {
                                    shown.set(Shown::Page { src: None, width: 1280, height: 800 });
                                }
                            }
                        }
                    }
                    Ok(_) => gloo_timers::future::sleep(Duration::from_secs(2)).await,
                    Err(err) => {
                        shown.set(Shown::Failed(err.to_string()));
                        gloo_timers::future::sleep(Duration::from_secs(3)).await;
                    }
                }
            }
            if let Some(old) = last_src {
                let _ = web_sys::Url::revoke_object_url(&old);
            }
        });
    }
    let act = {
        let (client, host, session_id) = (ctx.client.clone(), host.clone(), session_id.clone());
        move |input: BrowserInput| {
            let (client, host, session_id) = (client.clone(), host.clone(), session_id.clone());
            spawn_local(async move {
                let _ = client.send(host, CommandBody::BrowserInput { session_id, input }).await;
            });
        }
    };
    let pick = {
        let (client, host, session_id) = (ctx.client.clone(), host.clone(), session_id.clone());
        move |x: f64, y: f64| {
            let (client, host, session_id) = (client.clone(), host.clone(), session_id.clone());
            spawn_local(async move {
                let input = BrowserInput::Pick { x, y };
                match client.send(host, CommandBody::BrowserInput { session_id, input }).await {
                    Ok(CommandResult::BrowserPicked { url, description }) => {
                        comment.run(format!("On the page {url}, this element:\n```\n{description}\n```\n"));
                        note.set(Some("Added to your message: say what to change.".to_owned()));
                    }
                    Ok(_) => note.set(Some("Could not point at that.".to_owned())),
                    Err(err) => note.set(Some(err.to_string())),
                }
            });
        }
    };
    let surface = NodeRef::<leptos::html::Div>::new();
    let click = {
        let act = act.clone();
        move |ev: leptos::ev::MouseEvent| {
            let Shown::Page { width, height, .. } = shown.get_untracked() else { return };
            let Some(img) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
            let rect = img.get_bounding_client_rect();
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                return;
            }
            let x = (f64::from(ev.client_x()) - rect.left()) / rect.width() * f64::from(width);
            let y = (f64::from(ev.client_y()) - rect.top()) / rect.height() * f64::from(height);
            if pointing.get_untracked() {
                pointing.set(false);
                pick(x, y);
                return;
            }
            if let Some(surface) = surface.get_untracked() {
                let _ = surface.focus();
            }
            act(BrowserInput::Click { x, y });
        }
    };
    let keydown = {
        let act = act.clone();
        move |ev: leptos::ev::KeyboardEvent| {
            if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
                return;
            }
            let key = ev.key();
            let special = [
                "Enter", "Tab", "Escape", "Backspace", "Delete", "ArrowDown", "ArrowUp", "ArrowLeft",
                "ArrowRight", "PageDown", "PageUp", "Home", "End",
            ];
            if special.contains(&key.as_str()) {
                ev.prevent_default();
                act(BrowserInput::Key { key });
            } else if key.chars().count() == 1 {
                ev.prevent_default();
                act(BrowserInput::Type { text: key });
            }
        }
    };
    let paste = {
        let act = act.clone();
        move |ev: web_sys::ClipboardEvent| {
            if let Some(text) = ev.clipboard_data().and_then(|data| data.get_data("text/plain").ok()) {
                ev.prevent_default();
                act(BrowserInput::Type { text });
            }
        }
    };
    let wheel = {
        let act = act.clone();
        move |ev: leptos::ev::WheelEvent| {
            ev.prevent_default();
            act(BrowserInput::Scroll { dy: ev.delta_y() as i64 });
        }
    };
    let go = {
        let act = act.clone();
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            editing.set(false);
            let address = typed.get_untracked().trim().to_owned();
            if !address.is_empty() {
                act(BrowserInput::Open { url: address });
            }
        }
    };
    let back = {
        let act = act.clone();
        move |_| act(BrowserInput::Back)
    };
    let body = move || match shown.get() {
        Shown::Loading => view! { <p class="browser-note">"Looking for the agent's browser…"</p> }.into_any(),
        Shown::Closed => view! {
            <div class="browser-note">
                <strong>"No browser open yet"</strong>
                <span>"When the agent opens a page to check its work, it shows here live. You can ask it to: “open the app and check it in the browser”."</span>
            </div>
        }
        .into_any(),
        Shown::Failed(why) => view! { <p class="browser-note error">{why}</p> }.into_any(),
        Shown::Page { src, .. } => match src {
            Some(src) => view! {
                <img class="browser-frame" src=src alt=move || format!("The agent's browser: {}", title.get()) draggable="false" on:click=click.clone() />
            }
            .into_any(),
            None => view! { <p class="browser-note">"Waiting for the page…"</p> }.into_any(),
        },
    };
    view! {
        <section class="browser-pane" aria-label="The agent's browser">
            <form class="browser-bar" on:submit=go>
                <button type="button" class="icon-button" title="Back" aria-label="Back" on:click=back>
                    <span aria-hidden="true">"‹"</span>
                </button>
                <input
                    class="browser-address mono"
                    type="text"
                    aria-label="Address"
                    spellcheck="false"
                    prop:value=move || if editing.get() { typed.get() } else { url.get() }
                    on:focus=move |_| {
                        typed.set(url.get_untracked());
                        editing.set(true);
                    }
                    on:blur=move |_| editing.set(false)
                    on:input=move |ev| typed.set(event_target_value(&ev))
                />
                <button
                    type="button"
                    class="secondary browser-point"
                    aria-pressed=move || pointing.get().to_string()
                    title="Click something on the page to tell the agent about it"
                    on:click=move |_| {
                        note.set(None);
                        pointing.update(|on| *on = !*on);
                    }
                >
                    {move || if pointing.get() { "Click an element…" } else { "Point" }}
                </button>
                <span class="browser-live" title="The agent's own browser, on its machine">"Live"</span>
            </form>
            <div
                class="browser-surface"
                class:pointing=move || pointing.get()
                node_ref=surface
                tabindex="0"
                on:keydown=keydown
                on:paste=paste
                on:wheel=wheel
            >
                {body}
            </div>
            <p class="browser-hint">
                {move || note.get().unwrap_or_else(|| if pointing.get() {
                    "Click the element you mean: it goes into your message, for you to say what to change.".to_owned()
                } else {
                    "Click into the page to take over: your clicks and typing go to the agent's browser.".to_owned()
                })}
            </p>
        </section>
    }
}

/// A screenshot the agent took, as a thumbnail in its tool call that opens full size.
// screen: browser-shot
#[component]
pub fn BrowserShot(ctx: Ctx, host: HostId, session_id: SessionId, number: u32, image: RwSignal<Option<(String, u64)>>) -> impl IntoView {
    let src = RwSignal::new(None::<Result<(String, u64), String>>);
    spawn_local(async move {
        let asked = ctx.client.send(host, CommandBody::BrowserShot { session_id, number }).await;
        src.set(Some(match asked {
            Ok(CommandResult::BrowserShot { frame: Some(frame) }) => {
                let size = frame.data.0.len() as u64;
                object_url_typed(&frame.data.0, "image/png")
                    .map(|url| (url, size))
                    .ok_or_else(|| "The screenshot could not be shown.".to_owned())
            }
            Ok(_) => Err("This screenshot is no longer kept.".to_owned()),
            Err(err) => Err(err.to_string()),
        }));
    });
    on_cleanup(move || {
        if let Some(Some(Ok((url, _)))) = src.try_get_untracked() {
            let _ = web_sys::Url::revoke_object_url(&url);
        }
    });
    move || match src.get() {
        None => view! { <span class="thumb loading browser-shot" aria-label="Loading the screenshot"></span> }.into_any(),
        Some(Ok((url, size))) => {
            let shown = url.clone();
            view! {
                <button class="thumb browser-shot" title="Open full size" on:click=move |_| image.set(Some((shown.clone(), size)))>
                    <img src=url alt=format!("Screenshot {number} the agent took") />
                </button>
            }
            .into_any()
        }
        Some(Err(why)) => view! { <span class="secondary-text browser-shot-missing">{why}</span> }.into_any(),
    }
}
