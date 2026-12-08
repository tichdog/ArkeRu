//! The one WinHTTP layer in Arke: Windows' certificate store and proxy settings apply, and no TLS
//! stack is bundled. Blocking; background threads only.
//!
//! [`Session`], [`Exchange`], [`split_url`] and [`error_text`] are what both users build on:
//! WebDAV's [`WinHttp`] transport here, and the update check and download in the app.

use std::borrow::Cow;
use std::io::Write;

use arke_core::wide;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_AUTOLOGON_POLICY, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WinHttpWriteData,
};
use windows::core::{PCWSTR, w};

use crate::dav::{Body, Progress, Request, Transport};
use crate::error::{RemoteError, RemoteResult};

/// WinHTTP handle, closed on drop. Not an `Owned`: an `HINTERNET` is a bare pointer with no
/// `Free` impl.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    /// `None` for the null handle a failed call returns.
    fn new(raw: *mut core::ffi::c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // Ignored: nothing to do if closing fails.
        // SAFETY: returned by WinHttpOpen/Connect/OpenRequest and not yet closed.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// A URL taken apart for WinHTTP.
#[derive(Debug, PartialEq, Eq)]
pub struct Url<'a> {
    /// `https` rather than `http`.
    pub secure: bool,
    /// Host name or address. An IPv6 address has no brackets, which is how WinHTTP wants it
    /// (it puts them into the `Host` header itself).
    pub host: &'a str,
    /// Port, the scheme's default when the URL has none.
    pub port: u16,
    /// Path and query, `/` when empty. Owned only when the URL has a query but no path
    /// (`https://h?q` asks for `/?q`).
    pub path: Cow<'a, str>,
}

/// `http(s)://[user@]host[:port][/path][?query][#fragment]` taken apart; `None` for any other
/// scheme or a bad port. The user part and the fragment are left out: neither is sent (WinHTTP
/// takes credentials apart, and a fragment stays with the client).
#[must_use]
pub fn split_url(url: &str) -> Option<Url<'_>> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else {
        (false, url.strip_prefix("http://")?)
    };
    let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
    // The authority ends where the path or, with no path, the query starts: a `/` or `?` there is
    // never part of the host.
    let (authority, tail) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let path = match tail.as_bytes().first() {
        None => Cow::Borrowed("/"),
        Some(b'/') => Cow::Borrowed(tail),
        Some(_) => Cow::Owned(format!("/{tail}")),
    };
    // The host comes after the last `@` (`user:pass@host`; an `@` in the user part is `%40`).
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let default = if secure { 443 } else { 80 };
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, tail) = v6.split_once(']')?;
        (host, tail.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        }
    };
    let port = port.map_or(Some(default), |p| p.parse().ok())?;
    Some(Url {
        secure,
        host,
        port,
        path,
    })
}

/// The text for a failed WinHTTP call. WinHTTP's own codes (12001–12999: timeout, name not
/// resolved, can't connect, TLS) aren't in the system message table, so `message()` is empty for
/// them; their text is in winhttp.dll, in the Windows display language. The code if neither has it.
#[must_use]
pub fn error_text(error: &windows::core::Error) -> String {
    let system = error.message();
    if !system.trim().is_empty() {
        return system;
    }
    let code = error.code().0.cast_unsigned();
    if code >> 16 == 0x8007 && (12001..13000).contains(&(code & 0xFFFF)) {
        use windows::Win32::System::Diagnostics::Debug::{
            FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
        };
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: the name is a NUL-terminated literal; winhttp.dll is loaded (the failed call
        // came from it).
        if let Ok(module) = unsafe { GetModuleHandleW(w!("winhttp.dll")) } {
            let mut buf = [0u16; 512];
            // SAFETY: module is winhttp.dll, loaded; the buffer outlives the call and its length
            // is passed.
            let n = unsafe {
                FormatMessageW(
                    FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_IGNORE_INSERTS,
                    Some(module.0.cast_const()),
                    code & 0xFFFF,
                    0,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    buf.len() as u32,
                    None,
                )
            } as usize;
            let text = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
            if !text.trim().is_empty() {
                return format!("{} ({})", text.trim(), code & 0xFFFF);
            }
        }
    }
    format!("0x{code:08X}")
}

/// WinHTTP error -> what the user should hear.
fn describe(err: &windows::core::Error, host: &str) -> RemoteError {
    // HRESULT_FROM_WIN32: facility 7, code in the low word.
    let hr = err.code().0 as u32;
    let code = if (hr >> 16) & 0x1fff == 7 {
        hr & 0xffff
    } else {
        hr
    };
    match code {
        12007 => RemoteError::NoSuchHost(host.to_owned()),
        12029 => RemoteError::Unreachable(host.to_owned()),
        12002 => RemoteError::Timeout,
        12030 | 12031 | 12017 => RemoteError::Lost,
        12037 | 12038 | 12044 | 12045 | 12057 | 12169 | 12175 => {
            RemoteError::Certificate(host.to_owned())
        }
        _ => RemoteError::Server(error_text(err)),
    }
}

/// A WinHTTP session: the proxy setting and the timeouts every request on it gets.
pub struct Session(Handle);

// SAFETY: a WinHTTP session handle may be used from any thread (each request gets its own
// connect and request handles).
unsafe impl Send for Session {}
// SAFETY: as above; the session handle is only read after creation.
unsafe impl Sync for Session {}

impl Session {
    /// Opens a session (no network access yet): through the HTTP proxy `proxy` (`host:port`) when
    /// given, else the way Windows is set up to connect (its proxy settings included). Resolve
    /// 10 s, `connect_ms` to connect, send and receive 30 s each.
    ///
    /// Redirects are not followed automatically: callers that need them handle them themselves
    /// (WebDAV, so a password never crosses origins).
    pub fn open(agent: &str, proxy: Option<&str>, connect_ms: i32) -> windows::core::Result<Self> {
        Self::open_with(agent, proxy, connect_ms, false)
    }

    /// Like [`Self::open`], but WinHTTP may follow redirects itself (HTTPS to HTTP is still
    /// refused). For downloads that carry no credentials.
    pub fn open_following_redirects(
        agent: &str,
        proxy: Option<&str>,
        connect_ms: i32,
    ) -> windows::core::Result<Self> {
        Self::open_with(agent, proxy, connect_ms, true)
    }

    fn open_with(
        agent: &str,
        proxy: Option<&str>,
        connect_ms: i32,
        follow_redirects: bool,
    ) -> windows::core::Result<Self> {
        let agent = wide(agent);
        let proxy = proxy.map(wide);
        let raw = match &proxy {
            // SAFETY: the strings are NUL-terminated and outlive the call.
            Some(proxy) => unsafe {
                WinHttpOpen(
                    PCWSTR(agent.as_ptr()),
                    WINHTTP_ACCESS_TYPE_NAMED_PROXY,
                    PCWSTR(proxy.as_ptr()),
                    w!("<local>"),
                    0,
                )
            },
            // SAFETY: the agent string is NUL-terminated and outlives the call.
            None => unsafe {
                WinHttpOpen(
                    PCWSTR(agent.as_ptr()),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                )
            },
        };
        let session = Handle::new(raw).ok_or_else(windows::core::Error::from_thread)?;
        let policy = if follow_redirects {
            WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
        } else {
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER
        }
        .to_le_bytes();
        // SAFETY: session is a valid handle; `policy` is a 4-byte DWORD for this option.
        unsafe {
            WinHttpSetOption(
                Some(session.0.cast_const()),
                WINHTTP_OPTION_REDIRECT_POLICY,
                Some(&policy),
            )
        }?;
        // Logged, not returned: the session still works, with WinHTTP's default timeouts.
        // SAFETY: session is a valid handle.
        let timeouts = unsafe { WinHttpSetTimeouts(session.0, 10_000, connect_ms, 30_000, 30_000) };
        if let Err(err) = timeouts {
            log::debug!("WinHTTP timeouts not set: {err}");
        }
        Ok(Self(session))
    }

    /// Connects to `url`'s host and opens `method` for its path (nothing is sent yet).
    pub fn exchange(&self, url: &Url<'_>, method: &str) -> windows::core::Result<Exchange> {
        let host = wide(url.host);
        let path = wide(&*url.path);
        let method = wide(method);
        // The handles are owned by Handle and closed in reverse creation order (Exchange drops
        // the request first).
        // SAFETY: the session handle is valid; the host string is NUL-terminated and outlives
        // the call.
        let connect = unsafe { WinHttpConnect(self.0.0, PCWSTR(host.as_ptr()), url.port, 0) };
        let connect = Handle::new(connect).ok_or_else(windows::core::Error::from_thread)?;
        let flags = if url.secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        // SAFETY: connect is a valid connection handle; the strings are NUL-terminated and
        // outlive the call.
        let request = unsafe {
            WinHttpOpenRequest(
                connect.0,
                PCWSTR(method.as_ptr()),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            )
        };
        let request = Handle::new(request).ok_or_else(windows::core::Error::from_thread)?;
        Ok(Exchange {
            request,
            _connect: connect,
        })
    }
}

/// One request and its response on a connection.
pub struct Exchange {
    /// Declared first so it is closed before its connection.
    request: Handle,
    _connect: Handle,
}

impl Exchange {
    /// Adds a `Name: value` header line.
    pub fn add_header(&self, line: &str) -> windows::core::Result<()> {
        let line: Vec<u16> = line.encode_utf16().collect();
        // SAFETY: valid request handle; the buffer is passed with its length.
        unsafe { WinHttpAddRequestHeaders(self.request.0, &line, WINHTTP_ADDREQ_FLAG_ADD) }
    }

    /// Sends the request without a body.
    pub fn send_empty(&self) -> windows::core::Result<()> {
        // SAFETY: valid request handle; no data is passed.
        unsafe { WinHttpSendRequest(self.request.0, None, None, 0, 0, 0) }
    }

    /// Sends the request with `bytes` as its body.
    pub fn send_bytes(&self, bytes: &[u8]) -> windows::core::Result<()> {
        let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        // SAFETY: valid request handle; the buffer outlives the call (the send is synchronous).
        unsafe {
            WinHttpSendRequest(
                self.request.0,
                None,
                Some(bytes.as_ptr().cast()),
                len,
                len,
                0,
            )
        }
    }

    /// Sends the headers of a request whose `total` body bytes follow through [`Self::write`].
    pub fn send_streamed(&self, total: u32) -> windows::core::Result<()> {
        // SAFETY: valid request handle; no data is passed.
        unsafe { WinHttpSendRequest(self.request.0, None, None, 0, total, 0) }
    }

    /// Sends the next part of a streamed body.
    pub fn write(&self, chunk: &[u8]) -> windows::core::Result<()> {
        let mut written = 0u32;
        // SAFETY: valid request handle; the buffer is valid for the call.
        unsafe {
            WinHttpWriteData(
                self.request.0,
                Some(chunk.as_ptr().cast()),
                u32::try_from(chunk.len()).unwrap_or(u32::MAX),
                &raw mut written,
            )
        }
    }

    /// Waits for the response headers (redirects are followed by WinHTTP itself).
    pub fn receive(&self) -> windows::core::Result<()> {
        // SAFETY: valid request handle; the request was sent.
        unsafe { WinHttpReceiveResponse(self.request.0, std::ptr::null_mut()) }
    }

    /// A numeric header (`info` already has the number flag).
    fn number(&self, info: u32) -> windows::core::Result<u32> {
        let mut value = 0u32;
        let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
        // SAFETY: valid request handle; `value` is the 4 bytes of buffer `size` says.
        unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                info,
                PCWSTR::null(),
                Some((&raw mut value).cast()),
                &raw mut size,
                std::ptr::null_mut(),
            )?;
        }
        Ok(value)
    }

    /// The HTTP status of the response.
    pub fn status(&self) -> windows::core::Result<u32> {
        self.number(WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER)
    }

    /// The `Location` a 30x response points at, when it has one.
    pub fn location(&self) -> Option<String> {
        let mut buf = vec![0u16; 2048];
        let mut size = u32::try_from(buf.len() * size_of::<u16>()).ok()?;
        // SAFETY: valid request handle; the buffer is writable for `size` bytes and `size` is a
        // valid in/out length; no header index is used.
        unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(buf.as_mut_ptr().cast()),
                &raw mut size,
                std::ptr::null_mut(),
            )
        }
        .ok()?;
        let chars = usize::try_from(size).ok()? / size_of::<u16>();
        let end = buf[..chars.min(buf.len())]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or_else(|| chars.min(buf.len()));
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    /// Never answer an NTLM/Negotiate challenge with the signed-in user's Windows credentials:
    /// a WebDAV server must not harvest them. Proxy credentials are left to WinHTTP's normal
    /// rules; this is set on WebDAV requests only, not on update downloads.
    pub fn block_default_credentials(&self) -> windows::core::Result<()> {
        let autologon = WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH.to_le_bytes();
        // SAFETY: request is a valid request handle; `autologon` is a 4-byte DWORD.
        unsafe {
            WinHttpSetOption(
                Some(self.request.0.cast_const()),
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                Some(&autologon),
            )
        }
    }

    /// `Content-Length` of the response, when it has one.
    #[must_use]
    pub fn content_length(&self) -> Option<u64> {
        self.number(WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER)
            .ok()
            .map(u64::from)
    }

    /// Reads the next part of the body into `buf`; 0 at its end.
    pub fn read(&self, buf: &mut [u8]) -> windows::core::Result<usize> {
        let mut read = 0u32;
        // SAFETY: valid request handle; the buffer is valid for the call.
        unsafe {
            WinHttpReadData(
                self.request.0,
                buf.as_mut_ptr().cast(),
                u32::try_from(buf.len()).unwrap_or(u32::MAX),
                &raw mut read,
            )?;
        }
        Ok(read as usize)
    }
}

/// HTTP over WinHTTP for WebDAV, one session for the app's lifetime.
pub struct WinHttp {
    session: Session,
}

/// Chunk size for uploads and downloads.
const CHUNK: usize = 256 * 1024;

impl WinHttp {
    /// Opens the session (no network access yet).
    pub fn new() -> RemoteResult<Self> {
        let session =
            Session::open("Arke", None, 10_000).map_err(|e| RemoteError::Server(error_text(&e)))?;
        Ok(Self { session })
    }
}

/// Most redirects one WebDAV request may follow (all within one origin).
const MAX_REDIRECTS: usize = 5;

/// Whether a status is a redirect this transport handles itself.
const fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// The URL `location` names, resolved against `current`, or `None` when it isn't a plain HTTP(S)
/// target. Kept strict: no control characters, and no other schemes such as `file:`.
fn redirect_target(current: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if location.is_empty() || location.chars().any(char::is_control) {
        return None;
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return Some(location.to_owned());
    }
    // No other scheme, including `file:`: a redirect may only stay on the HTTP(S) origin.
    if location.split_once(':').is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    }) {
        return None;
    }
    let base = split_url(current)?;
    let scheme = if base.secure { "https" } else { "http" };
    let authority = if base.host.contains(':') {
        format!("[{}]:{}", base.host, base.port)
    } else {
        format!("{}:{}", base.host, base.port)
    };
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("{scheme}://{rest}"));
    }
    if location.starts_with('/') {
        return Some(format!("{scheme}://{authority}{location}"));
    }
    if location.starts_with('#') {
        return None;
    }
    let path = base.path.split('?').next().unwrap_or("/");
    if let Some(query) = location.strip_prefix('?') {
        return Some(format!("{scheme}://{authority}{path}?{query}"));
    }
    let folder = path.rsplit_once('/').map_or(
        "/",
        |(folder, _)| if folder.is_empty() { "/" } else { folder },
    );
    Some(format!("{scheme}://{authority}{folder}/{location}"))
}

/// Whether two URLs name the same scheme, host and port (the only redirects that keep their
/// credentials).
fn same_origin(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (split_url(a), split_url(b)) else {
        return false;
    };
    a.secure == b.secure && a.port == b.port && a.host.eq_ignore_ascii_case(b.host)
}

impl Transport for WinHttp {
    fn send(
        &self,
        mut request: Request<'_>,
        out: &mut dyn Write,
        progress: Progress<'_>,
    ) -> RemoteResult<u16> {
        let mut current = request.url.clone();
        let mut method = request.method;
        let mut redirects = 0usize;
        loop {
            let url = split_url(&current)
                .ok_or_else(|| RemoteError::Server(format!("bad URL {current}")))?;
            let fail = |e: windows::core::Error| describe(&e, url.host);
            let exchange = self.session.exchange(&url, method).map_err(fail)?;
            exchange.block_default_credentials().map_err(fail)?;
            for (name, value) in &request.headers {
                exchange
                    .add_header(&format!("{name}: {value}"))
                    .map_err(fail)?;
            }
            match &mut request.body {
                Body::Empty => exchange.send_empty().map_err(fail)?,
                Body::Bytes(bytes) => exchange.send_bytes(bytes).map_err(fail)?,
                Body::Stream { reader, len } => {
                    let total = u32::try_from(*len).map_err(|_too_big| {
                        RemoteError::Server("files over 4 GB can't be uploaded over WebDAV".into())
                    })?;
                    exchange.send_streamed(total).map_err(fail)?;
                    let mut buf = vec![0u8; CHUNK];
                    let mut sent = 0u64;
                    loop {
                        let n = reader.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        exchange.write(&buf[..n]).map_err(fail)?;
                        sent += n as u64;
                        if !progress(sent) {
                            return Err(RemoteError::Cancelled);
                        }
                    }
                }
            }
            exchange.receive().map_err(fail)?;
            let status = u16::try_from(exchange.status().map_err(fail)?).unwrap_or(0);
            if is_redirect(status) {
                // Only an in-memory body can be sent again; an upload can't be replayed.
                let replayable = !matches!(&request.body, Body::Stream { .. });
                let next = exchange
                    .location()
                    .filter(|_| replayable && redirects < MAX_REDIRECTS)
                    .and_then(|location| redirect_target(&current, &location));
                let Some(next) = next.filter(|next| same_origin(&current, next)) else {
                    // Hand the 30x back: nothing, least of all the password, goes to another host.
                    return Ok(status);
                };
                if status == 303 {
                    // A 303 asks for GET; only a bodyless request has nothing to turn into one.
                    if !matches!(&request.body, Body::Empty) {
                        return Ok(status);
                    }
                    method = "GET";
                }
                current = next;
                redirects += 1;
                continue;
            }
            // Error bodies are HTML pages: not worth reading.
            if !(200..300).contains(&status) {
                return Ok(status);
            }
            let mut buf = vec![0u8; CHUNK];
            let mut done = 0u64;
            loop {
                let read = exchange.read(&mut buf).map_err(fail)?;
                if read == 0 {
                    break;
                }
                out.write_all(&buf[..read])?;
                done += read as u64;
                if !progress(done) {
                    return Err(RemoteError::Cancelled);
                }
            }
            return Ok(status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(url: &str) -> Option<(bool, &str, u16, Cow<'_, str>)> {
        split_url(url).map(|u| (u.secure, u.host, u.port, u.path))
    }

    #[test]
    fn resolves_redirects_and_keeps_credentials_home() {
        assert_eq!(
            redirect_target("https://h/a/b", "c").as_deref(),
            Some("https://h:443/a/c")
        );
        assert_eq!(
            redirect_target("https://h/a/b", "/x?q=1").as_deref(),
            Some("https://h:443/x?q=1")
        );
        assert_eq!(
            redirect_target("https://h/a/b", "//other/x").as_deref(),
            Some("https://other/x")
        );
        assert_eq!(
            redirect_target("http://h:8080/a/b", "?q=1").as_deref(),
            Some("http://h:8080/a/b?q=1")
        );
        assert_eq!(redirect_target("https://h/a", "#top"), None);
        assert_eq!(redirect_target("https://h/a", "file:///C:/x"), None);
        assert_eq!(redirect_target("https://h/a", "x\r\nY"), None);

        assert!(same_origin("https://h/a", "https://H:443/b"));
        assert!(!same_origin("https://h/a", "http://h/a"));
        assert!(!same_origin("https://h/a", "https://h:8443/a"));
        assert!(!same_origin("https://h/a", "https://other/a"));
        assert!(!same_origin("https://h/a", "file:///C:/x"));
    }

    /// A redirect within the same origin is followed; its request carries the header again.
    #[test]
    fn a_same_origin_redirect_is_followed() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let _ = first.read(&mut request);
            first
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\n\
                      Connection: close\r\n\r\n",
                )
                .unwrap();
            drop(first);

            let (mut second, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let n = second.read(&mut request).unwrap();
            second
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
                .unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });

        let client = WinHttp::new().unwrap();
        let mut body = Vec::new();
        let status = client
            .send(
                Request {
                    method: "GET",
                    url: format!("http://127.0.0.1:{port}/start"),
                    headers: vec![("Authorization", "Basic dGVzdDpzZWNyZXQ=".into())],
                    body: Body::Empty,
                },
                &mut body,
                &mut |_| true,
            )
            .unwrap();
        let request = server.join().unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, b"OK");
        assert!(request.starts_with("GET /next "), "{request}");
        assert!(
            request.contains("Authorization: Basic dGVzdDpzZWNyZXQ="),
            "{request}"
        );
    }

    #[test]
    fn a_cross_origin_redirect_is_not_followed() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::time::Duration;

        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let target_port = target.local_addr().unwrap().port();
        let redirect = TcpListener::bind("127.0.0.1:0").unwrap();
        let redirect_port = redirect.local_addr().unwrap().port();
        let redirector = std::thread::spawn(move || {
            let (mut socket, _) = redirect.accept().unwrap();
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target_port}/next\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n"
            );
            socket.write_all(response.as_bytes()).unwrap();
        });

        let client = WinHttp::new().unwrap();
        let status = client
            .send(
                Request {
                    method: "GET",
                    url: format!("http://127.0.0.1:{redirect_port}/"),
                    headers: vec![("Authorization", "Basic dGVzdDpzZWNyZXQ=".into())],
                    body: Body::Empty,
                },
                &mut Vec::new(),
                &mut |_| true,
            )
            .unwrap();
        redirector.join().unwrap();
        assert_eq!(status, 302);
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            target.accept().is_err(),
            "the redirect target on another port was never contacted"
        );
    }

    #[test]
    fn splits_urls() {
        assert_eq!(
            parts("https://h/a%20b/"),
            Some((true, "h", 443, "/a%20b/".into()))
        );
        assert_eq!(
            parts("http://127.0.0.1:8080"),
            Some((false, "127.0.0.1", 8080, "/".into()))
        );
        assert_eq!(
            parts("https://api.github.com/repos/a/b/releases?per_page=30"),
            Some((
                true,
                "api.github.com",
                443,
                "/repos/a/b/releases?per_page=30".into()
            ))
        );
        // A mirror on its own port (`update_route.rs`), with a URL in its path.
        assert_eq!(
            parts("https://mirror.example.com:8443/https://github.com/x"),
            Some((
                true,
                "mirror.example.com",
                8443,
                "/https://github.com/x".into()
            ))
        );
        assert_eq!(parts("ftp://h/"), None);
        assert_eq!(parts("http://h:notaport/"), None);
    }

    /// An IPv6 address reaches WinHTTP without brackets, with or without a port.
    #[test]
    fn ipv6_hosts_lose_their_brackets() {
        assert_eq!(
            parts("http://[::1]:81/x"),
            Some((false, "::1", 81, "/x".into()))
        );
        assert_eq!(
            parts("https://[::1]:8443/"),
            Some((true, "::1", 8443, "/".into()))
        );
        assert_eq!(
            parts("https://[fe80::1]"),
            Some((true, "fe80::1", 443, "/".into()))
        );
        assert_eq!(parts("https://[::1"), None);
    }

    /// The host ends at the path, the query or the fragment, whichever comes first, and a user
    /// part before it is left out; before, both stayed in the host name.
    #[test]
    fn user_query_and_fragment_stay_out_of_the_host() {
        assert_eq!(
            parts("https://user@host/"),
            Some((true, "host", 443, "/".into()))
        );
        assert_eq!(
            parts("http://user:pa:ss@nas:8080/dav"),
            Some((false, "nas", 8080, "/dav".into()))
        );
        assert_eq!(
            parts("https://u@[::1]:8443/x"),
            Some((true, "::1", 8443, "/x".into()))
        );
        assert_eq!(
            parts("https://host?q=1"),
            Some((true, "host", 443, "/?q=1".into()))
        );
        assert_eq!(
            parts("https://host:8443?q=a/b"),
            Some((true, "host", 8443, "/?q=a/b".into()))
        );
        assert_eq!(
            parts("https://host#top"),
            Some((true, "host", 443, "/".into()))
        );
        assert_eq!(
            parts("https://host/a?q#top"),
            Some((true, "host", 443, "/a?q".into()))
        );
        assert_eq!(parts("https://user@host:x/"), None);
    }

    /// #343: a WinHTTP failure (here "name not resolved") says what went wrong instead of
    /// nothing; the system message table doesn't have WinHTTP's codes.
    #[test]
    fn a_winhttp_error_has_text() {
        let error =
            windows::core::Error::from(windows::core::HRESULT(0x8007_2EE7_u32.cast_signed()));
        // A real failure comes after a WinHTTP call, so winhttp.dll is loaded; same here.
        // Ignored: only called to load winhttp.dll; whether the platform is supported doesn't
        // matter here.
        // SAFETY: takes no arguments.
        let _ = unsafe { windows::Win32::Networking::WinHttp::WinHttpCheckPlatform() };
        let text = error_text(&error);
        assert!(text.contains("12007"), "{text}");
        assert!(text.len() > "(12007)".len(), "{text}");
    }
}
