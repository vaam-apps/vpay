//! The three seams a host supplies: HTTP, time and a small key-value store.
//! The core never reaches the network, the clock or the disk any other way,
//! which is what lets tests drive it with a fake vpay and lets a web host
//! supply `fetch`.

use std::future::Future;
use std::time::Duration;

/// A completed HTTP exchange. A non-2xx status is still a response.
#[derive(Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// A body can carry a client secret, so only its length is shown.
impl std::fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// The request never produced a response (offline, DNS, TLS, timeout, body over the bound).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError;

/// Largest body the core will read: a session or intent is a few KiB; a logo
/// is capped separately by the caller.
pub const MAX_BODY_BYTES: usize = 512 * 1024;

pub trait Transport: Send + Sync {
    /// `GET url`. No cookies, no credentials header, no redirects.
    fn get(
        &self,
        url: &str,
        max_bytes: usize,
    ) -> impl Future<Output = Result<HttpResponse, TransportError>> + Send;
    /// `POST url` with an `application/x-www-form-urlencoded` body.
    fn post_form(
        &self,
        url: &str,
        body: String,
    ) -> impl Future<Output = Result<HttpResponse, TransportError>> + Send;
}

pub trait Clock: Send + Sync {
    fn now_unix(&self) -> i64;
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send;
}

/// Persisted strings (the config cache, the remembered number). Failures are
/// swallowed by the caller: a store that does not work only costs a refetch.
pub trait Store: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn put(&self, key: &str, value: &str) -> bool;
    fn remove(&self, key: &str);
}

/// A source of numbers in `[0, 1)` for the poll jitter.
pub trait Jitter: Send + Sync {
    fn next(&self) -> f64;
}

/// An in-memory [`Store`], for tests and for hosts with nowhere to persist.
#[derive(Default)]
pub struct MemoryStore(std::sync::Mutex<std::collections::BTreeMap<String, String>>);

impl Store for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().ok()?.get(key).cloned()
    }
    fn put(&self, key: &str, value: &str) -> bool {
        self.0
            .lock()
            .map(|mut m| m.insert(key.to_owned(), value.to_owned()))
            .is_ok()
    }
    fn remove(&self, key: &str) {
        if let Ok(mut m) = self.0.lock() {
            m.remove(key);
        }
    }
}

#[cfg(feature = "http")]
mod http {
    use super::*;
    use std::sync::Arc;

    /// reqwest over rustls (ring provider, vendored Mozilla roots), assembled
    /// the way `sdks/rust` does it: reqwest 0.13's `rustls-no-provider` panics
    /// without a process default, so a built `ClientConfig` is handed in.
    pub struct ReqwestTransport {
        client: reqwest::Client,
    }

    impl ReqwestTransport {
        // `ring::default_provider` is deprecated for lacking post-quantum key
        // exchange; the repository bans aws-lc-rs (the alternative), as `sdks/rust` notes.
        #[allow(deprecated)]
        pub fn new() -> Result<Self, TransportError> {
            let mut roots = rustls::RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .map_err(|_| TransportError)?
            .with_root_certificates(roots)
            .with_no_client_auth();
            config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(20))
                .tls_backend_preconfigured(config)
                .build()
                .map_err(|_| TransportError)?;
            Ok(Self { client })
        }

        async fn finish(
            response: reqwest::Response,
            max_bytes: usize,
        ) -> Result<HttpResponse, TransportError> {
            let status = response.status().as_u16();
            if response
                .content_length()
                .is_some_and(|n| n as usize > max_bytes)
            {
                return Err(TransportError);
            }
            let mut response = response;
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| TransportError)? {
                if body.len() + chunk.len() > max_bytes {
                    return Err(TransportError);
                }
                body.extend_from_slice(&chunk);
            }
            Ok(HttpResponse { status, body })
        }
    }

    impl Transport for ReqwestTransport {
        async fn get(&self, url: &str, max_bytes: usize) -> Result<HttpResponse, TransportError> {
            let response = self
                .client
                .get(url)
                .send()
                .await
                .map_err(|_| TransportError)?;
            Self::finish(response, max_bytes).await
        }
        async fn post_form(&self, url: &str, body: String) -> Result<HttpResponse, TransportError> {
            let response = self
                .client
                .post(url)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await
                .map_err(|_| TransportError)?;
            Self::finish(response, MAX_BODY_BYTES).await
        }
    }

    /// Real time on tokio.
    pub struct TokioClock;

    impl Clock for TokioClock {
        fn now_unix(&self) -> i64 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        }
        async fn sleep(&self, duration: Duration) {
            tokio::time::sleep(duration).await;
        }
    }

    /// A cheap xorshift seeded from the clock: jitter needs spread, not secrecy.
    pub struct SystemJitter(std::sync::atomic::AtomicU64);

    impl Default for SystemJitter {
        fn default() -> Self {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E37_79B9_7F4A_7C15);
            Self(std::sync::atomic::AtomicU64::new(seed | 1))
        }
    }

    impl Jitter for SystemJitter {
        fn next(&self) -> f64 {
            use std::sync::atomic::Ordering::Relaxed;
            let mut x = self.0.load(Relaxed);
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0.store(x, Relaxed);
            (x >> 11) as f64 / (1u64 << 53) as f64
        }
    }
}

#[cfg(feature = "http")]
pub use http::{ReqwestTransport, SystemJitter, TokioClock};
