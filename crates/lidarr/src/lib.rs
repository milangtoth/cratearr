//! Typed Lidarr API v1 client. Structure ported from Seerr
//! (https://github.com/seerr-team/seerr), server/api/servarr/{base,sonarr}.ts
//! Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
//!
//! Has the connection test (M1) and search (M2). Adding and monitoring music
//! comes in M3.
//! Endpoint mapping: docs/02-lidarr-metadata-ytdlp.md §1.

use cratearr_core::http::{self, Retry};
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not connect to Lidarr. Check the hostname, port and SSL setting.")]
    Unreachable(#[source] reqwest::Error),
    #[error("Lidarr rejected the API key.")]
    Unauthorized,
    #[error("The server answered, but not as Lidarr does. Check the port and URL base.")]
    NotLidarr,
    #[error("Lidarr answered with status {0}.")]
    Status(StatusCode),
}

pub struct Lidarr {
    http: Client,
    /// Ends with a slash, so relative paths join below the URL base.
    api: Url,
    api_key: String,
    retry: Retry,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub app_name: String,
    pub version: String,
    #[serde(default)]
    pub url_base: String,
}

/// Quality and metadata profiles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RootFolder {
    pub id: i64,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: i64,
    pub label: String,
}

/// A search result: one of the two is set.
#[derive(Debug, Deserialize)]
pub struct SearchResult {
    pub artist: Option<Artist>,
    pub album: Option<Album>,
}

/// Search and lookup leave out what the metadata server does not know, or send null.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Artist {
    pub artist_name: String,
    /// MusicBrainz artist id
    pub foreign_artist_id: String,
    pub overview: Option<String>,
    pub disambiguation: Option<String>,
    pub genres: Option<Vec<String>>,
    pub images: Option<Vec<Image>>,
    pub links: Option<Vec<Link>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Album {
    pub title: String,
    /// MusicBrainz release group id
    pub foreign_album_id: String,
    pub overview: Option<String>,
    pub disambiguation: Option<String>,
    pub album_type: Option<String>,
    pub secondary_types: Option<Vec<String>>,
    /// Year 0001 when unknown
    pub release_date: Option<String>,
    pub releases: Option<Vec<Release>>,
    pub genres: Option<Vec<String>>,
    pub images: Option<Vec<Image>>,
    pub artist: Option<Artist>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Release {
    pub track_count: u32,
    /// Milliseconds
    pub duration: i64,
    pub label: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Image {
    pub cover_type: String,
    pub remote_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Link {
    pub url: String,
}

impl Lidarr {
    /// `base` is Lidarr's address including its URL base, if it has one.
    pub fn new(http: Client, mut base: Url, api_key: String, retry: Retry) -> Self {
        let path = format!("{}/api/v1/", base.path().trim_end_matches('/'));
        base.set_path(&path);
        Self {
            http,
            api: base,
            api_key,
            retry,
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        self.query(path, &[]).await
    }

    async fn query<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        let mut url = self.api.join(path).map_err(|_| Error::NotLidarr)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let request = self.http.get(url).header("X-Api-Key", &self.api_key);
        let response = http::send(request, self.retry)
            .await
            .map_err(Error::Unreachable)?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Error::Unauthorized),
            // Lidarr redirects when the URL base is missing.
            status if status.is_redirection() || status == StatusCode::NOT_FOUND => {
                Err(Error::NotLidarr)
            }
            status if !status.is_success() => Err(Error::Status(status)),
            _ => response.json().await.map_err(|error| {
                if error.is_decode() {
                    Error::NotLidarr
                } else {
                    Error::Unreachable(error)
                }
            }),
        }
    }

    /// Also rejects other *arr apps, which answer the same path.
    pub async fn system_status(&self) -> Result<SystemStatus, Error> {
        let status: SystemStatus = self.get("system/status").await?;
        if status.app_name != "Lidarr" {
            return Err(Error::NotLidarr);
        }
        Ok(status)
    }

    pub async fn quality_profiles(&self) -> Result<Vec<Profile>, Error> {
        self.get("qualityprofile").await
    }

    pub async fn metadata_profiles(&self) -> Result<Vec<Profile>, Error> {
        self.get("metadataprofile").await
    }

    pub async fn root_folders(&self) -> Result<Vec<RootFolder>, Error> {
        self.get("rootfolder").await
    }

    pub async fn tags(&self) -> Result<Vec<Tag>, Error> {
        self.get("tag").await
    }

    /// Artists and albums, best match first. At most about 20, without paging.
    pub async fn search(&self, term: &str) -> Result<Vec<SearchResult>, Error> {
        self.query("search", &[("term", term)]).await
    }

    /// `lidarr:<mbid>` looks up one artist.
    pub async fn artist_lookup(&self, term: &str) -> Result<Vec<Artist>, Error> {
        self.query("artist/lookup", &[("term", term)]).await
    }

    /// `lidarr:<release group mbid>` looks up one album.
    pub async fn album_lookup(&self, term: &str) -> Result<Vec<Album>, Error> {
        self.query("album/lookup", &[("term", term)]).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, path},
    };

    async fn lidarr(server: &MockServer, base: &str) -> Lidarr {
        let url = format!("{}{base}", server.uri()).parse().unwrap();
        Lidarr::new(http::client().unwrap(), url, "key".into(), Retry::Never)
    }

    #[tokio::test]
    async fn keeps_the_url_base_and_sends_the_key() {
        let server = MockServer::start().await;
        let body = json!({"appName": "Lidarr", "version": "3.1.6", "urlBase": "/lidarr"});
        Mock::given(path("/lidarr/api/v1/system/status"))
            .and(header("X-Api-Key", "key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
        for base in ["/lidarr", "/lidarr/"] {
            let status = lidarr(&server, base).await.system_status().await.unwrap();
            assert_eq!(status.version, "3.1.6");
        }
    }

    #[tokio::test]
    async fn explains_what_is_wrong() {
        let cases = [
            (ResponseTemplate::new(401), "API key"),
            (ResponseTemplate::new(307), "URL base"),
            (
                ResponseTemplate::new(200).set_body_string("<html>"),
                "URL base",
            ),
            (
                ResponseTemplate::new(200)
                    .set_body_json(json!({"appName": "Sonarr", "version": "4"})),
                "not as Lidarr",
            ),
            (ResponseTemplate::new(500), "status 500"),
        ];
        for (response, expected) in cases {
            let server = MockServer::start().await;
            Mock::given(path("/api/v1/system/status"))
                .respond_with(response)
                .mount(&server)
                .await;
            let error = lidarr(&server, "").await.system_status().await.unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
