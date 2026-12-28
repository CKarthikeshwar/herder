//! The search box (Ctrl+K, or ⌘K): one field that finds a session, a project, a machine or a
//! page, and opens it; arrows move, Enter opens, Escape closes.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::icons::Icon;
use crate::palette_match::matches;

/// Something the search box finds.
#[derive(Clone)]
pub struct Item {
    /// What it is called.
    pub title: String,
    /// What sets it apart: a session's state and machine, say.
    pub detail: String,
    /// Its kind, as the row's tag shows it: Session, Project, Machine, Go.
    pub kind: &'static str,
    /// Opening it.
    pub run: Callback<()>,
}

/// The search box, over the window while `shown`.
// screen: palette
#[component]
pub fn Palette(shown: RwSignal<bool>, items: Signal<Vec<Item>>) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let at = RwSignal::new(0usize);
    let input = NodeRef::<leptos::html::Input>::new();
    // Ctrl+K or ⌘K opens it, anywhere; again, or Escape, closes it.
    let _ = window_event_listener(leptos::ev::keydown, move |ev| {
        if (ev.ctrl_key() || ev.meta_key()) && !ev.alt_key() && ev.key().eq_ignore_ascii_case("k") {
            ev.prevent_default();
            shown.update(|shown| *shown = !*shown);
        }
    });
    Effect::new(move |_| {
        if shown.get() {
            query.set(String::new());
            at.set(0);
            if let Some(input) = input.get() {
                let _ = input.focus();
            }
        }
    });
    let found = Signal::derive(move || {
        let query = query.get();
        items.with(|items| {
            items
                .iter()
                .filter(|item| matches(&query, &item.title, &item.detail))
                .take(40)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let run = move |item: &Item| {
        shown.set(false);
        item.run.run(());
    };
    let keydown = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Escape" => {
            ev.prevent_default();
            shown.set(false);
        }
        "ArrowDown" => {
            ev.prevent_default();
            let n = found.with(Vec::len);
            if n > 0 {
                at.update(|at| *at = (*at + 1) % n);
            }
        }
        "ArrowUp" => {
            ev.prevent_default();
            let n = found.with(Vec::len);
            if n > 0 {
                at.update(|at| *at = (*at + n - 1) % n);
            }
        }
        "Enter" => {
            ev.prevent_default();
            if let Some(item) = found.with(|found| found.get(at.get()).cloned()) {
                run(&item);
            }
        }
        _ => {}
    };
    // The chosen row stays in sight as the arrows move.
    Effect::new(move |_| {
        let at = at.get();
        if let Some(row) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector(&format!(".palette-row[data-index=\"{at}\"]")).ok().flatten())
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        {
            row.scroll_into_view_with_bool(false);
        }
    });
    let rows = move || {
        let found = found.get();
        if found.is_empty() {
            return view! { <p class="palette-empty">"Nothing matches."</p> }.into_any();
        }
        found
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let chosen = move || at.get() == i;
                let title = item.title.clone();
                let detail = item.detail.clone();
                let kind = item.kind;
                view! {
                    <button
                        class="palette-row"
                        role="option"
                        aria-selected=move || chosen().to_string()
                        data-index=i
                        on:mousemove=move |_| if at.get_untracked() != i { at.set(i) }
                        on:click=move |_| run(&item)
                    >
                        <span class="palette-title">{title}</span>
                        <span class="palette-detail">{detail}</span>
                        <span class="palette-kind">{kind}</span>
                    </button>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <Show when=move || shown.get()>
            <div class="palette-scrim" on:click=move |_| shown.set(false)></div>
            <div class="palette" role="dialog" aria-label="Search">
                <label class="palette-field">
                    <Icon name="search" />
                    <input
                        node_ref=input
                        type="text"
                        placeholder="Search sessions, projects, machines, pages"
                        aria-label="Search"
                        prop:value=move || query.get()
                        on:input=move |ev| {
                            query.set(event_target_value(&ev));
                            at.set(0);
                        }
                        on:keydown=keydown
                    />
                    <kbd>"Esc"</kbd>
                </label>
                <div class="palette-list" role="listbox">{rows}</div>
            </div>
        </Show>
    }
}
