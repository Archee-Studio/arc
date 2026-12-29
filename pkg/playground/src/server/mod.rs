pub(crate) mod assets;
pub(crate) mod http;
pub(crate) mod queue;
pub(crate) mod routes;

use std::fs;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::engine::PlaygroundEngine;
use crate::error::PlaygroundError;
use crate::server::http::{
    is_valid_loopback_host, is_valid_origin, read_request, write_json_error, write_response,
};
use crate::server::queue::PriorityQueue;
use crate::server::routes::{
    handle_knobs, handle_live, handle_model, handle_post_check, handle_post_edges, handle_post_glb,
    handle_static,
};

pub(crate) const WATCH_INTERVAL_MS: u64 = 250;
const READ_TIMEOUT_SECS: u64 = 15;

#[derive(Debug, Clone)]
pub struct PlaygroundOptions {
    pub host: String,
    pub port: u16,
    pub root_dir: PathBuf,
    pub target_file: Option<PathBuf>,
    pub knobs_dir: Option<PathBuf>,
}

impl PlaygroundOptions {
    #[must_use]
    pub fn new(root_dir: PathBuf) -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 4173,
            root_dir,
            target_file: None,
            knobs_dir: None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct SharedState {
    pub(crate) opts: PlaygroundOptions,
    pub(crate) engine: PlaygroundEngine,
    pub(crate) queue: PriorityQueue,
    pub(crate) shutdown: AtomicBool,
    pub(crate) live_epoch: Mutex<u64>,
    pub(crate) live_wake: Condvar,
}

#[derive(Debug)]
pub struct RunningPlayground {
    addr: SocketAddr,
    shared: Arc<SharedState>,
    accept_thread: Option<JoinHandle<()>>,
    watcher_thread: Option<JoinHandle<()>>,
}

impl RunningPlayground {
    #[must_use]
    pub const fn addr(&self) -> SocketAddr {
        self.addr
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.addr.port()
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    pub fn shutdown(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        {
            let mut epoch = self
                .shared
                .live_epoch
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *epoch = epoch.wrapping_add(1);
            self.shared.live_wake.notify_all();
        }
        drop(TcpStream::connect(self.addr));
        if let Some(handle) = self.accept_thread.take() {
            drop(handle.join());
        }
        if let Some(handle) = self.watcher_thread.take() {
            drop(handle.join());
        }
    }
}

impl Drop for RunningPlayground {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn start_background(opts: PlaygroundOptions) -> Result<RunningPlayground, PlaygroundError> {
    validate_loopback_bind(&opts.host)?;
    let listener = TcpListener::bind(("127.0.0.1", opts.port))?;
    let addr = listener.local_addr()?;
    let shared = Arc::new(SharedState {
        engine: PlaygroundEngine::new(opts.root_dir.clone()),
        opts,
        queue: PriorityQueue::default(),
        shutdown: AtomicBool::new(false),
        live_epoch: Mutex::new(0),
        live_wake: Condvar::new(),
    });

    let watcher_state = Arc::clone(&shared);
    let watcher_thread = thread::spawn(move || run_watcher(watcher_state));

    let accept_state = Arc::clone(&shared);
    let accept_thread = thread::spawn(move || accept_loop(&listener, &accept_state));

    Ok(RunningPlayground {
        addr,
        shared,
        accept_thread: Some(accept_thread),
        watcher_thread: Some(watcher_thread),
    })
}

pub fn serve_blocking(opts: PlaygroundOptions) -> Result<(), PlaygroundError> {
    validate_loopback_bind(&opts.host)?;
    let listener = TcpListener::bind(("127.0.0.1", opts.port))?;
    let shared = Arc::new(SharedState {
        engine: PlaygroundEngine::new(opts.root_dir.clone()),
        opts,
        queue: PriorityQueue::default(),
        shutdown: AtomicBool::new(false),
        live_epoch: Mutex::new(0),
        live_wake: Condvar::new(),
    });
    let watcher_state = Arc::clone(&shared);
    let watcher_thread = thread::spawn(move || run_watcher(watcher_state));
    accept_loop(&listener, &shared);
    shared.shutdown.store(true, Ordering::Release);
    drop(watcher_thread.join());
    Ok(())
}

fn validate_loopback_bind(host: &str) -> Result<(), PlaygroundError> {
    if host == "127.0.0.1" || host == "localhost" {
        Ok(())
    } else {
        Err(PlaygroundError::Forbidden(format!(
            "playground server only binds to loopback 127.0.0.1, got `{host}`"
        )))
    }
}

fn accept_loop(listener: &TcpListener, shared: &Arc<SharedState>) {
    for incoming in listener.incoming() {
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        let Ok(stream) = incoming else {
            continue;
        };
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        let state = Arc::clone(shared);
        drop(thread::spawn(move || {
            drop(handle_connection(stream, &state));
        }));
    }
}

fn handle_connection(mut stream: TcpStream, state: &Arc<SharedState>) -> std::io::Result<()> {
    drop(stream.set_read_timeout(Some(Duration::from_secs(READ_TIMEOUT_SECS))));
    let req = match read_request(&mut stream) {
        Ok(Some(r)) => r,
        Ok(None) => return Ok(()),
        Err(err) => {
            return write_json_error(&mut stream, 400, "Bad Request", &err.to_string());
        }
    };

    let Some(host) = req.header("host") else {
        return write_json_error(&mut stream, 403, "Forbidden", "missing Host header");
    };
    if !is_valid_loopback_host(host) {
        return write_json_error(&mut stream, 403, "Forbidden", "invalid Host header");
    }
    if let Some(origin) = req.header("origin")
        && !is_valid_origin(origin, host)
    {
        return write_json_error(&mut stream, 403, "Forbidden", "Origin mismatch");
    }

    let Some(path) = req.decoded_path.clone() else {
        return write_json_error(&mut stream, 404, "Not Found", "not found");
    };

    match (req.method.as_str(), path.as_str()) {
        ("GET", "/health") => write_response(
            &mut stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            "no-store",
            b"{\"ok\":true}",
        ),
        ("GET", "/knobs") => handle_knobs(&mut stream, state),
        ("GET", "/model") => handle_model(&mut stream, state),
        ("GET", "/live") => handle_live(&mut stream, state),
        ("POST", "/check") => handle_post_check(&mut stream, &req, state, false),
        ("POST", "/full") => handle_post_check(&mut stream, &req, state, true),
        ("POST", "/edges") => handle_post_edges(&mut stream, &req, state),
        ("POST", "/glb") => handle_post_glb(&mut stream, &req, state),
        ("GET", _) => handle_static(&mut stream, &path),
        _ => write_json_error(&mut stream, 404, "Not Found", "not found"),
    }
}

fn run_watcher(state: Arc<SharedState>) {
    let mut last_sig = watch_fingerprint(&state.opts);
    while !state.shutdown.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(WATCH_INTERVAL_MS));
        if state.shutdown.load(Ordering::Acquire) {
            break;
        }
        let next_sig = watch_fingerprint(&state.opts);
        if next_sig != last_sig {
            last_sig = next_sig;
            let mut epoch = state
                .live_epoch
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *epoch = epoch.wrapping_add(1);
            state.live_wake.notify_all();
        }
    }
}

fn watch_fingerprint(opts: &PlaygroundOptions) -> u64 {
    let mut acc: u64 = 14_695_981_039_346_656_037;
    if let Some(ref dir) = opts.knobs_dir
        && let Ok(entries) = fs::read_dir(dir)
    {
        let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            mix_path_meta(&mut acc, &p);
        }
    }
    if let Some(ref target) = opts.target_file {
        let full = if target.is_absolute() {
            target.clone()
        } else {
            opts.root_dir.join(target)
        };
        mix_path_meta(&mut acc, &full);
        if let Some(stem) = full.file_stem().and_then(|s| s.to_str()) {
            let sidecar = full
                .parent()
                .unwrap_or(&opts.root_dir)
                .join(format!("{stem}.knobs.json"));
            mix_path_meta(&mut acc, &sidecar);
        }
    }
    acc
}

fn mix_path_meta(acc: &mut u64, path: &Path) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    let nanos = meta
        .modified()
        .unwrap_or(SystemTime::UNIX_EPOCH)
        .duration_since(UNIX_EPOCH)
        .map_or(0_u64, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
    for byte in path.to_string_lossy().as_bytes() {
        *acc ^= u64::from(*byte);
        *acc = acc.wrapping_mul(1_099_511_628_211);
    }
    *acc ^= nanos;
    *acc = acc.wrapping_mul(1_099_511_628_211);
    *acc ^= meta.len();
    *acc = acc.wrapping_mul(1_099_511_628_211);
}
