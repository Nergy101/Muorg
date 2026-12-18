use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Default, Clone)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub library: LibraryConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub cors: CorsConfig,
    #[serde(default)]
    pub transcoding: TranscodingConfig,
    #[serde(default)]
    pub images: ImageFetchConfig,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub api_key: String,
    #[serde(default = "default_shutdown_timeout")]
    pub shutdown_timeout_secs: u64,
    /// Requests one IP may make within `rate_limit_window_secs` before the
    /// server answers 429.
    #[serde(default = "default_rate_limit_requests")]
    pub rate_limit_requests: u32,
    /// Length of the rate-limit window, in seconds.
    #[serde(default = "default_rate_limit_window_secs")]
    pub rate_limit_window_secs: u64,
}

fn default_shutdown_timeout() -> u64 { 30 }
fn default_rate_limit_requests() -> u32 { 100 }
fn default_rate_limit_window_secs() -> u64 { 60 }

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 7700,
            api_key: "change-me".to_string(),
            shutdown_timeout_secs: 30,
            rate_limit_requests: default_rate_limit_requests(),
            rate_limit_window_secs: default_rate_limit_window_secs(),
        }
    }
}

#[derive(Debug, Deserialize, Default, Clone)]
pub struct LibraryConfig {
    #[serde(default)]
    pub content_paths: Vec<String>,
    #[serde(default = "default_true")]
    pub scan_on_startup: bool,
    /// Optional global automatic-rescan interval. Zero (the default) disables
    /// scheduled scans. A root_scan_prefs row overrides this value, including
    /// an explicit zero; no row inherits it.
    #[serde(default)]
    pub rescan_interval_secs: u64,
    /// S3-compatible buckets indexed alongside `content_paths`.
    #[serde(default)]
    pub remotes: Vec<RemoteConfig>,
    /// Objects to read tags from in parallel during a remote scan.
    #[serde(default = "default_remote_scan_concurrency")]
    pub remote_scan_concurrency: usize,
    /// Directories `GET /api/admin/browse` may list from or descend into.
    /// Default (empty): falls back to each configured `content_paths` entry's
    /// parent directory (so an operator can see siblings of music already
    /// added) plus the entry itself. The server user's home directory is
    /// never included unless listed here explicitly — on a stock config that
    /// would let anyone with the API key browse the whole filesystem.
    #[serde(default)]
    pub browse_roots: Vec<String>,
}

fn default_true() -> bool { true }
fn default_remote_scan_concurrency() -> usize { 8 }

/// One S3-compatible bucket. Tracks from it are stored as
/// `remote://<name>/<object-key>`.
#[derive(Debug, Deserialize, Clone)]
pub struct RemoteConfig {
    /// Letters, digits, `-` and `_` only — it becomes part of the track URI.
    pub name: String,
    pub bucket: String,
    /// Provider endpoint, e.g. `https://nbg1.your-objectstorage.com`. Omit for AWS S3.
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(default)]
    pub access_key_id: Option<String>,
    #[serde(default)]
    pub secret_access_key: Option<String>,
    /// Optional sub-folder inside the bucket.
    #[serde(default)]
    pub prefix: Option<String>,
    /// `true` for providers that require `<bucket>.<host>` addressing (Hetzner).
    #[serde(default)]
    pub virtual_hosted_style: bool,
    /// Send `UNSIGNED-PAYLOAD` instead of signing request bodies. Some Ceph-based
    /// gateways need this for uploads.
    #[serde(default)]
    pub unsigned_payload: bool,
}

fn default_region() -> String { "auto".to_string() }

#[derive(Debug, Deserialize, Clone)]
pub struct StorageConfig {
    pub db_path: PathBuf,
    pub backup_dir: PathBuf,
    #[serde(default = "default_backup_retention")]
    pub backup_retention_count: usize,
    /// Where extracted cover art for remote tracks is cached. Defaults to
    /// `covers/` next to the database.
    #[serde(default)]
    pub cover_cache_dir: Option<PathBuf>,
    #[serde(default = "default_cover_cache_max_bytes")]
    pub cover_cache_max_bytes: u64,
}

fn default_backup_retention() -> usize { 5 }
fn default_cover_cache_max_bytes() -> u64 { 536_870_912 }

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            db_path: PathBuf::from("./muorg.db"),
            backup_dir: PathBuf::from("./muorg-backups"),
            backup_retention_count: 5,
            cover_cache_dir: None,
            cover_cache_max_bytes: 536_870_912,
        }
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct CorsConfig {
    pub allowed_origins: Vec<String>,
}

impl Default for CorsConfig {
    fn default() -> Self {
        Self {
            allowed_origins: vec![
                "tauri://localhost".to_string(),
                "http://tauri.localhost".to_string(),
            ],
        }
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct TranscodingConfig {
    /// Audio bitrate in kbps (default: 320)
    #[serde(default = "default_transcode_bitrate")]
    pub bitrate: u32,
    /// Output format: "mp3" only for now (default: "mp3")
    #[serde(default = "default_transcode_format")]
    pub format: String,
    /// Output sample rate in Hz (default: 48000)
    #[serde(default = "default_transcode_sample_rate")]
    pub sample_rate: u32,
    /// Downgrade FLAC tracks to the MP3 transcode instead of serving the
    /// original file 1:1 from `GET /stream/flac/{token}/{id}` (default:
    /// false — FLAC is served as-is, with an automatic MP3 fallback for
    /// user agents that cannot decode FLAC, e.g. Safari).
    #[serde(default)]
    pub downgrade_flac_to_mp3: bool,
    /// Downgrade WAV tracks to the MP3 transcode instead of serving the
    /// original file 1:1 from `GET /stream/wav/{token}/{id}` (default:
    /// false — WAV is served as-is; every browser decodes WAV natively).
    #[serde(default)]
    pub downgrade_wav_to_mp3: bool,
}

fn default_transcode_bitrate() -> u32 { 320 }
fn default_transcode_format() -> String { "mp3".to_string() }
fn default_transcode_sample_rate() -> u32 { 48000 }

impl Default for TranscodingConfig {
    fn default() -> Self {
        Self {
            bitrate: 320,
            format: "mp3".to_string(),
            sample_rate: 48000,
            downgrade_flac_to_mp3: false,
            downgrade_wav_to_mp3: false,
        }
    }
}

/// Limits on `POST /api/fetch-image`, the one route that fetches a URL the
/// caller supplies. See `urlguard` for why each of these exists.
#[derive(Debug, Deserialize, Clone)]
pub struct ImageFetchConfig {
    /// Hosts the route may fetch from. An entry also matches its subdomains,
    /// so `archive.org` covers `ia800207.us.archive.org`. Replacing this list
    /// replaces the default — it is not merged with it.
    #[serde(default = "default_image_allowed_hosts")]
    pub allowed_hosts: Vec<String>,
    /// Hard cap on the response body. Enforced while streaming, because a
    /// `Content-Length` is a claim and not a promise.
    #[serde(default = "default_image_max_bytes")]
    pub max_bytes: u64,
    /// Whole-request budget, so a host that accepts the connection and then
    /// stalls cannot hold a worker indefinitely.
    #[serde(default = "default_image_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_image_allowed_hosts() -> Vec<String> {
    crate::urlguard::DEFAULT_ALLOWED_HOSTS
        .iter()
        .map(|s| s.to_string())
        .collect()
}
fn default_image_max_bytes() -> u64 { 10 * 1024 * 1024 }
fn default_image_timeout_secs() -> u64 { 15 }

impl Default for ImageFetchConfig {
    fn default() -> Self {
        Self {
            allowed_hosts: default_image_allowed_hosts(),
            max_bytes: default_image_max_bytes(),
            timeout_secs: default_image_timeout_secs(),
        }
    }
}

impl Config {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read config {}: {}", path.display(), e))?;
        toml::from_str(&content)
            .map_err(|e| format!("Failed to parse config: {}", e))
    }
}
