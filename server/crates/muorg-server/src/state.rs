use crate::cast::{CastState, DiscoveryState};
use crate::config::{ImageFetchConfig, TranscodingConfig};
use crate::musicbrainz::AutoTagService;
use crate::ratelimit::RateLimiter;
use muorg_core::catalog::Catalog;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

struct StreamToken {
    track_id: i64,
    expires_at: Instant,
}

pub struct StreamTokens {
    inner: Mutex<HashMap<String, StreamToken>>,
}

impl Default for StreamTokens {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamTokens {
    pub fn new() -> Self {
        Self { inner: Mutex::new(HashMap::new()) }
    }

    pub fn issue(&self, track_id: i64, ttl_secs: u64) -> String {
        let token = Uuid::new_v4().to_string();
        let mut map = self.inner.lock().unwrap();
        map.retain(|_, v| v.expires_at > Instant::now());
        map.insert(token.clone(), StreamToken {
            track_id,
            expires_at: Instant::now() + Duration::from_secs(ttl_secs),
        });
        token
    }

    pub fn validate(&self, token: &str, track_id: i64) -> bool {
        let map = self.inner.lock().unwrap();
        match map.get(token) {
            Some(entry) => entry.track_id == track_id && entry.expires_at > Instant::now(),
            None => false,
        }
    }
}

/// Tokens for `GET /castproxy/{token}`: each maps to an upstream URL the
/// server fetches and re-streams to a cast device on the LAN (used when the
/// app is in online mode and the track only exists on the remote server).
pub struct ProxySources {
    inner: Mutex<HashMap<String, ProxySource>>,
}

struct ProxySource {
    source_url: String,
    expires_at: Instant,
}

impl Default for ProxySources {
    fn default() -> Self {
        Self::new()
    }
}

impl ProxySources {
    pub fn new() -> Self {
        Self { inner: Mutex::new(HashMap::new()) }
    }

    pub fn issue(&self, source_url: String, ttl_secs: u64) -> String {
        let token = Uuid::new_v4().to_string();
        let mut map = self.inner.lock().unwrap();
        map.retain(|_, v| v.expires_at > Instant::now());
        map.insert(token.clone(), ProxySource {
            source_url,
            expires_at: Instant::now() + Duration::from_secs(ttl_secs),
        });
        token
    }

    /// The live upstream URL for `token`, if any.
    pub fn get(&self, token: &str) -> Option<String> {
        let map = self.inner.lock().unwrap();
        match map.get(token) {
            Some(entry) if entry.expires_at > Instant::now() => Some(entry.source_url.clone()),
            _ => None,
        }
    }
}

/// Cache key for a transcoded track: identity plus the source's mtime, so a
/// re-scanned/re-uploaded file with the same id does not serve stale bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TranscodeKey {
    track_id: i64,
    mtime_secs: u64,
}

/// In-memory LRU of full FLAC→MP3 transcodes, keyed by `(track_id, mtime)`.
///
/// Serving a cached byte buffer with `Content-Length` + ranges (rather than a
/// live chunked stream) is what makes a FLAC track behave like a seekable file
/// in the browser, fixing the "audio skips back ~30s" desync.
pub struct TranscodeCache {
    inner: Mutex<HashMap<TranscodeKey, Arc<Vec<u8>>>>,
    order: Mutex<VecDeque<TranscodeKey>>,
    max_entries: usize,
}

impl TranscodeCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            order: Mutex::new(VecDeque::new()),
            max_entries: max_entries.max(1),
        }
    }

    pub fn get(&self, track_id: i64, mtime_secs: u64) -> Option<Arc<Vec<u8>>> {
        let key = TranscodeKey { track_id, mtime_secs };
        let map = self.inner.lock().unwrap();
        let hit = map.get(&key).cloned();
        if hit.is_some() {
            // Mark as most-recently-used.
            let mut order = self.order.lock().unwrap();
            order.retain(|k| *k != key);
            order.push_back(key);
        }
        hit
    }

    pub fn insert(&self, track_id: i64, mtime_secs: u64, bytes: Arc<Vec<u8>>) {
        let key = TranscodeKey { track_id, mtime_secs };
        let mut map = self.inner.lock().unwrap();
        let mut order = self.order.lock().unwrap();
        order.retain(|k| *k != key);
        order.push_back(key);
        map.insert(key, bytes);
        while order.len() > self.max_entries {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
    }
}

/// Cache key for a downscaled cover thumbnail: identity plus the source's
/// mtime and the requested edge, so a re-written cover or a different size
/// never serves stale bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ThumbKey {
    track_id: i64,
    size: u32,
    mtime_secs: u64,
}

/// In-memory LRU of downscaled cover thumbnails (`?size=` variants), keyed by
/// `(track_id, size, mtime)`. Album art is square and usually ≤ 500 px, so
/// most variants are a few tens of KB; 512 entries bounds the cache well
/// under 50 MB even for unusually large art.
pub struct ThumbnailCache {
    inner: Mutex<HashMap<ThumbKey, bytes::Bytes>>,
    order: Mutex<VecDeque<ThumbKey>>,
    max_entries: usize,
}

impl ThumbnailCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            order: Mutex::new(VecDeque::new()),
            max_entries: max_entries.max(1),
        }
    }

    pub fn get(&self, track_id: i64, size: u32, mtime_secs: u64) -> Option<bytes::Bytes> {
        let key = ThumbKey { track_id, size, mtime_secs };
        let map = self.inner.lock().unwrap();
        let hit = map.get(&key).cloned();
        if hit.is_some() {
            let mut order = self.order.lock().unwrap();
            order.retain(|k| *k != key);
            order.push_back(key);
        }
        hit
    }

    pub fn insert(&self, track_id: i64, size: u32, mtime_secs: u64, bytes: bytes::Bytes) {
        let key = ThumbKey { track_id, size, mtime_secs };
        let mut map = self.inner.lock().unwrap();
        let mut order = self.order.lock().unwrap();
        order.retain(|k| *k != key);
        order.push_back(key);
        map.insert(key, bytes);
        while order.len() > self.max_entries {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
    }
}

/// Directories `GET /api/admin/browse` may list from or descend into. See
/// `LibraryConfig::browse_roots` for the default-fallback rule.
#[derive(Debug, Clone, Default)]
pub struct BrowseConfig {
    pub content_paths: Vec<String>,
    pub browse_roots: Vec<String>,
}

pub struct AppState {
    pub catalog: Arc<Catalog>,
    /// Serializes the complete check -> move -> catalog-update section for
    /// legacy renames, Smart Transform apply/rollback, and reconciliation.
    pub rename_lock: tokio::sync::Mutex<()>,
    /// Shared manual/startup/scheduled/retry scan execution and active-root
    /// coalescing. Kept on AppState so all routers and the scheduler agree.
    pub scan_coordinator: Arc<crate::scans::ScanCoordinator>,
    pub backup_dir: PathBuf,
    pub backup_retention_count: usize,
    pub auto_tag: AutoTagService,
    pub api_key: String,
    pub tokens: StreamTokens,
    pub proxy_sources: ProxySources,
    pub transcoding_config: TranscodingConfig,
    pub transcode_cache: TranscodeCache,
    pub thumbnail_cache: ThumbnailCache,
    pub server_port: u16,
    /// Port of the stream-only listener bound on all interfaces when the main
    /// listener is loopback-only (the desktop app's sidecar). Cast devices on
    /// the LAN fetch `/stream/{token}/{id}` from this port; `None` when the main
    /// listener is already reachable from the LAN. See `main.rs`.
    pub stream_port: Option<u16>,
    pub cast_discovery: DiscoveryState,
    pub cast_session: CastState,
    pub rate_limiter: RateLimiter,
    pub remotes: Arc<crate::storage::RemoteStores>,
    pub cover_cache: Arc<crate::storage::covers::CoverCache>,
    /// From `library.remote_scan_concurrency`, clamped to `>= 1`. Lets the
    /// rescan route drive a remote scan without carrying the whole `Config`.
    pub remote_scan_concurrency: usize,
    /// Guards on `POST /api/fetch-image`. Set with
    /// [`AppState::with_image_fetch`] rather than through `new`, which has
    /// enough positional arguments already.
    pub image_fetch: ImageFetchConfig,
    /// True while any startup/manual/scheduled/retry scan activity is running.
    /// The coordinator refcounts concurrent roots. `GET /api/health` reports
    /// `Scanning` instead of `Healthy` so a healthcheck can tell "up but busy"
    /// from "up and ready".
    pub scanning: Arc<AtomicBool>,
    /// From `[library] content_paths` / `browse_roots`. Set with
    /// [`AppState::with_browse`] rather than through `new`, which has enough
    /// positional arguments already.
    pub browse: BrowseConfig,
    /// The full parsed TOML config, for `GET /api/admin/config` (which
    /// redacts secrets before responding). Set with [`AppState::with_config`].
    pub config: Arc<crate::config::Config>,
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        catalog: Arc<Catalog>,
        backup_dir: PathBuf,
        backup_retention_count: usize,
        api_key: String,
        server_port: u16,
        transcoding_config: TranscodingConfig,
        remotes: Arc<crate::storage::RemoteStores>,
        cover_cache: Arc<crate::storage::covers::CoverCache>,
        remote_scan_concurrency: usize,
    ) -> Self {
        Self {
            catalog,
            rename_lock: tokio::sync::Mutex::new(()),
            scan_coordinator: Arc::new(crate::scans::ScanCoordinator::new()),
            backup_dir,
            backup_retention_count,
            auto_tag: AutoTagService::new(),
            api_key,
            tokens: StreamTokens::new(),
            proxy_sources: ProxySources::new(),
            transcoding_config,
            transcode_cache: TranscodeCache::new(24),
            thumbnail_cache: ThumbnailCache::new(512),
            server_port,
            stream_port: None,
            // Discovery is started by the caller (main), not here: a test
            // server has no use for an mDNS sweep, and the daemon opens a
            // socket per network interface.
            cast_discovery: DiscoveryState::new(),
            cast_session: CastState::new(),
            rate_limiter: RateLimiter::new(100, 60),
            remotes,
            cover_cache,
            remote_scan_concurrency: remote_scan_concurrency.max(1),
            image_fetch: ImageFetchConfig::default(),
            scanning: Arc::new(AtomicBool::new(false)),
            browse: BrowseConfig::default(),
            config: Arc::new(crate::config::Config::default()),
        }
    }

    /// Attach the full parsed config (used by the admin config endpoint).
    pub fn with_config(mut self, config: Arc<crate::config::Config>) -> Self {
        self.config = config;
        self
    }

    /// Override the image-fetch guards. Defaults are the safe ones, so a caller
    /// that skips this gets the built-in allowlist rather than no allowlist.
    pub fn with_image_fetch(mut self, image_fetch: ImageFetchConfig) -> Self {
        self.image_fetch = image_fetch;
        self
    }

    /// Override the rate limiter. Defaults to 100 requests per 60 s per IP.
    pub fn with_rate_limiter(mut self, max_requests: u32, window_secs: u64) -> Self {
        self.rate_limiter = RateLimiter::new(max_requests, window_secs);
        self
    }

    /// Override the browse-root allowlist. Defaults to empty, which confines
    /// `GET /api/admin/browse` to nothing until configured.
    pub fn with_browse(mut self, browse: BrowseConfig) -> Self {
        self.browse = browse;
        self
    }

    /// Set the stream-only listener's port (see [`AppState::stream_port`]).
    pub fn with_stream_port(mut self, port: u16) -> Self {
        self.stream_port = Some(port);
        self
    }

}
