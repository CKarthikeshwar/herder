//! The web app's files, served to this computer: where an install keeps its own build of
//! `crates/herder-web` (the `web` folder beside the herder binary), the daemon serves it at
//! [`ADDRESS`], so a browser on this machine opens the app without herder.sh. The page then
//! connects to the daemon's tunnel listener on loopback, as `trunk serve` does.
//!
//! Only loopback can reach it, and it serves only files under that folder, read-only.

use std::convert::Infallible;
use std::path::{Component, Path, PathBuf};

use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

/// Where the app is served.
pub const ADDRESS: &str = "127.0.0.1:7449";

/// The folder of the app's files beside the running binary, if there is one.
fn folder() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("web");
    dir.join("index.html").is_file().then_some(dir)
}

/// Serves the app until `shutdown`, when an install has one; does nothing otherwise.
pub async fn serve(shutdown: CancellationToken) {
    let Some(root) = folder() else {
        return;
    };
    let listener = match TcpListener::bind(ADDRESS).await {
        Ok(listener) => listener,
        Err(err) => {
            warn!("cannot serve the web app at {ADDRESS}: {err}");
            return;
        }
    };
    info!(address = ADDRESS, root = %root.display(), "serving the web app");
    loop {
        let stream = tokio::select! {
            () = shutdown.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(err) => {
                    debug!("the web app cannot accept: {err}");
                    continue;
                }
            },
        };
        let root = root.clone();
        tokio::spawn(async move {
            let service = service_fn(move |request| {
                let root = root.clone();
                async move { Ok::<_, Infallible>(answer(&root, &request).await) }
            });
            if let Err(err) = http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await
            {
                debug!("a web app connection failed: {err}");
            }
        });
    }
}

async fn answer(root: &Path, request: &Request<Incoming>) -> Response<Full<Bytes>> {
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return status(StatusCode::METHOD_NOT_ALLOWED);
    }
    let Some(path) = file(root, request.uri().path()) else {
        return status(StatusCode::NOT_FOUND);
    };
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let mut response = Response::new(Full::new(Bytes::from(bytes)));
            let headers = response.headers_mut();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(media_type(&path)));
            // A rebuilt app shows at the next load.
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            response
        }
        Err(_) => status(StatusCode::NOT_FOUND),
    }
}

/// The file under `root` that `path` asks for: the page itself for `/` and for any path
/// without an extension, which the app routes; `None` for a path that leaves `root`.
fn file(root: &Path, path: &str) -> Option<PathBuf> {
    let relative = Path::new(path.trim_start_matches('/'));
    if relative
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return None;
    }
    if relative.extension().is_none() {
        return Some(root.join("index.html"));
    }
    Some(root.join(relative))
}

fn media_type(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("json" | "webmanifest") => "application/json",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn status(code: StatusCode) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::new()));
    *response.status_mut() = code;
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_under_the_folder_are_served() {
        let root = Path::new("web");
        assert_eq!(file(root, "/"), Some(root.join("index.html")));
        assert_eq!(file(root, "/board"), Some(root.join("index.html")));
        assert_eq!(
            file(root, "/app-1a2b.wasm"),
            Some(root.join("app-1a2b.wasm"))
        );
        assert_eq!(file(root, "/../secret.txt"), None);
        assert_eq!(file(root, "/C:/x.txt"), None);
    }
}
