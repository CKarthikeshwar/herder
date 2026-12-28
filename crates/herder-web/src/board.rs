//! The Board: every machine's tasks in one list, what waits for the person first, and the row
//! each task is everywhere it is listed.

use leptos::prelude::*;

use crate::fleet::{self, SessionRow};
use crate::lists::{Listed, Sort};
use crate::lists_view::{AgentInfo, SortMenu, Tasks};
use crate::session_view::Opened;

/// The Board (`BoardView`): every task of the fleet but the chats, what waits for the person
/// first, then the rest in the sections its sort makes; the person's own agent pinned on top.
/// A task opens its session.
// screen: board
#[component]
pub fn Board(
    listed: Memo<Listed>,
    sort: RwSignal<Sort>,
    agent: Signal<Option<AgentInfo>>,
    open: Callback<Opened>,
) -> impl IntoView {
    view! {
        <div class="list-tools">
            <SortMenu sort=sort choices=Sort::BOARD />
        </div>
        <Tasks listed=listed agent=agent open=open empty="No tasks yet. Start one with New session." />
    }
}

/// The session the window has open, which its row marks wherever it is listed.
#[derive(Clone, Copy)]
pub struct OpenSession(pub Signal<Option<String>>);

/// A project's letter: the first of its name, as its badge shows it.
pub fn project_letter(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "·".to_owned(), |c| c.to_uppercase().collect())
}

/// A task (`TaskListRow`): its state's glyph and its title, and under it what it is doing in
/// its state's colour, with its project and machine on the right.
// screen: task-row
#[component]
pub fn TaskRow(row: SessionRow, machine: String, open: Callback<Opened>) -> impl IntoView {
    let opened = Opened {
        via: row.via.clone(),
        session_id: herder_protocol::SessionId::new(row.id.clone()),
    };
    let class = fleet::status_class(row.status);
    let now = match row.summary.as_deref().map(str::trim) {
        Some(summary) if !summary.is_empty() => {
            format!("{} · {summary}", fleet::status_text(row.status))
        }
        _ => fleet::status_text(row.status).to_owned(),
    };
    let current = use_context::<OpenSession>().map(|open| open.0);
    let id = row.id.clone();
    let is_open = move || {
        current
            .is_some_and(|current| current.with(|open| open.as_deref() == Some(id.as_str())))
            .then_some("true")
    };
    let project = row.project.as_ref().map(|(_, name)| {
        view! {
            <span class="project-letter" title=name.clone()>{project_letter(name)}</span>
        }
    });
    view! {
        <li class="session" data-session=row.id.clone()>
            <button class="task-row" aria-current=is_open on:click=move |_| open.run(opened.clone())>
                <span class=format!("glyph {class}") aria-hidden="true"></span>
                <span class="task-text">
                    <span class="session-title">{row.title.clone()}</span>
                    <span class=format!("task-now task-line {class}")>
                        <span class="now-text">{now}</span>
                        <span class="task-where">
                            {project}
                            <span class="machine-name">{machine}</span>
                        </span>
                    </span>
                </span>
            </button>
        </li>
    }
}
