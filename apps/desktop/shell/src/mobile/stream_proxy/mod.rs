//! Local loopback HTTP range proxy (`127.0.0.1:0`) for the WebAudio / Mobile playback engine.
//!
//! On Android (or when `libmpv` is unavailable), the WebView's `<audio>` / `<video>` elements
//! and WebAudio DSP graph play resolved YouTube Music streams and encrypted `.seao` v2 offline
//! containers through a loopback server protected by a 256-bit CSPRNG per-process token:
//! - [`http`]: Request parsing, strict WebView CORS allowlists, range/header helpers, and
//!   upstream request builders.
//! - [`offline`]: RAM-only `.seao` v2 AEAD cover and seekable `HTTP 206` audio decryption.
//! - [`server`]: Connection handler with constant-time token checks, bounded `HTTP 206` upstream
//!   resume, and immediate permit release on client disconnect.

mod http;
mod offline;
mod server;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_upstream;

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use reqwest::{redirect, Client};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    time::Instant,
};

use crate::{auth::Auth, offline::OfflineSource, ytm::USER_AGENT};

use http::is_allowed_remote_target;
use server::handle_connection;

const MAX_REGISTERED: usize = 256;
const MAX_ACTIVE_CONNECTIONS: usize = 32;
const HEADER_TIMEOUT: Duration = Duration::from_secs(5);
const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const UPSTREAM_READ_TIMEOUT: Duration = Duration::from_secs(25);

// All listeners in this process share the limit. Admit before spawning a task,
// rather than accumulating waiting sockets/futures when an unauthenticated peer floods us.
static CONNECTION_SLOTS: OnceLock<Arc<Semaphore>> = OnceLock::new();

fn global_connection_slots() -> Arc<Semaphore> {
    CONNECTION_SLOTS.get_or_init(|| Arc::new(Semaphore::new(MAX_ACTIVE_CONNECTIONS))).clone()
}

struct AdmittedConnection {
    socket: TcpStream,
    _permit: OwnedSemaphorePermit,
    header_deadline: Instant,
}

fn admit_connection(
    socket: TcpStream,
    slots: &Arc<Semaphore>,
    header_timeout: Duration,
) -> Option<AdmittedConnection> {
    let permit = slots.clone().try_acquire_owned().ok()?;
    Some(AdmittedConnection {
        socket,
        _permit: permit,
        header_deadline: Instant::now() + header_timeout,
    })
}

#[derive(Clone, Debug)]
pub enum ProxyTarget {
    Remote {
        url: String,
        user_agent: Option<String>,
    },
    Offline(OfflineSource),
}

struct Inner {
    targets: HashMap<String, ProxyTarget>,
    order: VecDeque<String>,
    covers_dir: Option<PathBuf>,
    auth: Option<Arc<Auth>>,
}

#[derive(Clone)]
pub struct StreamProxy {
    port: u16,
    token: String,
    inner: Arc<Mutex<Inner>>,
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("OS CSPRNG unavailable for stream proxy token");
    let mut out = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

impl StreamProxy {
    /// Starts the loopback proxy on an ephemeral port (`127.0.0.1:0`).
    pub fn start() -> Option<Self> {
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
        let _ = std_listener.set_nonblocking(true);
        let port = std_listener.local_addr().ok()?.port();
        let token = random_token();
        let inner = Arc::new(Mutex::new(Inner {
            targets: HashMap::new(),
            order: VecDeque::new(),
            covers_dir: None,
            auth: None,
        }));

        let http = Client::builder()
            .user_agent(USER_AGENT)
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 {
                    attempt.error("too many redirects")
                } else if is_allowed_remote_target(attempt.url().as_str()) {
                    attempt.follow()
                } else {
                    attempt.error("blocked redirect target")
                }
            }))
            // A byte-range proxy must preserve the upstream representation and its offsets.
            .no_gzip()
            .no_brotli()
            .no_zstd()
            .connect_timeout(UPSTREAM_CONNECT_TIMEOUT)
            .read_timeout(UPSTREAM_READ_TIMEOUT)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(60))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(8)
            .build()
            .unwrap_or_else(|_| Client::new());

        let proxy_token = token.clone();
        let proxy_inner = inner.clone();
        let slots = global_connection_slots();

        tauri::async_runtime::spawn(async move {
            let Ok(listener) = TcpListener::from_std(std_listener) else { return };
            loop {
                let Ok((socket, _)) = listener.accept().await else { continue };
                let _ = socket.set_nodelay(true);
                let Some(connection) = admit_connection(socket, &slots, HEADER_TIMEOUT) else { continue };
                let client = http.clone();
                let tok = proxy_token.clone();
                let state = proxy_inner.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = handle_connection(connection, client, &tok, state).await;
                });
            }
        });

        log::info!("local stream proxy listening on 127.0.0.1:{port}");
        Some(Self { port, token, inner })
    }

    pub fn configure_offline(&self, covers_dir: PathBuf, auth: Arc<Auth>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.covers_dir = Some(covers_dir);
        guard.auth = Some(auth);
    }

    fn insert_target(&self, key: &str, target: ProxyTarget) -> String {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.targets.contains_key(key) {
            guard.order.retain(|registered| registered != key);
        } else if guard.order.len() >= MAX_REGISTERED {
            if let Some(oldest) = guard.order.pop_front() {
                guard.targets.remove(&oldest);
            }
        }
        guard.order.push_back(key.to_owned());
        guard.targets.insert(key.to_owned(), target);
        format!("http://127.0.0.1:{}/stream/{}/{}", self.port, self.token, key)
    }

    /// Registers a resolved remote stream under `key` and returns its local proxy URL.
    pub fn register(&self, key: &str, url: String, user_agent: Option<String>) -> String {
        self.insert_target(key, ProxyTarget::Remote { url, user_agent })
    }

    /// Registers an encrypted offline `.seao` container under `key` and returns its local proxy URL.
    pub fn register_offline(&self, key: &str, source: OfflineSource) -> String {
        self.insert_target(key, ProxyTarget::Offline(source))
    }

    /// Returns the local proxy URL for a cached encrypted cover hash.
    pub fn cover_url(&self, hash: &str) -> String {
        format!("http://127.0.0.1:{}/cover/{}/{}", self.port, self.token, hash)
    }

    pub fn clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.targets.clear();
        guard.order.clear();
    }
}
