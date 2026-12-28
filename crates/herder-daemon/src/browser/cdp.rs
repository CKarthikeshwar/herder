//! A connection to a Chromium browser's DevTools protocol: commands answered by id, and every
//! event broadcast to whoever listens. One WebSocket carries the browser and its page, the
//! page's commands and events tagged with its `sessionId`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// Time a command gets to be answered.
const TIMEOUT: Duration = Duration::from_secs(30);

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>;

/// The DevTools connection.
pub struct Cdp {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
    next: AtomicU64,
    events: broadcast::Sender<Value>,
}

impl Cdp {
    /// Connects to the browser's DevTools at `127.0.0.1:port`, `path` as its
    /// `DevToolsActivePort` file names it.
    pub async fn connect(port: u16, path: &str) -> Result<Arc<Self>> {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .context("connecting to the browser")?;
        let url = format!("ws://127.0.0.1:{port}{path}");
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(256 << 20))
            .max_frame_size(Some(256 << 20));
        let (ws, _) = tokio_tungstenite::client_async_with_config(url, stream, Some(config))
            .await
            .context("opening the browser's DevTools")?;
        let (mut sink, mut source) = ws.split();
        let (out, mut outgoing) = mpsc::unbounded_channel::<String>();
        let pending: Pending = Arc::default();
        let (events, _) = broadcast::channel(512);
        tokio::spawn(async move {
            while let Some(text) = outgoing.recv().await {
                if sink.send(Message::text(text)).await.is_err() {
                    break;
                }
            }
        });
        {
            let (pending, events) = (Arc::clone(&pending), events.clone());
            tokio::spawn(async move {
                while let Some(Ok(message)) = source.next().await {
                    let Message::Text(text) = message else { continue };
                    let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
                        continue;
                    };
                    match value.get("id").and_then(Value::as_u64) {
                        Some(id) => {
                            let waiter = pending
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .remove(&id);
                            if let Some(waiter) = waiter {
                                let answer = match value.get("error") {
                                    Some(error) => Err(anyhow!(
                                        "{}",
                                        error.get("message").and_then(Value::as_str).unwrap_or("browser error")
                                    )),
                                    None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
                                };
                                let _ = waiter.send(answer);
                            }
                        }
                        None => {
                            let _ = events.send(value);
                        }
                    }
                }
                // The browser is gone: every waiting command fails.
                pending.lock().unwrap_or_else(PoisonError::into_inner).clear();
            });
        }
        Ok(Arc::new(Self {
            out,
            pending,
            next: AtomicU64::new(1),
            events,
        }))
    }

    /// Runs `method` with `params`, on the page `session` when given, else the browser.
    pub async fn call(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = session.into();
        }
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, tx);
        if self.out.send(message.to_string()).is_err() {
            bail!("the browser closed");
        }
        match tokio::time::timeout(TIMEOUT, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => bail!("the browser closed"),
            Err(_) => {
                self.pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id);
                bail!("the browser did not answer {method} in time")
            }
        }
    }

    /// Every event from now on.
    pub fn events(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }
}
