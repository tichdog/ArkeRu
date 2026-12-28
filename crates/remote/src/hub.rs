// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! [`Remotes`]: every remote server Arke talks to, and the phones on this PC (`mtp.rs`), behind
//! one blocking API for background threads. Keeps one SFTP connection per server (reconnecting once
//! if it dropped) and the idle control connections of FTP servers (`ftp.rs`), the passwords typed
//! this session, and a download cache for previews and opened files.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use arke_core::remote::{RemoteUrl, Scheme};
use arke_core::{Entry, EntryKind};
use parking_lot::Mutex;
use sha2::Digest as _;

use crate::creds::SecretStore;
use crate::dav::{DavClient, Transport};
use crate::error::{HostKey, RemoteError, RemoteResult};
use crate::ftp;
use crate::known_hosts::KnownHosts;
use crate::mtp::{AccessBook, Device, Portable};
use crate::sftp::{self, SftpConn, SshAuth};

mod phone;

/// One SFTP request (listing a folder may take a while on slow links).
const OP_TIMEOUT: Duration = Duration::from_secs(60);
/// One chunk of a transfer.
const CHUNK_TIMEOUT: Duration = Duration::from_secs(30);
/// Transfer chunk size.
const CHUNK: usize = 256 * 1024;
/// Largest file downloaded for a preview.
pub const PREVIEW_MAX: u64 = 32 * 1024 * 1024;
/// How long a folder listing may be reused without asking the server again.
const LIST_CACHE_TTL: Duration = Duration::from_secs(2);
/// After this long without a remote request (a sleeping laptop, a changed network), the
/// connections are dropped and the next request starts afresh.
const IDLE_RESET: Duration = Duration::from_mins(5);
/// SFTP requests to one server that may run at once.
const SFTP_PARALLEL: usize = 4;

/// Receives transfer progress; called on the transferring thread.
pub trait TransferSink {
    /// Stop as soon as possible.
    fn cancelled(&self) -> bool;
    /// `n` more bytes moved.
    fn add_bytes(&self, n: u64);
}

/// Ignores progress, never cancels.
pub struct NoProgress;

impl TransferSink for NoProgress {
    fn cancelled(&self) -> bool {
        false
    }
    fn add_bytes(&self, _: u64) {}
}

/// Where Remotes keeps things.
pub struct RemotesConfig {
    /// Trusted SSH host keys; `None` keeps them in memory (tests).
    pub known_hosts: Option<PathBuf>,
    /// Download cache for previews and opened files (under `%TEMP%`).
    pub cache_dir: PathBuf,
    /// Remembered passwords.
    pub secrets: Arc<dyn SecretStore>,
    /// HTTP for WebDAV.
    pub transport: Arc<dyn Transport>,
    /// Phones and other portable devices (`wpd.rs`; a fake in tests).
    pub portable: Arc<dyn Portable>,
}

type Slot = Arc<tokio::sync::Mutex<Option<Arc<SftpConn>>>>;

/// All remote servers (see the module docs).
pub struct Remotes {
    /// Runs SSH; `None` only if the OS refused the worker threads (SFTP then reports an error).
    rt: Option<tokio::runtime::Runtime>,
    known: Arc<KnownHosts>,
    secrets: Arc<dyn SecretStore>,
    transport: Arc<dyn Transport>,
    portable: Arc<dyn Portable>,
    /// What the devices said they let be done, as last asked (`hub/phone.rs`).
    phones: Arc<AccessBook>,
    cache_dir: PathBuf,
    /// Passwords typed this session, by origin.
    session: Mutex<HashMap<String, String>>,
    /// SFTP key files, by origin.
    key_files: Mutex<HashMap<String, PathBuf>>,
    /// Origins the user allowed to sign in unencrypted (Basic auth over plain http, or FTP).
    insecure: Mutex<HashSet<String>>,
    /// By origin, the other servers the user allowed that location's requests to be redirected
    /// to ([`crate::redirect::server_of`] form, #381).
    redirects: Mutex<HashMap<String, HashSet<String>>>,
    conns: Mutex<HashMap<String, Slot>>,
    /// FTP servers, by origin.
    ftp: Mutex<HashMap<String, Arc<ftp::Server>>>,
    /// Recent folder listings, by URL; writes invalidate the folders they change.
    list_cache: Mutex<HashMap<String, CachedList>>,
    /// Limits concurrent SFTP requests per server.
    sftp_gates: Mutex<HashMap<String, Arc<tokio::sync::Semaphore>>>,
    /// One WebDAV request at a time per server, so a slow one doesn't pile up others.
    dav_gates: Mutex<HashMap<String, Arc<parking_lot::Mutex<()>>>>,
    /// Last time a server was asked anything; long gaps mean sleep or a network change.
    last_remote: Mutex<Instant>,
    /// The encoding of the system's language ([`Self::set_name_encoding`]).
    name_encoding: OnceLock<&'static encoding_rs::Encoding>,
}

/// A folder listing kept for a moment.
struct CachedList {
    at: Instant,
    entries: Vec<Entry>,
}

async fn timed<T>(limit: Duration, fut: impl Future<Output = RemoteResult<T>>) -> RemoteResult<T> {
    tokio::time::timeout(limit, fut)
        .await
        .unwrap_or(Err(RemoteError::Timeout))
}

/// The part file a download writes into, beside its destination.
fn part_path(dest: &Path) -> PathBuf {
    let name = dest
        .file_name()
        .map_or_else(|| ".arke-part".into(), |n| n.to_string_lossy().into_owned());
    dest.with_file_name(format!("{name}.arke-part"))
}

/// A remote name as a Windows file name (characters Windows refuses become `_`).
pub fn local_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    if out.is_empty() || arke_core::path::validate_file_name(&out).is_err() {
        out.insert(0, '_');
    }
    out
}

impl Remotes {
    /// Starts the runtime for SSH (two worker threads, idle until used). Touches no network.
    pub fn new(config: RemotesConfig) -> Arc<Self> {
        #[cfg(target_family = "wasm")]
        let mut builder = tokio::runtime::Builder::new_current_thread();
        #[cfg(not(target_family = "wasm"))]
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        #[cfg(not(target_family = "wasm"))]
        builder.worker_threads(2);
        let rt = builder
            .thread_name("remote-io")
            .enable_all()
            .build()
            .inspect_err(|e| log::error!("cannot start the SSH runtime: {e}"))
            .ok();
        Arc::new(Self {
            rt,
            known: Arc::new(KnownHosts::new(config.known_hosts)),
            secrets: config.secrets,
            transport: config.transport,
            portable: config.portable,
            phones: Arc::default(),
            cache_dir: config.cache_dir,
            session: Mutex::default(),
            key_files: Mutex::default(),
            insecure: Mutex::default(),
            redirects: Mutex::default(),
            conns: Mutex::default(),
            ftp: Mutex::default(),
            list_cache: Mutex::default(),
            sftp_gates: Mutex::default(),
            dav_gates: Mutex::default(),
            last_remote: Mutex::new(Instant::now()),
            name_encoding: OnceLock::new(),
        })
    }

    /// The encoding of the system's language (`None`: it has none but UTF-8), which an FTP
    /// server's names that aren't UTF-8 are read in. Set before the first connection.
    pub fn set_name_encoding(&self, encoding: Option<&'static encoding_rs::Encoding>) {
        if let Some(encoding) = encoding {
            let _ = self.name_encoding.set(encoding);
        }
    }

    /// Runs a future on the SSH runtime from a background thread.
    fn block_on<T>(&self, fut: impl Future<Output = RemoteResult<T>>) -> RemoteResult<T> {
        debug_assert!(
            !arke_core::fs::is_ui_thread(),
            "remote I/O on the UI thread"
        );
        match &self.rt {
            Some(rt) => rt.block_on(fut),
            None => Err(RemoteError::Server("SSH is unavailable".into())),
        }
    }

    /// Uses this private key for the server (`None`: password or agent).
    pub fn set_key_file(&self, url: &RemoteUrl, key_file: Option<PathBuf>) {
        let mut keys = self.key_files.lock();
        match key_file {
            Some(path) => keys.insert(url.origin(), path),
            None => keys.remove(&url.origin()),
        };
    }

    /// Allows (or takes back) sending the password unencrypted (plain http, FTP) to this location,
    /// or, for SFTP, taking a server's word signed with SHA-1 ([`RemoteError::OldHostKey`]).
    /// Keyed by origin like passwords are; a private address is not trusted by itself, so this is
    /// per location, never per network.
    pub fn set_insecure_allowed(&self, url: &RemoteUrl, allowed: bool) {
        let mut set = self.insecure.lock();
        if allowed {
            set.insert(url.origin());
        } else {
            set.remove(&url.origin());
        }
    }

    /// Whether the user allowed unencrypted sign-in, or an old signature, for this location.
    pub fn insecure_allowed(&self, url: &RemoteUrl) -> bool {
        self.insecure.lock().contains(&url.origin())
    }

    /// Allows (or takes back) this location's requests being redirected to `server` (as
    /// [`RemoteError::Elsewhere`] names it), followed without the sign-in (#381).
    pub fn set_redirect_allowed(&self, url: &RemoteUrl, server: &str, allowed: bool) {
        let origin = url.origin();
        if allowed {
            self.redirects
                .lock()
                .entry(origin)
                .or_default()
                .insert(server.to_owned());
        } else if let Some(servers) = self.redirects.lock().get_mut(&origin) {
            servers.remove(server);
        }
    }

    /// The other servers the user allowed this location's requests to be redirected to.
    pub fn redirects_allowed(&self, url: &RemoteUrl) -> Vec<String> {
        let mut servers: Vec<String> = self
            .redirects
            .lock()
            .get(&url.origin())
            .map_or_default(|s| s.iter().cloned().collect());
        servers.sort();
        servers
    }

    fn auth(&self, url: &RemoteUrl) -> SshAuth {
        let origin = url.origin();
        let typed = self.session.lock().get(&origin).cloned();
        SshAuth {
            secret: typed.or_else(|| self.secrets.load(url)),
            key_file: self.key_files.lock().get(&origin).cloned(),
            allow_sha1: self.insecure_allowed(url),
        }
    }

    /// Trusts a host key from now on (after the user confirmed it).
    pub fn trust(&self, key: &HostKey) -> std::io::Result<()> {
        self.known.trust(key)
    }

    /// Signs in with `secret` (password, or the key file's passphrase), checking it by opening
    /// `url`. On success the secret is kept for this session, and saved in Credential Manager
    /// when `remember` is set. On failure nothing changes.
    pub fn sign_in(
        &self,
        url: &RemoteUrl,
        secret: Option<String>,
        remember: bool,
    ) -> RemoteResult<Entry> {
        let origin = url.origin();
        let previous = {
            let mut session = self.session.lock();
            match &secret {
                Some(s) => session.insert(origin.clone(), s.clone()),
                None => session.remove(&origin),
            }
        };
        self.disconnect(url);
        let result = self.stat(url);
        match (&result, &secret) {
            (Ok(_), Some(secret)) if remember => self.secrets.save(url, secret),
            (Ok(_), _) => {}
            (Err(_), _) => {
                let mut session = self.session.lock();
                match previous {
                    Some(p) => session.insert(origin, p),
                    None => session.remove(&origin),
                };
            }
        }
        result
    }

    /// Signs in to the server of `url` with `password` for the rest of this session, without
    /// saving it: one typed in the address (`ftp://user:password@host`, #1169). Its open
    /// connections close, so the next request signs in with it. Whether a server that doesn't
    /// encrypt may have it is still asked.
    pub fn use_typed_password(&self, url: &RemoteUrl, password: String) {
        self.session.lock().insert(url.origin(), password);
        self.disconnect(url);
    }

    /// Forgets the server: session password, saved password and open connection.
    pub fn forget(&self, url: &RemoteUrl) {
        self.session.lock().remove(&url.origin());
        self.secrets.forget(url);
        self.disconnect(url);
    }

    /// Closes the connections to the server, if any, and forgets its cached listings.
    pub fn disconnect(&self, url: &RemoteUrl) {
        self.conns.lock().remove(&url.origin());
        self.ftp.lock().remove(&url.origin());
        self.list_cache.lock().clear();
    }

    /// Drops connections and cached listings after a long pause: after sleep, or when the
    /// network changed, the next request reconnects instead of using a dead socket.
    pub fn recover_after_idle(&self) {
        let mut last = self.last_remote.lock();
        let idle = last.elapsed();
        if idle < IDLE_RESET {
            return;
        }
        *last = Instant::now();
        drop(last);
        self.conns.lock().clear();
        self.ftp.lock().clear();
        self.list_cache.lock().clear();
        log::info!("remote: idle for {idle:?}; connections dropped");
    }

    fn note_activity(&self) {
        *self.last_remote.lock() = Instant::now();
    }

    fn slot(&self, url: &RemoteUrl) -> Slot {
        Arc::clone(self.conns.lock().entry(url.origin()).or_default())
    }

    fn sftp_gate(&self, url: &RemoteUrl) -> Arc<tokio::sync::Semaphore> {
        Arc::clone(
            self.sftp_gates
                .lock()
                .entry(url.origin())
                .or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(SFTP_PARALLEL))),
        )
    }

    fn dav_gate(&self, url: &RemoteUrl) -> Arc<parking_lot::Mutex<()>> {
        Arc::clone(
            self.dav_gates
                .lock()
                .entry(url.origin())
                .or_insert_with(|| Arc::new(parking_lot::Mutex::new(()))),
        )
    }

    fn invalidate_list(&self, url: &RemoteUrl) {
        self.list_cache.lock().remove(&url.to_string());
    }

    fn invalidate_parent(&self, url: &RemoteUrl) {
        if let Some(parent) = url.parent() {
            self.invalidate_list(&parent);
        }
    }

    fn cached_list(&self, url: &RemoteUrl) -> Option<Vec<Entry>> {
        // A phone can be unplugged at any moment; its own id cache already saves listings there.
        if url.scheme.is_mtp() {
            return None;
        }
        let cache = self.list_cache.lock();
        cache
            .get(&url.to_string())
            .filter(|cached| cached.at.elapsed() < LIST_CACHE_TTL)
            .map(|cached| cached.entries.clone())
    }

    fn remember_list(&self, url: &RemoteUrl, entries: &[Entry]) {
        if url.scheme.is_mtp() {
            return;
        }
        self.list_cache.lock().insert(
            url.to_string(),
            CachedList {
                at: Instant::now(),
                entries: entries.to_vec(),
            },
        );
    }

    #[expect(
        clippy::significant_drop_tightening,
        reason = "The slot stays locked while connecting, so concurrent requests share one connection"
    )]
    async fn conn(&self, url: &RemoteUrl) -> RemoteResult<Arc<SftpConn>> {
        let slot = self.slot(url);
        let mut held = slot.lock().await;
        if let Some(conn) = held.as_ref().filter(|c| !c.is_closed()) {
            return Ok(Arc::clone(conn));
        }
        let auth = self.auth(url);
        log::info!("connecting to {}", url.origin());
        let conn = Arc::new(sftp::connect(url, &auth, Arc::clone(&self.known)).await?);
        *held = Some(Arc::clone(&conn));
        Ok(conn)
    }

    /// Runs one SFTP request, reconnecting once if the connection had dropped.
    fn with_sftp<T, F, Fut>(&self, url: &RemoteUrl, op: &'static str, f: F) -> RemoteResult<T>
    where
        F: Fn(Arc<SftpConn>) -> Fut,
        Fut: Future<Output = RemoteResult<T>>,
    {
        self.note_activity();
        let gate = self.sftp_gate(url);
        self.block_on(async {
            let _permit = gate.acquire().await.map_err(|_closed| RemoteError::Lost)?;
            for attempt in 0..2 {
                let started = Instant::now();
                let conn = self.conn(url).await?;
                match timed(OP_TIMEOUT, f(conn)).await {
                    Err(e) if e.is_connection() && attempt == 0 => {
                        log::info!("{}: {op}: {e}, reconnecting", url.origin());
                        self.slot(url).lock().await.take();
                    }
                    other => {
                        match &other {
                            Ok(_) => log::debug!(
                                "sftp {}: {op} in {:?}",
                                url.origin(),
                                started.elapsed()
                            ),
                            Err(e) if e.is_connection() => log::warn!(
                                "sftp {}: {op}: {e} after {:?}",
                                url.origin(),
                                started.elapsed()
                            ),
                            Err(e) => log::debug!(
                                "sftp {}: {op}: {e} after {:?}",
                                url.origin(),
                                started.elapsed()
                            ),
                        }
                        return other;
                    }
                }
            }
            Err(RemoteError::Lost)
        })
    }

    fn dav(&self, url: &RemoteUrl) -> DavClient {
        DavClient::new(
            url,
            self.auth(url).secret,
            Arc::clone(&self.transport),
            self.insecure_allowed(url),
        )
        .following(self.redirects_allowed(url))
    }

    /// Runs one WebDAV request, one at a time per server, and logs what happened.
    fn with_dav<T>(
        &self,
        url: &RemoteUrl,
        op: &'static str,
        f: impl FnOnce(DavClient) -> RemoteResult<T>,
    ) -> RemoteResult<T> {
        self.note_activity();
        let gate = self.dav_gate(url);
        let _held = gate.lock();
        let started = Instant::now();
        let result = f(self.dav(url));
        match &result {
            Ok(_) => log::debug!("webdav {}: {op} in {:?}", url.origin(), started.elapsed()),
            Err(e) if e.is_connection() => log::warn!(
                "webdav {}: {op}: {e} after {:?}",
                url.origin(),
                started.elapsed()
            ),
            Err(e) => log::debug!(
                "webdav {}: {op}: {e} after {:?}",
                url.origin(),
                started.elapsed()
            ),
        }
        result
    }

    fn ftp_server(&self, url: &RemoteUrl) -> Arc<ftp::Server> {
        let system = self.name_encoding.get().copied();
        Arc::clone(
            self.ftp
                .lock()
                .entry(url.origin())
                .or_insert_with(|| Arc::new(ftp::Server::new(ftp::Tuning::default(), system))),
        )
    }

    /// Runs one FTP operation on a connection of the server, which is made first when none is
    /// idle. With `retry`, one that finds the connection dropped runs again on a new one.
    fn ftp_run<T>(
        &self,
        url: &RemoteUrl,
        retry: bool,
        cancel: ftp::Cancel<'_>,
        op: impl FnMut(&mut ftp::Session) -> RemoteResult<T>,
    ) -> RemoteResult<T> {
        debug_assert!(
            !arke_core::fs::is_ui_thread(),
            "remote I/O on the UI thread"
        );
        self.note_activity();
        let login = ftp::Login {
            shown: url.host_port(),
            host: url.host.clone(),
            port: url.port,
            user: url.user.clone(),
            password: self.auth(url).secret,
            allow_insecure: self.insecure_allowed(url),
        };
        self.ftp_server(url).run(&login, cancel, retry, op)
    }

    /// Uploads to an FTP server under a name of its own beside the file's, and renames it into
    /// place when it is whole: a transfer that is cut off never leaves half a file under the name.
    /// (SFTP and WebDAV write to the name itself, and remove what is there when it fails.)
    fn upload_ftp(
        &self,
        url: &RemoteUrl,
        reader: &mut dyn std::io::Read,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        let cancel = || sink.cancelled();
        let target = url.path.as_str();
        let server = self.ftp_server(url);
        if server.uploads_direct() {
            let stored = self.ftp_run(url, false, &cancel, |s| {
                s.store(target, reader, &cancel, &mut |n| sink.add_bytes(n))
            });
            if matches!(stored, Err(RemoteError::Incomplete)) {
                self.discard_ftp_file(url, target);
            }
            return stored;
        }
        let temp = ftp::temp_path(target);
        let stored = self.ftp_run(url, false, &cancel, |s| {
            s.store(&temp, reader, &cancel, &mut |n| sink.add_bytes(n))
        });
        if let Err(err) = stored {
            self.discard_ftp_file(url, &temp);
            return Err(err);
        }
        let moved = self.ftp_run(url, true, &|| false, |s| {
            s.replace(&temp, target, &|| false)
        });
        if let Err(err) = moved {
            self.discard_ftp_file(url, &temp);
            if matches!(err, RemoteError::Denied | RemoteError::Server(_)) {
                // Not a server that renames: the next uploads go to the name itself.
                log::info!(
                    "{}: no rename after upload ({err}); uploading in place",
                    url.host
                );
                server.upload_direct();
            }
            return Err(err);
        }
        Ok(())
    }

    /// Removes an upload that did not finish; nothing to do when it can't be.
    fn discard_ftp_file(&self, url: &RemoteUrl, path: &str) {
        let _ = self.ftp_run(url, true, &|| false, |s| s.remove_file(path, &|| false));
    }

    /// The phones and other portable devices connected now.
    pub fn portable_devices(&self) -> RemoteResult<Vec<Device>> {
        self.note_activity();
        let mut devices = self.portable.devices()?;
        for device in devices.iter_mut().filter(|device| device.name.is_empty()) {
            device.name = rust_i18n::t!("remote.phone").into_owned();
        }
        Ok(devices)
    }

    /// The small picture a phone has of one of its photos or videos (#1009), without downloading
    /// the file; `None` when it has none, and for servers.
    pub fn thumbnail(&self, url: &RemoteUrl) -> RemoteResult<Option<Vec<u8>>> {
        self.note_activity();
        if url.scheme.is_mtp() {
            self.portable.thumbnail(&url.host, &url.path)
        } else {
            Ok(None)
        }
    }

    /// Lists a folder, reusing a listing read a moment ago; names that aren't plain file names
    /// are left out (the server sent something that could leave the folder).
    pub fn list(&self, url: &RemoteUrl) -> RemoteResult<Vec<Entry>> {
        self.note_activity();
        if let Some(entries) = self.cached_list(url) {
            return Ok(entries);
        }
        let mut entries = self.list_as_given(url)?;
        entries.retain(|entry| {
            let plain = plain_name(&entry.name);
            if !plain {
                log::warn!("{}: skipped an item listed as {:?}", url.host, &*entry.name);
            }
            plain
        });
        self.remember_list(url, &entries);
        Ok(entries)
    }

    /// The folder's items as the server or device gives them.
    fn list_as_given(&self, url: &RemoteUrl) -> RemoteResult<Vec<Entry>> {
        if url.scheme.is_mtp() {
            let objects = self.portable.list(&url.host, &url.path);
            if matches!(objects, Err(RemoteError::DeviceGone)) {
                self.phones.forget(&url.host);
            }
            let objects = objects?;
            self.learn_access(url, &objects);
            return Ok(objects.iter().map(crate::mtp::Object::entry).collect());
        }
        if url.scheme.is_dav() {
            return self.with_dav(url, "list", |dav| dav.list(&url.path));
        }
        if url.scheme.is_ftp() {
            return self.ftp_run(url, true, &|| false, |s| s.list(&url.path, &|| false));
        }
        let path = url.path.clone();
        self.with_sftp(url, "list", |c| {
            let path = path.clone();
            async move { c.list(&path).await }
        })
    }

    /// One item.
    pub fn stat(&self, url: &RemoteUrl) -> RemoteResult<Entry> {
        self.note_activity();
        if url.scheme.is_mtp() {
            return Ok(self.portable.stat(&url.host, &url.path)?.entry());
        }
        if url.scheme.is_dav() {
            return self.with_dav(url, "stat", |dav| dav.stat(&url.path));
        }
        if url.scheme.is_ftp() {
            return self.ftp_run(url, true, &|| false, |s| s.stat(&url.path, &|| false));
        }
        let path = url.path.clone();
        self.with_sftp(url, "stat", |c| {
            let path = path.clone();
            async move { c.stat(&path).await }
        })
    }

    /// Up to `len` bytes from the start of a file (text previews).
    pub fn read_head(&self, url: &RemoteUrl, len: u64) -> RemoteResult<Vec<u8>> {
        self.note_activity();
        if url.scheme.is_mtp() {
            let mut out = Vec::new();
            self.portable
                .read(&url.host, &url.path, &mut out, len, &NoProgress)?;
            return Ok(out);
        }
        if url.scheme.is_dav() {
            return self.with_dav(url, "read_head", |dav| dav.read_head(&url.path, len));
        }
        if url.scheme.is_ftp() {
            return self.ftp_run(url, true, &|| false, |s| {
                s.read_head(&url.path, len, &|| false)
            });
        }
        let path = url.path.clone();
        self.with_sftp(url, "read_head", |c| {
            let path = path.clone();
            async move { c.read_head(&path, len).await }
        })
    }

    /// Creates a folder.
    pub fn mkdir(&self, url: &RemoteUrl) -> RemoteResult<()> {
        self.note_activity();
        let result = if url.scheme.is_mtp() {
            self.phone_mkdir(url)
        } else if url.scheme.is_dav() {
            self.with_dav(url, "mkdir", |dav| dav.mkdir(&url.path))
        } else if url.scheme.is_ftp() {
            self.ftp_run(url, true, &|| false, |s| s.mkdir(&url.path, &|| false))
        } else {
            let path = url.path.clone();
            self.with_sftp(url, "mkdir", |c| {
                let path = path.clone();
                async move { c.mkdir(&path).await }
            })
        };
        if result.is_ok() {
            self.invalidate_parent(url);
        }
        result
    }

    /// Creates an empty file; fails if the name is taken.
    pub fn create_empty(&self, url: &RemoteUrl) -> RemoteResult<()> {
        if self.stat(url).is_ok() {
            return Err(RemoteError::Exists);
        }
        self.upload_file(Path::new(""), url, &mut std::io::empty(), 0, &NoProgress)
    }

    /// Renames or moves on the same server; never replaces an existing item. On a device that
    /// can't move between its folders itself ([`Self::moves_on_device`]), a move is refused
    /// ([`RemoteError::Unsupported`]): the caller copies by way of the PC.
    pub fn rename(&self, from: &RemoteUrl, to: &RemoteUrl) -> RemoteResult<()> {
        self.note_activity();
        let result = if from.scheme.is_mtp() {
            self.phone_rename(from, to)
        } else if from.scheme.is_dav() {
            self.with_dav(from, "rename", |dav| {
                let is_dir = dav.stat(&from.path)?.is_dir_like();
                dav.rename(&from.path, &to.path, is_dir)
            })
        } else if from.scheme.is_ftp() {
            self.ftp_run(from, true, &|| false, |s| {
                s.rename(&from.path, &to.path, &|| false)
            })
        } else {
            let (a, b) = (from.path.clone(), to.path.clone());
            self.with_sftp(from, "rename", |c| {
                let (a, b) = (a.clone(), b.clone());
                async move { c.rename(&a, &b).await }
            })
        };
        if result.is_ok() {
            self.invalidate_parent(from);
            self.invalidate_parent(to);
        }
        result
    }

    /// Deletes permanently (folders with everything in them). There is no recycle bin on a
    /// server: the caller must have confirmed.
    pub fn delete(&self, url: &RemoteUrl, sink: &dyn TransferSink) -> RemoteResult<()> {
        self.note_activity();
        if url.scheme.is_mtp() {
            self.phone_may_delete(url)?;
        }
        let entry = self.stat(url)?;
        let result = if url.scheme.is_dav() {
            self.with_dav(url, "delete", |dav| {
                dav.delete(&url.path, entry.kind == EntryKind::Dir)
            })
        } else {
            self.delete_tree(url, &entry, sink)
        };
        if result.is_ok() {
            self.invalidate_list(url);
            self.invalidate_parent(url);
        }
        result
    }

    /// Deletes an item of an SFTP or FTP server or of a device, a folder after what is in it
    /// (none has a call that removes a folder with its contents everywhere). It stops at the first
    /// item that can't be deleted: what went before is gone, the rest stays.
    fn delete_tree(
        &self,
        url: &RemoteUrl,
        entry: &Entry,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        if sink.cancelled() {
            return Err(RemoteError::Cancelled);
        }
        // A link is removed itself, never followed into.
        if entry.kind == EntryKind::Dir {
            for child in self.list(url)? {
                let Some(inside) = child_url(url, &child.name) else {
                    return Err(RemoteError::Server(format!(
                        "unexpected item name {:?}",
                        &*child.name
                    )));
                };
                self.delete_tree(&inside, &child, sink)?;
            }
            return self.remove_one(url, true);
        }
        self.remove_one(url, false)
    }

    /// Removes one file or empty folder of an SFTP or FTP server or of a device.
    fn remove_one(&self, url: &RemoteUrl, is_dir: bool) -> RemoteResult<()> {
        let path = url.path.clone();
        if url.scheme.is_mtp() {
            return self.portable.delete(&url.host, &path);
        }
        if url.scheme.is_ftp() {
            return self.ftp_run(url, true, &|| false, |s| {
                if is_dir {
                    s.remove_dir(&path, &|| false)
                } else {
                    s.remove_file(&path, &|| false)
                }
            });
        }
        self.with_sftp(
            url,
            if is_dir { "remove_dir" } else { "remove_file" },
            |c| {
                let path = path.clone();
                async move {
                    if is_dir {
                        c.remove_dir(&path).await
                    } else {
                        c.remove_file(&path).await
                    }
                }
            },
        )
    }

    /// Downloads one file to `dest` (created or replaced), dated `modified`, the original's last
    /// change as the server or device gave it (#1999). An interrupted SFTP download is resumed
    /// from its part file on the next try; cancelling removes the part file. A file already there
    /// is replaced only once the new one is complete: it is written beside it first.
    pub fn download_file(
        &self,
        url: &RemoteUrl,
        dest: &Path,
        modified: Option<SystemTime>,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        self.note_activity();
        let entry = self.stat(url)?;
        if entry.is_dir_like() {
            return Err(RemoteError::Server("not a file".into()));
        }
        let stamp = modified.or(entry.modified);
        let part = part_path(dest);
        let existing = std::fs::metadata(&part).ok();
        let complete = existing
            .as_ref()
            .is_some_and(|meta| meta.len() == entry.size && same_time(meta.modified().ok(), stamp));
        if complete {
            if let Some(time) = stamp
                && let Ok(file) = std::fs::File::options().write(true).open(&part)
            {
                let _ = file.set_modified(time);
            }
            std::fs::rename(&part, dest)?;
            return Ok(());
        }
        let resume = existing
            .as_ref()
            .filter(|meta| {
                url.scheme == Scheme::Sftp
                    && meta.len() > 0
                    && meta.len() < entry.size
                    && same_time(meta.modified().ok(), stamp)
            })
            .map_or(0, std::fs::Metadata::len);
        let mut out = if resume > 0 {
            std::fs::File::options().append(true).open(&part)?
        } else {
            let out = std::fs::File::create(&part)?;
            if let Some(time) = stamp {
                let _ = out.set_modified(time);
            }
            out
        };
        let result = self.download_to_from(url, resume, &mut out, sink);
        // Once it is all written, while it is still open. A drive that can't take the date
        // (FAT begins in 1980) keeps the file all the same.
        if result.is_ok()
            && let Some(time) = stamp
        {
            let _ = out.set_modified(time);
        }
        drop(out);
        match result {
            Ok(()) => {
                if let Some(time) = stamp
                    && let Ok(file) = std::fs::File::options().write(true).open(&part)
                {
                    let _ = file.set_modified(time);
                }
                std::fs::rename(&part, dest)?;
                Ok(())
            }
            Err(RemoteError::Cancelled) => {
                let _ = std::fs::remove_file(&part);
                Err(RemoteError::Cancelled)
            }
            Err(err) if err.is_connection() => {
                // Keep the part for the next try; mark it with the server's time so a resume
                // is accepted while the server's copy is unchanged.
                if let Some(time) = stamp
                    && let Ok(file) = std::fs::File::options().write(true).open(&part)
                {
                    let _ = file.set_modified(time);
                }
                Err(err)
            }
            Err(err) => {
                let _ = std::fs::remove_file(&part);
                Err(err)
            }
        }
    }

    /// Streams one file into `out`, in order, as it arrives. Stops when `sink` says cancel or
    /// `out` fails (its error is returned). Nothing is cached.
    pub fn download_to(
        &self,
        url: &RemoteUrl,
        out: &mut dyn std::io::Write,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        self.download_to_from(url, 0, out, sink)
    }

    /// [`Self::download_to`] from `offset`; only SFTP can resume so far.
    pub fn download_to_from(
        &self,
        url: &RemoteUrl,
        offset: u64,
        out: &mut dyn std::io::Write,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        self.note_activity();
        if offset == 0 {
            if url.scheme.is_mtp() {
                return self
                    .portable
                    .read(&url.host, &url.path, out, u64::MAX, sink)
                    .map(|_| ());
            }
            if url.scheme.is_dav() {
                let mut last = 0u64;
                return self.with_dav(url, "download", |dav| {
                    dav.download(&url.path, out, &mut |got| {
                        sink.add_bytes(got - last);
                        last = got;
                        !sink.cancelled()
                    })
                });
            }
            if url.scheme.is_ftp() {
                let cancel = || sink.cancelled();
                return self.ftp_run(url, false, &cancel, |s| {
                    s.download(&url.path, out, &cancel, &mut |n| sink.add_bytes(n))
                });
            }
        } else if url.scheme != Scheme::Sftp {
            return Err(RemoteError::Server("resume is not supported here".into()));
        }
        let path = url.path.clone();
        let mut file = self.with_sftp(url, if offset == 0 { "open" } else { "resume" }, |c| {
            let path = path.clone();
            async move {
                if offset == 0 {
                    c.open(&path).await
                } else {
                    c.open_at(&path, offset).await
                }
            }
        })?;
        let mut buf = vec![0u8; CHUNK];
        loop {
            if sink.cancelled() {
                return Err(RemoteError::Cancelled);
            }
            let n = self.block_on(timed(CHUNK_TIMEOUT, sftp::read_chunk(&mut file, &mut buf)))?;
            if n == 0 {
                return Ok(());
            }
            out.write_all(&buf[..n])?;
            sink.add_bytes(n as u64);
        }
    }

    /// Uploads `len` bytes from `reader` to `url`, replacing a file of that name (callers pick
    /// free names first). `source` is the local file read, if any (an empty path when there is
    /// none): the copy is dated with the original's last change, not the time of the copy, where
    /// the place takes a date ([`Self::set_modified`]).
    pub fn upload_file(
        &self,
        source: &Path,
        url: &RemoteUrl,
        reader: &mut dyn std::io::Read,
        len: u64,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        self.note_activity();
        let modified = (!source.as_os_str().is_empty())
            .then(|| std::fs::metadata(source).and_then(|m| m.modified()).ok())
            .flatten();
        if url.scheme.is_mtp() {
            let file = crate::mtp::NewFile { len, modified };
            return self.phone_upload(url, reader, file, sink);
        }
        self.send_file(url, reader, len, sink)?;
        if let Some(time) = modified {
            self.set_modified(url, time);
        }
        Ok(())
    }

    /// Dates an item on an SFTP or FTP server (one with `MFMT`). WebDAV has no standard way to,
    /// and a phone is dated as its file is made. Best effort: the copy is whole without it.
    pub fn set_modified(&self, url: &RemoteUrl, time: SystemTime) {
        if url.scheme.is_mtp() || url.scheme.is_dav() {
            return;
        }
        let path = url.path.clone();
        let result = if url.scheme.is_ftp() {
            self.ftp_run(url, true, &|| false, |s| {
                s.set_modified(&path, time, &|| false)
            })
        } else {
            self.with_sftp(url, "set_modified", |c| {
                let path = path.clone();
                async move { c.set_modified(&path, time).await }
            })
        };
        if let Err(err) = result {
            log::info!("{}: an item's date wasn't kept: {err}", url.host);
        }
    }

    /// The contents of [`Self::upload_file`], for a server.
    fn send_file(
        &self,
        url: &RemoteUrl,
        reader: &mut dyn std::io::Read,
        len: u64,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        let result = if url.scheme.is_dav() {
            let mut last = 0u64;
            self.with_dav(url, "upload", |dav| {
                dav.upload(&url.path, reader, len, &mut |sent| {
                    sink.add_bytes(sent - last);
                    last = sent;
                    !sink.cancelled()
                })
            })
        } else if url.scheme.is_ftp() {
            self.upload_ftp(url, reader, sink)
        } else {
            self.upload_sftp(url, reader, sink)
        };
        if result.is_ok() {
            self.invalidate_parent(url);
        }
        result
    }

    fn upload_sftp(
        &self,
        url: &RemoteUrl,
        reader: &mut dyn std::io::Read,
        sink: &dyn TransferSink,
    ) -> RemoteResult<()> {
        let path = url.path.clone();
        let mut file = self.with_sftp(url, "create", |c| {
            let path = path.clone();
            async move { c.create(&path).await }
        })?;
        let mut buf = vec![0u8; CHUNK];
        let result = loop {
            if sink.cancelled() {
                break Err(RemoteError::Cancelled);
            }
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break Ok(());
            }
            if let Err(e) = self.block_on(timed(
                CHUNK_TIMEOUT,
                sftp::write_chunk(&mut file, &buf[..n]),
            )) {
                break Err(e);
            }
            sink.add_bytes(n as u64);
        };
        let closed = self.block_on(timed(CHUNK_TIMEOUT, sftp::finish(file)));
        if result.is_err() {
            // Don't leave half a file behind.
            let _ = self.with_sftp(url, "remove_partial", |c| {
                let path = path.clone();
                async move { c.remove_file(&path).await }
            });
        }
        result.and(closed)
    }

    /// A local copy of a remote file in the download cache, fetched only if the server's copy
    /// changed (size or time). For previews and for opening in other apps.
    pub fn fetch(&self, url: &RemoteUrl, max: u64) -> RemoteResult<PathBuf> {
        let entry = self.stat(url)?;
        if entry.is_dir_like() {
            return Err(RemoteError::Server("not a file".into()));
        }
        if entry.size > max {
            return Err(RemoteError::TooLarge);
        }
        let parent = url.parent().unwrap_or_else(|| url.clone());
        let digest = sha2::Sha256::digest(parent.to_string().as_bytes());
        let folder = arke_core::format::hex(&digest[..8]);
        let dir = self.cache_dir.join(folder);
        std::fs::create_dir_all(&dir)?;
        let local = dir.join(local_name(&entry.name));
        if let Ok(meta) = std::fs::metadata(&local)
            && meta.len() == entry.size
            && same_time(meta.modified().ok(), entry.modified)
        {
            mark_used(&local);
            return Ok(local);
        }
        self.download_file(url, &local, entry.modified, &NoProgress)?;
        mark_used(&local);
        Ok(local)
    }

    /// Whole file into memory, through the cache (image previews, archive listings).
    pub fn read(&self, url: &RemoteUrl, max: u64) -> RemoteResult<Vec<u8>> {
        let local = self.fetch(url, max.min(PREVIEW_MAX))?;
        Ok(std::fs::read(local)?)
    }

    /// The download cache folder.
    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Whether this server speaks WebDAV.
    pub const fn is_dav(url: &RemoteUrl) -> bool {
        matches!(url.scheme, Scheme::Dav | Scheme::Davs)
    }
}

/// Sets a cached copy's last access time to now: the app prunes the cache by when a copy was
/// last used (#529), and Windows doesn't always keep that time itself. Best effort.
fn mark_used(path: &Path) {
    if let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.set_times(std::fs::FileTimes::new().set_accessed(SystemTime::now()));
    }
}

/// Whether `name`, as a server or device listed it, names one item in its folder: not empty, not
/// `.` or `..`, with no `/`, `\` or NUL that would make it a path.
#[must_use]
pub fn plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

/// The item `name` directly inside the folder `parent`; `None` when it would be anywhere else.
fn child_url(parent: &RemoteUrl, name: &str) -> Option<RemoteUrl> {
    let child = parent.join(name);
    let inside = plain_name(name)
        && child
            .parent()
            .is_some_and(|p| p.path == parent.path && child.path != parent.path);
    inside.then_some(child)
}

/// File times match (servers and FAT keep whole seconds).
fn same_time(a: Option<SystemTime>, b: Option<SystemTime>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let d = a.duration_since(b).unwrap_or_else(|e| e.duration());
            d < Duration::from_secs(2)
        }
        // Unknown on the server: always fetch again.
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A transport that is never used: these tests touch no network.
    struct NoHttp;

    impl Transport for NoHttp {
        fn send(
            &self,
            _: crate::dav::Request<'_>,
            _: &mut dyn std::io::Write,
            _: crate::dav::Progress<'_>,
        ) -> RemoteResult<u16> {
            Err(RemoteError::Server("no http".into()))
        }
    }

    /// What a folder holds is one level down from it, whatever names a server sends: one that
    /// would be a path, or no name at all, is no item of the folder.
    #[test]
    fn a_folders_items_are_inside_it() {
        let dir = RemoteUrl::from_path(Path::new("sftp://u@h/home/u/docs")).unwrap();
        let child = |name: &str| child_url(&dir, name).map(|u| u.path);
        assert_eq!(child("a.txt").as_deref(), Some("/home/u/docs/a.txt"));
        assert_eq!(child("..").as_deref(), None);
        assert_eq!(child(".").as_deref(), None);
        assert_eq!(child("").as_deref(), None);
        assert_eq!(child("../../etc").as_deref(), None);
        assert_eq!(child("sub/x").as_deref(), None);
        assert_eq!(child(r"sub\x").as_deref(), None);
        let root = RemoteUrl::from_path(Path::new("sftp://u@h/")).unwrap();
        assert_eq!(child_url(&root, "a").map(|u| u.path).as_deref(), Some("/a"));
    }

    #[test]
    fn remote_names_become_valid_windows_names() {
        assert_eq!(local_name("report.txt"), "report.txt");
        assert_eq!(local_name("a:b?c"), "a_b_c");
        assert_eq!(local_name("trailing. "), "trailing");
        assert_eq!(local_name("CON"), "_CON");
        assert_eq!(local_name(""), "_");
    }

    /// Answers a PROPFIND with one file, and counts every request.
    struct DavList {
        calls: AtomicUsize,
    }

    impl Transport for DavList {
        fn send(
            &self,
            _: crate::dav::Request<'_>,
            out: &mut dyn std::io::Write,
            _: crate::dav::Progress<'_>,
        ) -> RemoteResult<u16> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            out.write_all(
                br#"<?xml version="1.0" encoding="utf-8"?>
<d:multistatus xmlns:d="DAV:">
  <d:response><d:href>/dav/a.txt</d:href><d:propstat><d:prop>
    <d:resourcetype/><d:getcontentlength>1</d:getcontentlength>
    <d:getlastmodified>Wed, 02 Dec 2026 10:00:00 GMT</d:getlastmodified>
  </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
</d:multistatus>"#,
            )?;
            Ok(207)
        }
    }

    fn dav_hub() -> (Arc<Remotes>, Arc<DavList>) {
        let transport = Arc::new(DavList {
            calls: AtomicUsize::new(0),
        });
        let hub = Remotes::new(RemotesConfig {
            known_hosts: None,
            cache_dir: std::env::temp_dir().join("arke-hub-list-cache-test"),
            secrets: Arc::new(crate::creds::NoSecrets),
            transport: Arc::clone(&transport) as Arc<dyn Transport>,
            portable: Arc::new(crate::mtp::NoDevices),
        });
        (hub, transport)
    }

    #[test]
    fn listings_are_reused_and_invalidated_by_writes() {
        let (hub, transport) = dav_hub();
        let url = RemoteUrl::from_path(Path::new("https://h/dav")).unwrap();
        assert_eq!(hub.list(&url).unwrap().len(), 1);
        assert_eq!(hub.list(&url).unwrap().len(), 1);
        assert_eq!(transport.calls.load(Ordering::Relaxed), 1);
        hub.invalidate_parent(&url.join("a.txt"));
        assert_eq!(hub.list(&url).unwrap().len(), 1);
        assert_eq!(transport.calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    #[expect(
        clippy::unchecked_time_subtraction,
        reason = "the test makes an instant far enough in the past"
    )]
    fn a_long_idle_time_drops_cached_listings() {
        let (hub, _transport) = dav_hub();
        let url = RemoteUrl::from_path(Path::new("https://h/dav")).unwrap();
        hub.list(&url).unwrap();
        *hub.last_remote.lock() = Instant::now() - IDLE_RESET - Duration::from_secs(1);
        hub.recover_after_idle();
        assert!(hub.list_cache.lock().is_empty());
    }

    #[test]
    fn a_part_file_sits_beside_its_destination() {
        assert_eq!(
            part_path(Path::new(r"C:\cache\photo.jpg")),
            PathBuf::from(r"C:\cache\photo.jpg.arke-part")
        );
    }

    /// A WebDAV front end that hands its files' downloads to a CDN (#1404): PROPFIND answers on
    /// the location's own server, a GET goes on to the CDN only once the user allowed it for the
    /// location ([`Request::elsewhere`]); what it is sent along is recorded.
    struct CdnFront {
        gets: parking_lot::Mutex<Vec<Vec<String>>>,
    }

    const CDN: &str = "https://cdn.example.net:443";

    impl Transport for CdnFront {
        fn send(
            &self,
            request: crate::dav::Request<'_>,
            out: &mut dyn std::io::Write,
            _: crate::dav::Progress<'_>,
        ) -> RemoteResult<u16> {
            if request.method == "PROPFIND" {
                out.write_all(
                    br#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/files/a.txt</d:href>
                    <d:propstat><d:prop><d:resourcetype/><d:getcontentlength>4</d:getcontentlength>
                    </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
                    </d:multistatus>"#,
                )?;
                return Ok(207);
            }
            self.gets.lock().push(request.elsewhere.clone());
            if !request.elsewhere.iter().any(|s| s == CDN) {
                return Err(RemoteError::Elsewhere(CDN.into()));
            }
            out.write_all(b"data")?;
            Ok(200)
        }
    }

    /// A download a location's server sends on to another server waits for the user (#381); once
    /// allowed for that location it is followed (the transport gets the allowance), and other
    /// locations still ask.
    #[test]
    fn a_redirect_elsewhere_is_followed_once_allowed_for_the_location() {
        let front = Arc::new(CdnFront {
            gets: parking_lot::Mutex::default(),
        });
        let cache = std::env::temp_dir().join(format!("arke-hub-redirect-{}", std::process::id()));
        let hub = Remotes::new(RemotesConfig {
            known_hosts: None,
            cache_dir: cache.clone(),
            secrets: Arc::new(crate::creds::NoSecrets),
            transport: Arc::clone(&front) as Arc<dyn Transport>,
            portable: Arc::new(crate::mtp::NoDevices),
        });
        let file =
            RemoteUrl::from_path(Path::new("https://u@nas.example.com/files/a.txt")).unwrap();
        let other =
            RemoteUrl::from_path(Path::new("https://v@nas.example.com/files/a.txt")).unwrap();
        assert!(matches!(
            hub.fetch(&file, 1024),
            Err(RemoteError::Elsewhere(server)) if server == CDN
        ));
        hub.set_redirect_allowed(&file, CDN, true);
        assert_eq!(hub.redirects_allowed(&file.with_path("/")), [CDN]);
        // Followed once allowed.
        let local = hub.fetch(&file, 1024).unwrap();
        assert_eq!(std::fs::read(&local).unwrap(), b"data");
        assert_eq!(front.gets.lock().last().unwrap(), &[CDN.to_owned()]);
        assert!(
            matches!(hub.fetch(&other, 1024), Err(RemoteError::Elsewhere(_))),
            "another location (user) still asks"
        );
        hub.set_redirect_allowed(&file, CDN, false);
        assert!(hub.redirects_allowed(&file).is_empty());
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn plain_http_is_allowed_per_origin_and_can_be_taken_back() {
        let hub = Remotes::new(RemotesConfig {
            known_hosts: None,
            cache_dir: std::env::temp_dir().join("arke-hub-insecure-test"),
            secrets: Arc::new(crate::creds::NoSecrets),
            transport: Arc::new(NoHttp),
            portable: Arc::new(crate::mtp::NoDevices),
        });
        let nas = RemoteUrl::from_path(Path::new("http://u@10.0.0.5/files")).unwrap();
        let other_user = RemoteUrl::from_path(Path::new("http://v@10.0.0.5/")).unwrap();
        let other_host = RemoteUrl::from_path(Path::new("http://u@10.0.0.6/")).unwrap();
        assert!(!hub.insecure_allowed(&nas));
        hub.set_insecure_allowed(&nas, true);
        assert!(
            hub.insecure_allowed(&nas.with_path("/other")),
            "any folder of it"
        );
        assert!(!hub.insecure_allowed(&other_user));
        assert!(!hub.insecure_allowed(&other_host));
        hub.set_insecure_allowed(&nas, false);
        assert!(!hub.insecure_allowed(&nas));
    }

    #[test]
    fn times_match_within_a_second_or_two() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        assert!(same_time(Some(t), Some(t + Duration::from_millis(900))));
        assert!(!same_time(Some(t), Some(t + Duration::from_secs(5))));
        assert!(!same_time(Some(t), None));
    }
}
