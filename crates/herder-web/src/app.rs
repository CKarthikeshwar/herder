//! The app: the client, the passkeys it signs in with, and the machines as the client last
//! listed them, which every screen reads.

use std::sync::Arc;

use herder_client_core::{Client, Demo, Machine};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::passkey::Passkeys;
use crate::providers_view::Runs;
use crate::shell::Shell;
use crate::splash::Splash;
use crate::welcome::Welcome;

/// The demo fleet the apps offer, as recorded for them (scripts/record-demo.sh).
const DEMO: &str = include_str!("../../../apple/HerderKit/Sources/HerderKit/Resources/demo.json");

/// The IndexedDB database the browser's profile lives in: its machines and device keys.
const PROFILE: &str = "herder";

/// What every screen works with.
#[derive(Clone)]
pub struct Ctx {
    /// The browser's herder client.
    pub client: Client,
    /// How the person signs in.
    pub passkeys: Passkeys,
    /// Every machine this browser is signed in to, as the client last listed them.
    pub machines: RwSignal<Vec<Machine>>,
    /// The logins and installs this browser started, which Activity lists.
    pub runs: Runs,
}

/// Mounts the app on the page, with the browser's profile and passkeys, which also sign
/// what a machine wants a fresh assertion for.
pub fn start() {
    // The person's pick of light or dark, before anything draws.
    crate::theme::apply(crate::theme::kept());
    let passkeys = Passkeys::browser();
    let client = Client::open_with_passkey(
        PROFILE.to_owned(),
        // Named, so the person's devices tell this browser from their others.
        format!(
            "{}/{} ({})",
            crate::people::THIS_CLIENT,
            env!("CARGO_PKG_VERSION"),
            crate::fleet_people::this_browser()
        ),
        Arc::new(passkeys.clone()),
    );
    match client {
        Ok(client) => leptos::mount::mount_to_body(move || {
            view! { <App client=client passkeys=passkeys /> }
        }),
        Err(err) => leptos::mount::mount_to_body(move || {
            view! {
                <main class="fatal">
                    <h1>"herder cannot start in this browser"</h1>
                    <p>{err.to_string()}</p>
                </main>
            }
        }),
    }
}

/// What every screen works with, over `client`, its machines following the client's.
fn ctx(client: Client, passkeys: Passkeys) -> Ctx {
    let machines = RwSignal::new(client.machines());
    let watched = client.clone();
    spawn_local(async move {
        let changes = watched.changes();
        // Until the screens that read them are gone, as the demo's are once it is left.
        while changes.next().await {
            if machines.try_set(watched.machines()).is_some() {
                break;
            }
        }
    });
    Ctx {
        runs: Runs::new(client.clone()),
        client,
        passkeys,
        machines,
    }
}

/// The app over `client`, signing in with `passkeys`: the launch splash, then the welcome page
/// until the browser is signed in to a machine, and the window once it is. The welcome page
/// opens the demo, whose window has a band that leaves it.
#[component]
pub fn App(client: Client, passkeys: Passkeys) -> impl IntoView {
    let ctx = ctx(client, passkeys);
    let machines = ctx.machines;
    let signed_in = move || machines.with(|machines| !machines.is_empty());
    let ready = Signal::derive(move || {
        machines.with(|machines| crate::lists::ready(machines, &crate::fleet::places(machines)))
    });
    let demo = RwSignal::new(None::<Client>);
    let explore = Callback::new(move |()| match serde_json::from_str::<Demo>(DEMO) {
        Ok(recorded) => demo.set(Some(Client::open_demo(recorded))),
        Err(err) => leptos::logging::error!("the demo is not one: {err}"),
    });
    let leave = Callback::new(move |()| demo.set(None));
    // Opened by the herder-ck launcher with a one-time code: pair with this machine.
    let pairing = RwSignal::new(None::<Result<(), String>>);
    pair_from_address(&ctx.client, pairing);
    let welcome = ctx.clone();
    let passkeys = ctx.passkeys.clone();
    // The demo's screens, and what they read, live while it shows.
    let window = move || match demo.get() {
        Some(client) => {
            let demo = self::ctx(client, passkeys.clone());
            view! { <Shell ctx=demo leave_demo=leave /> }.into_any()
        }
        None => {
            let welcome = welcome.clone();
            let ctx = ctx.clone();
            view! {
                <Show when=signed_in fallback=move || view! {
                    {move || match pairing.get() {
                        Some(Ok(())) => Some(view! { <p class="local-pair status">"Signing in to this computer…"</p> }.into_any()),
                        Some(Err(why)) => Some(view! {
                            <p class="local-pair error">{format!("Could not sign in to this computer: {why}. Open herder-ck from the Start menu again.")}</p>
                        }.into_any()),
                        None => None,
                    }}
                    <Welcome ctx=welcome.clone() demo=explore />
                }>
                    <Shell ctx=ctx.clone() />
                </Show>
            }
            .into_any()
        }
    };
    view! {
        <Splash ready=ready />
        {window}
    }
}

/// Pairs with the machine the address's `#pair=` fragment names, put there by the herder-ck
/// launcher, unless this browser is signed in to it already; the fragment is taken out of the
/// address first, so a reload never sends the used code again. `pairing` is `Some(Ok)` while
/// it pairs, `Some(Err)` when it failed.
fn pair_from_address(client: &Client, pairing: RwSignal<Option<Result<(), String>>>) {
    let window = web_sys::window();
    let Some(location) = window.as_ref().map(web_sys::Window::location) else { return };
    let Some(found) = location.hash().ok().as_deref().and_then(crate::local_pair::read) else { return };
    if let Some(history) = window.as_ref().and_then(|w| w.history().ok()) {
        let path = location.pathname().unwrap_or_else(|_| "/".to_owned());
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
    }
    if client.machines().iter().any(|machine| machine.fingerprint == found.fingerprint) {
        return;
    }
    pairing.set(Some(Ok(())));
    let client = client.clone();
    spawn_local(async move {
        let paired = client.pair_with_code(vec![found.address], found.fingerprint, found.code).await;
        match paired {
            Ok(_) => pairing.set(None),
            Err(err) => pairing.set(Some(Err(err.to_string()))),
        }
    });
}
