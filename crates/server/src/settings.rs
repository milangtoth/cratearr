//! User-editable settings: one JSON document per section in the `settings` table.
//!
//! Environment variables win. They are laid over the stored values on every read
//! and never saved, so removing a variable brings the stored value back and no
//! secret from the environment ends up in a backup.

use cratearr_core::Permission;
use reqwest::Url;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use sqlx::SqlitePool;
use tokio::sync::RwLock;

use crate::{
    auth::random_token,
    config::{EnvSettings, parse_http_url},
    error::{ApiError, ApiResult},
    notify::split_topic,
};

/// Id of the Lidarr instance that comes from environment variables. Stored
/// instances start at 1.
pub const ENV_LIDARR_ID: i64 = 0;

/// Seerr's `MainSettings`. Field names are kept so the copied UI works.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MainSettings {
    pub application_title: String,
    pub application_url: String,
    pub locale: String,
    pub discover_region: String,
    pub streaming_region: String,
    pub original_language: String,
    pub hide_available: bool,
    pub hide_blocklisted: bool,
    pub hide_requested: bool,
    pub partial_requests_enabled: bool,
    pub enable_special_episodes: bool,
    pub cache_images: bool,
    pub version_check: bool,
    /// Password sign-in for everyone but the owner, who can always use it.
    pub local_login: bool,
    pub media_server_login: bool,
    /// Create an account when someone signs in through Jellyfin or OIDC for the first time.
    pub new_plex_login: bool,
    pub default_permissions: u32,
    pub default_quotas: Value,
}

impl Default for MainSettings {
    fn default() -> Self {
        Self {
            application_title: "Cratearr".into(),
            application_url: String::new(),
            locale: "en".into(),
            discover_region: String::new(),
            streaming_region: String::new(),
            original_language: String::new(),
            hide_available: false,
            hide_blocklisted: false,
            hide_requested: false,
            partial_requests_enabled: true,
            enable_special_episodes: false,
            cache_images: false,
            version_check: false,
            local_login: true,
            media_server_login: true,
            new_plex_login: true,
            default_permissions: Permission::Request.bits(),
            default_quotas: json!({"movie": {}, "tv": {}}),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoginSettings {
    pub jellyfin_url: String,
    pub oidc_issuer_url: String,
    pub oidc_client_id: String,
    pub oidc_client_secret: String,
    /// Label of the sign-in button.
    pub oidc_name: String,
}

impl LoginSettings {
    pub fn oidc_configured(&self) -> bool {
        !self.oidc_issuer_url.is_empty()
            && !self.oidc_client_id.is_empty()
            && !self.oidc_client_secret.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MetadataSettings {
    /// Empty turns Last.fm off.
    pub lastfm_api_key: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationSettings {
    /// Server and topic. Empty turns ntfy off.
    pub ntfy_url: String,
    pub ntfy_token: String,
}

/// Follows Seerr's `SonarrSettings`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LidarrInstance {
    pub id: i64,
    pub name: String,
    pub hostname: String,
    pub port: u16,
    pub use_ssl: bool,
    pub base_url: String,
    pub api_key: String,
    pub external_url: String,
    pub active_profile_id: Option<i64>,
    pub active_profile_name: String,
    pub active_metadata_profile_id: Option<i64>,
    pub active_metadata_profile_name: String,
    pub active_directory: String,
    pub tags: Vec<i64>,
    pub is_default: bool,
    pub is_secondary: bool,
    pub sync_enabled: bool,
    pub prevent_search: bool,
    pub tag_requests: bool,
}

impl LidarrInstance {
    pub fn url(&self) -> ApiResult<Url> {
        let invalid = || ApiError::bad_request("The hostname, port or URL base is not valid.");
        // Anything that could move the request to another host or path
        if self.hostname.is_empty()
            || self.hostname.contains(['/', '\\', '@', '?', '#'])
            || self.hostname.contains(char::is_whitespace)
            || self.base_url.contains(['?', '#'])
            || self.port == 0
        {
            return Err(invalid());
        }
        let scheme = if self.use_ssl { "https" } else { "http" };
        let base = self.base_url.trim_matches('/');
        format!("{scheme}://{}:{}/{base}", self.hostname, self.port)
            .parse()
            .map_err(|_| invalid())
    }

    fn same_address(&self, other: &Self) -> bool {
        self.hostname == other.hostname
            && self.port == other.port
            && self.use_ssl == other.use_ssl
            && self.base_url.trim_matches('/') == other.base_url.trim_matches('/')
    }

    /// The API key is replaced by whether there is one.
    pub fn to_view(&self) -> Value {
        let mut view = json!(self);
        let object = view
            .as_object_mut()
            .expect("a struct serializes to an object");
        object.remove("apiKey");
        object.insert("apiKeySet".into(), json!(!self.api_key.is_empty()));
        object.insert("locked".into(), json!(self.id == ENV_LIDARR_ID));
        view
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Trigger {
    pub enabled: bool,
    pub hours: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DaysTrigger {
    pub enabled: bool,
    pub days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Triggers {
    pub unmapped: Trigger,
    pub unreachable: Trigger,
    pub not_grabbed: DaysTrigger,
}

/// The yt-dlp fallback. Off by default. The folders come from the environment.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FallbackSettings {
    pub enabled: bool,
    pub triggers: Triggers,
    /// How Lidarr sees the staging folder. Empty means the same path.
    pub lidarr_staging_path: String,
    /// Kilobytes per second
    pub rate_limit_kbps: Option<u32>,
}

impl Default for Trigger {
    fn default() -> Self {
        Self {
            enabled: false,
            hours: 72,
        }
    }
}

impl Default for DaysTrigger {
    fn default() -> Self {
        Self {
            enabled: false,
            days: 14,
        }
    }
}

impl Default for Triggers {
    fn default() -> Self {
        Self {
            unmapped: Trigger::default(),
            unreachable: Trigger {
                enabled: false,
                hours: 24,
            },
            not_grabbed: DaysTrigger::default(),
        }
    }
}

impl FallbackSettings {
    fn check(&self) -> ApiResult<()> {
        let t = &self.triggers;
        let hours = |hours: u32| (1..=24 * 365).contains(&hours);
        if !hours(t.unmapped.hours)
            || !hours(t.unreachable.hours)
            || !(1..=365).contains(&t.not_grabbed.days)
        {
            return Err(ApiError::bad_request("A trigger waits 1 hour or more."));
        }
        if self
            .rate_limit_kbps
            .is_some_and(|rate| !(1..=1_000_000).contains(&rate))
        {
            return Err(ApiError::bad_request("The speed limit is not valid."));
        }
        let path = self.lidarr_staging_path.trim();
        if !path.is_empty() && (!path.starts_with('/') || path.contains(['\0', '\n'])) {
            return Err(ApiError::bad_request(
                "Enter the folder as Lidarr sees it, starting with a slash.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Internal {
    initialized: bool,
    api_key: String,
    session_secret: String,
    /// Lidarr's webhook sends this in its URL.
    webhook_token: String,
}

#[derive(Debug, Clone, Default)]
struct Stored {
    main: MainSettings,
    login: LoginSettings,
    lidarr: Vec<LidarrInstance>,
    metadata: MetadataSettings,
    notifications: NotificationSettings,
    fallback: FallbackSettings,
    internal: Internal,
}

pub struct Settings {
    db: SqlitePool,
    env: EnvSettings,
    stored: RwLock<Stored>,
}

impl Settings {
    pub async fn load(db: SqlitePool, env: EnvSettings) -> anyhow::Result<Self> {
        let stored = Stored {
            main: read(&db, "main").await?,
            login: read(&db, "login").await?,
            lidarr: read(&db, "lidarr").await?,
            metadata: read(&db, "metadata").await?,
            notifications: read(&db, "notifications").await?,
            fallback: read(&db, "fallback").await?,
            internal: read(&db, "internal").await?,
        };
        let settings = Self {
            db,
            env,
            stored: RwLock::new(stored),
        };

        let mut stored = settings.stored.write().await;
        let mut internal = stored.internal.clone();
        if internal.api_key.is_empty() {
            internal.api_key = random_token();
        }
        if internal.session_secret.is_empty() {
            internal.session_secret = random_token();
        }
        if internal.webhook_token.is_empty() {
            internal.webhook_token = random_token();
        }
        write(&settings.db, "internal", &internal).await?;
        stored.internal = internal;
        drop(stored);
        Ok(settings)
    }

    // General ---------------------------------------------------------------

    pub async fn main(&self) -> MainSettings {
        let mut main = self.stored.read().await.main.clone();
        if let Some(url) = &self.env.application_url {
            main.application_url.clone_from(url);
        }
        main
    }

    pub fn main_locked(&self) -> Vec<&'static str> {
        self.env
            .application_url
            .iter()
            .map(|_| "applicationUrl")
            .collect()
    }

    /// Applies the known fields of `changes`; others are ignored.
    pub async fn update_main(&self, changes: Map<String, Value>) -> ApiResult<()> {
        let region_changed = changes.contains_key("discoverRegion");
        let mut stored = self.stored.write().await;
        let mut fields = json!(stored.main);
        for (key, value) in changes {
            let Some(field) = fields.get_mut(&key) else {
                continue;
            };
            if key == "applicationUrl"
                && let Some(locked) = &self.env.application_url
            {
                if value != json!(locked) {
                    return Err(locked_error("applicationUrl"));
                }
                continue;
            }
            *field = value;
        }
        let mut main: MainSettings = serde_json::from_value(fields)
            .map_err(|error| ApiError::bad_request(format!("Invalid settings: {error}")))?;
        if !main.application_url.is_empty() {
            check_url(&main.application_url)?;
            if main.application_url.ends_with('/') {
                return Err(ApiError::bad_request("The URL must not end in a slash."));
            }
        }
        // Empty is worldwide
        if region_changed {
            main.discover_region = cratearr_metadata::regions::chosen(&main.discover_region)
                .ok_or_else(|| ApiError::bad_request("Choose a country from the list."))?;
        }
        write(&self.db, "main", &main).await?;
        stored.main = main;
        Ok(())
    }

    // Sign-in methods -------------------------------------------------------

    pub async fn login(&self) -> LoginSettings {
        let mut login = self.stored.read().await.login.clone();
        if let Some(url) = &self.env.jellyfin_url {
            login.jellyfin_url.clone_from(url);
        }
        if let Some(oidc) = &self.env.oidc {
            login.oidc_issuer_url.clone_from(&oidc.issuer_url);
            login.oidc_client_id.clone_from(&oidc.client_id);
            login.oidc_client_secret.clone_from(&oidc.client_secret);
        }
        login
    }

    pub async fn login_view(&self) -> Value {
        let login = self.login().await;
        let mut locked = Vec::new();
        if self.env.jellyfin_url.is_some() {
            locked.push("jellyfinUrl");
        }
        if self.env.oidc.is_some() {
            locked.extend(["oidcIssuerUrl", "oidcClientId", "oidcClientSecret"]);
        }
        json!({
            "jellyfinUrl": login.jellyfin_url,
            "oidcIssuerUrl": login.oidc_issuer_url,
            "oidcClientId": login.oidc_client_id,
            "oidcClientSecretSet": !login.oidc_client_secret.is_empty(),
            "oidcName": login.oidc_name,
            "locked": locked,
        })
    }

    pub async fn update_login(&self, mut new: LoginSettings) -> ApiResult<()> {
        let effective = self.login().await;
        let mut stored = self.stored.write().await;

        if self.env.jellyfin_url.is_some() {
            if new.jellyfin_url != effective.jellyfin_url {
                return Err(locked_error("jellyfinUrl"));
            }
            new.jellyfin_url.clone_from(&stored.login.jellyfin_url);
        } else if !new.jellyfin_url.is_empty() {
            check_url(&new.jellyfin_url)?;
        }

        if self.env.oidc.is_some() {
            if new.oidc_issuer_url != effective.oidc_issuer_url
                || new.oidc_client_id != effective.oidc_client_id
                || !new.oidc_client_secret.is_empty()
            {
                return Err(locked_error("oidcIssuerUrl"));
            }
            new.oidc_issuer_url
                .clone_from(&stored.login.oidc_issuer_url);
            new.oidc_client_id.clone_from(&stored.login.oidc_client_id);
            new.oidc_client_secret
                .clone_from(&stored.login.oidc_client_secret);
        } else if new.oidc_issuer_url.is_empty() {
            new.oidc_client_id.clear();
            new.oidc_client_secret.clear();
        } else {
            check_url(&new.oidc_issuer_url)?;
            if new.oidc_client_id.is_empty() {
                return Err(ApiError::bad_request("OIDC needs a client ID."));
            }
            if new.oidc_client_secret.is_empty() {
                // The secret is sent to the issuer, so it must not follow to a new one.
                if stored.login.oidc_client_secret.is_empty()
                    || stored.login.oidc_issuer_url != new.oidc_issuer_url
                {
                    return Err(ApiError::bad_request("Enter the OIDC client secret."));
                }
                new.oidc_client_secret
                    .clone_from(&stored.login.oidc_client_secret);
            }
        }
        write(&self.db, "login", &new).await?;
        stored.login = new;
        Ok(())
    }

    // Metadata --------------------------------------------------------------

    pub async fn lastfm_api_key(&self) -> String {
        match &self.env.lastfm_api_key {
            Some(key) => key.clone(),
            None => self.stored.read().await.metadata.lastfm_api_key.clone(),
        }
    }

    pub async fn metadata_view(&self) -> Value {
        let locked: &[&str] = match self.env.lastfm_api_key {
            Some(_) => &["lastfmApiKey"],
            None => &[],
        };
        json!({
            "lastfmApiKeySet": !self.lastfm_api_key().await.is_empty(),
            "locked": locked,
        })
    }

    pub async fn update_metadata(&self, new: MetadataSettings) -> ApiResult<()> {
        if self.env.lastfm_api_key.is_some() {
            return Err(locked_error("lastfmApiKey"));
        }
        let mut stored = self.stored.write().await;
        write(&self.db, "metadata", &new).await?;
        stored.metadata = new;
        Ok(())
    }

    // Notifications ---------------------------------------------------------

    pub async fn notifications(&self) -> NotificationSettings {
        match &self.env.ntfy {
            Some(ntfy) => NotificationSettings {
                ntfy_url: ntfy.url.clone(),
                ntfy_token: ntfy.token.clone(),
            },
            None => self.stored.read().await.notifications.clone(),
        }
    }

    pub async fn notifications_view(&self) -> Value {
        let settings = self.notifications().await;
        let locked: &[&str] = match self.env.ntfy {
            Some(_) => &["ntfyUrl", "ntfyToken"],
            None => &[],
        };
        json!({
            "ntfyUrl": settings.ntfy_url,
            "ntfyTokenSet": !settings.ntfy_token.is_empty(),
            "locked": locked,
        })
    }

    /// Checks new settings and fills in the stored token when the form left it
    /// empty. The token only goes to the address it was entered for.
    pub async fn checked_notifications(
        &self,
        mut new: NotificationSettings,
    ) -> ApiResult<NotificationSettings> {
        let current = self.notifications().await;
        if new.ntfy_token.is_empty() && new.ntfy_url == current.ntfy_url {
            new.ntfy_token = current.ntfy_token;
        }
        if !new.ntfy_url.is_empty() && split_topic(&new.ntfy_url).is_none() {
            return Err(ApiError::bad_request(
                "Enter a URL with a topic, such as https://ntfy.example.com/cratearr.",
            ));
        }
        Ok(new)
    }

    pub async fn update_notifications(&self, new: NotificationSettings) -> ApiResult<()> {
        if self.env.ntfy.is_some() {
            return Err(locked_error("ntfyUrl"));
        }
        let new = self.checked_notifications(new).await?;
        let mut stored = self.stored.write().await;
        write(&self.db, "notifications", &new).await?;
        stored.notifications = new;
        Ok(())
    }

    // Fallback --------------------------------------------------------------

    pub async fn fallback(&self) -> FallbackSettings {
        self.stored.read().await.fallback.clone()
    }

    pub async fn update_fallback(&self, mut new: FallbackSettings) -> ApiResult<()> {
        new.lidarr_staging_path = new
            .lidarr_staging_path
            .trim()
            .trim_end_matches('/')
            .to_owned();
        new.check()?;
        let mut stored = self.stored.write().await;
        write(&self.db, "fallback", &new).await?;
        stored.fallback = new;
        Ok(())
    }

    // Lidarr ----------------------------------------------------------------

    pub async fn lidarr(&self) -> Vec<LidarrInstance> {
        let mut instances = self.stored.read().await.lidarr.clone();
        let saved_env = instances
            .iter()
            .position(|instance| instance.id == ENV_LIDARR_ID)
            .map(|index| instances.remove(index));
        if let Some(env) = &self.env.lidarr {
            for instance in &mut instances {
                instance.is_default &= instance.is_secondary;
            }
            let options = saved_env.unwrap_or_else(|| LidarrInstance {
                name: "Lidarr".into(),
                sync_enabled: true,
                ..LidarrInstance::default()
            });
            instances.insert(
                0,
                LidarrInstance {
                    id: ENV_LIDARR_ID,
                    hostname: env.url.host_str().unwrap_or_default().to_owned(),
                    port: env.url.port_or_known_default().unwrap_or_default(),
                    use_ssl: env.url.scheme() == "https",
                    base_url: env.url.path().trim_end_matches('/').to_owned(),
                    api_key: env.api_key.clone(),
                    is_default: true,
                    is_secondary: false,
                    ..options
                },
            );
        }
        instances
    }

    /// The server with this id, or else the default one. Secondary servers are
    /// not used yet.
    pub async fn lidarr_server(&self, id: Option<i64>) -> Option<LidarrInstance> {
        let mut servers = self.lidarr().await;
        servers.retain(|server| !server.is_secondary);
        let position = servers
            .iter()
            .position(|server| Some(server.id) == id)
            .or_else(|| servers.iter().position(|server| server.is_default))?;
        Some(servers.swap_remove(position))
    }

    /// Fills in the stored API key when the form left it empty. The key only
    /// goes to the address it was entered for.
    pub async fn with_lidarr_key(
        &self,
        id: Option<i64>,
        mut instance: LidarrInstance,
    ) -> ApiResult<LidarrInstance> {
        if instance.api_key.is_empty() {
            instance.api_key = self
                .lidarr()
                .await
                .into_iter()
                .find(|known| Some(known.id) == id && known.same_address(&instance))
                .map(|known| known.api_key)
                .ok_or_else(|| ApiError::bad_request("Enter the Lidarr API key."))?;
        }
        Ok(instance)
    }

    /// Creates an instance (`id` is `None`) or replaces one.
    pub async fn save_lidarr(
        &self,
        id: Option<i64>,
        mut new: LidarrInstance,
    ) -> ApiResult<LidarrInstance> {
        new.url()?;
        if new.name.trim().is_empty() {
            return Err(ApiError::bad_request("Enter a name for the server."));
        }
        let current = self.lidarr().await;
        if id == Some(ENV_LIDARR_ID) && self.env.lidarr.is_some() {
            if !new.api_key.is_empty() || !new.same_address(&current[0]) {
                return Err(locked_error("the Lidarr connection"));
            }
            new.is_default = true;
            new.is_secondary = false;
            // Only the options are ours to store.
            new.hostname.clear();
            new.port = 0;
            new.base_url.clear();
        } else {
            if id.is_some_and(|id| !current.iter().any(|known| known.id == id)) {
                return Err(ApiError::not_found("Lidarr server not found."));
            }
            if self.env.lidarr.is_some() && new.is_default && !new.is_secondary {
                return Err(ApiError::bad_request(
                    "The server set by environment variables is the default.",
                ));
            }
            new = self.with_lidarr_key(id, new).await?;
        }

        let mut stored = self.stored.write().await;
        let mut instances = stored.lidarr.clone();
        let highest = instances.iter().map(|known| known.id).max().unwrap_or(0);
        new.id = id.unwrap_or(highest.max(ENV_LIDARR_ID) + 1);
        if new.is_default {
            for known in &mut instances {
                known.is_default &= known.is_secondary != new.is_secondary;
            }
        }
        match instances.iter_mut().find(|known| known.id == new.id) {
            Some(known) => *known = new.clone(),
            None => instances.push(new.clone()),
        }
        write(&self.db, "lidarr", &instances).await?;
        stored.lidarr = instances;
        drop(stored);

        let saved = self
            .lidarr()
            .await
            .into_iter()
            .find(|known| known.id == new.id);
        saved.ok_or_else(|| ApiError::not_found("Lidarr server not found."))
    }

    pub async fn delete_lidarr(&self, id: i64) -> ApiResult<()> {
        if id == ENV_LIDARR_ID {
            return Err(locked_error("the Lidarr connection"));
        }
        let mut stored = self.stored.write().await;
        let mut instances = stored.lidarr.clone();
        instances.retain(|known| known.id != id);
        if instances.len() == stored.lidarr.len() {
            return Err(ApiError::not_found("Lidarr server not found."));
        }
        write(&self.db, "lidarr", &instances).await?;
        stored.lidarr = instances;
        Ok(())
    }

    // Internal --------------------------------------------------------------

    pub async fn initialized(&self) -> bool {
        self.stored.read().await.internal.initialized
    }

    pub async fn set_initialized(&self) -> ApiResult<()> {
        let mut stored = self.stored.write().await;
        let internal = Internal {
            initialized: true,
            ..stored.internal.clone()
        };
        write(&self.db, "internal", &internal).await?;
        stored.internal = internal;
        Ok(())
    }

    /// Cratearr's own API key.
    pub async fn api_key(&self) -> String {
        self.stored.read().await.internal.api_key.clone()
    }

    pub async fn regenerate_api_key(&self) -> ApiResult<()> {
        let mut stored = self.stored.write().await;
        let internal = Internal {
            api_key: random_token(),
            ..stored.internal.clone()
        };
        write(&self.db, "internal", &internal).await?;
        stored.internal = internal;
        Ok(())
    }

    pub async fn webhook_token(&self) -> String {
        self.stored.read().await.internal.webhook_token.clone()
    }

    pub async fn session_secret(&self) -> String {
        match &self.env.session_secret {
            Some(secret) => secret.clone(),
            None => self.stored.read().await.internal.session_secret.clone(),
        }
    }
}

fn locked_error(field: &str) -> ApiError {
    ApiError::bad_request(format!("An environment variable sets {field}."))
}

fn check_url(url: &str) -> ApiResult<()> {
    parse_http_url(url)
        .map(|_| ())
        .map_err(|_| ApiError::bad_request("Enter a URL that starts with http:// or https://."))
}

async fn read<T: DeserializeOwned + Default>(db: &SqlitePool, section: &str) -> anyhow::Result<T> {
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE section = ?")
        .bind(section)
        .fetch_optional(db)
        .await?;
    Ok(match value {
        Some(value) => serde_json::from_str(&value)?,
        None => T::default(),
    })
}

async fn write(db: &SqlitePool, section: &str, value: &impl Serialize) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO settings (section, value) VALUES (?, ?)
         ON CONFLICT (section) DO UPDATE SET value = excluded.value,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ')",
    )
    .bind(section)
    .bind(serde_json::to_string(value)?)
    .execute(db)
    .await?;
    Ok(())
}
