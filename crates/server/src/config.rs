//! Process configuration from environment variables (docs/03-architecture.md §12).
//!
//! Connection settings found here override the stored ones and lock their field
//! in the UI. They are applied when settings are read and never written to the
//! database.

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, bail};
use reqwest::Url;

use crate::notify::split_topic;

#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub listen: SocketAddr,
    pub log_json: bool,
    /// Take the client's address from `X-Forwarded-For`.
    pub trust_proxy: bool,
    pub env: EnvSettings,
    pub fallback: FallbackEnv,
}

/// Folders are mounts, so they come from the environment and not from the UI.
#[derive(Debug, Clone, Default)]
pub struct FallbackEnv {
    /// Where files wait for Lidarr. Must be on one file system with its `.partial`.
    pub staging_dir: Option<PathBuf>,
    /// Where music goes that Lidarr can't take ("standalone")
    pub library_dir: Option<PathBuf>,
    /// Program locations, for installs that don't have them on `PATH`
    pub yt_dlp: Option<PathBuf>,
    pub deno: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct EnvSettings {
    pub session_secret: Option<String>,
    pub application_url: Option<String>,
    pub lidarr: Option<EnvLidarr>,
    pub jellyfin_url: Option<String>,
    pub oidc: Option<EnvOidc>,
    pub lastfm_api_key: Option<String>,
    pub ntfy: Option<EnvNtfy>,
}

#[derive(Debug, Clone)]
pub struct EnvNtfy {
    /// Server and topic
    pub url: String,
    /// May be empty
    pub token: String,
}

#[derive(Debug, Clone)]
pub struct EnvLidarr {
    pub url: Url,
    pub api_key: String,
}

#[derive(Debug, Clone)]
pub struct EnvOidc {
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Empty variables count as unset, so a compose file can pass them through.
    fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let var = |name: &str| {
            lookup(&format!("CRATEARR_{name}"))
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let url = |name: &str| -> anyhow::Result<Option<String>> {
            var(name)
                .map(|value| {
                    parse_http_url(&value)
                        .with_context(|| format!("CRATEARR_{name} is invalid"))?;
                    Ok(value)
                })
                .transpose()
        };

        let host = var("HOST").unwrap_or_else(|| "0.0.0.0".into());
        let port = var("PORT").unwrap_or_else(|| "5055".into());
        let lidarr = match (url("LIDARR_URL")?, var("LIDARR_API_KEY")) {
            (Some(url), Some(api_key)) => Some(EnvLidarr {
                url: parse_http_url(&url)?,
                api_key,
            }),
            (None, None) => None,
            _ => bail!("set both CRATEARR_LIDARR_URL and CRATEARR_LIDARR_API_KEY, or neither"),
        };
        let oidc = match (
            url("OIDC_ISSUER_URL")?,
            var("OIDC_CLIENT_ID"),
            var("OIDC_CLIENT_SECRET"),
        ) {
            (Some(issuer_url), Some(client_id), Some(client_secret)) => Some(EnvOidc {
                issuer_url,
                client_id,
                client_secret,
            }),
            (None, None, None) => None,
            _ => bail!(
                "set all of CRATEARR_OIDC_ISSUER_URL, CRATEARR_OIDC_CLIENT_ID and \
                 CRATEARR_OIDC_CLIENT_SECRET, or none"
            ),
        };

        let ntfy = match (url("NTFY_URL")?, var("NTFY_TOKEN")) {
            (Some(url), token) => {
                if split_topic(&url).is_none() {
                    bail!(
                        "CRATEARR_NTFY_URL needs a topic, as in https://ntfy.example.com/cratearr"
                    );
                }
                Some(EnvNtfy {
                    url,
                    token: token.unwrap_or_default(),
                })
            }
            (None, None) => None,
            (None, Some(_)) => bail!("CRATEARR_NTFY_TOKEN needs CRATEARR_NTFY_URL"),
        };

        Ok(Self {
            data_dir: var("DATA_DIR").unwrap_or_else(|| "/data".into()).into(),
            listen: format!("{host}:{port}")
                .parse()
                .context("CRATEARR_HOST or CRATEARR_PORT is invalid")?,
            log_json: var("LOG_FORMAT").is_some_and(|value| value == "json"),
            trust_proxy: var("TRUST_PROXY").is_some_and(|value| value == "true" || value == "1"),
            fallback: FallbackEnv {
                staging_dir: var("FALLBACK_STAGING_DIR").map(PathBuf::from),
                library_dir: var("FALLBACK_LIBRARY_DIR").map(PathBuf::from),
                yt_dlp: var("YT_DLP").map(PathBuf::from),
                deno: var("DENO").map(PathBuf::from),
                ffmpeg: var("FFMPEG").map(PathBuf::from),
            },
            env: EnvSettings {
                session_secret: var("SESSION_SECRET"),
                application_url: url("APPLICATION_URL")?
                    .map(|url| url.trim_end_matches('/').to_owned()),
                lidarr,
                jellyfin_url: url("JELLYFIN_URL")?,
                lastfm_api_key: var("LASTFM_API_KEY"),
                ntfy,
                oidc,
            },
        })
    }
}

pub fn parse_http_url(value: &str) -> anyhow::Result<Url> {
    let url: Url = value.parse()?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("the URL must start with http:// or https://");
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        Config::from_lookup(|name| {
            let (_, value) = vars.iter().find(|(key, _)| *key == name)?;
            Some((*value).to_owned())
        })
    }

    #[test]
    fn empty_variables_count_as_unset() {
        let config = config(&[("CRATEARR_LIDARR_URL", ""), ("CRATEARR_PORT", " ")]).unwrap();
        assert!(config.env.lidarr.is_none());
        assert_eq!(config.listen.port(), 5055);
    }

    #[test]
    fn half_a_connection_is_an_error() {
        assert!(config(&[("CRATEARR_LIDARR_URL", "http://lidarr:8686")]).is_err());
        assert!(config(&[("CRATEARR_OIDC_CLIENT_ID", "cratearr")]).is_err());
        assert!(config(&[("CRATEARR_JELLYFIN_URL", "jellyfin:8096")]).is_err());
    }
}
