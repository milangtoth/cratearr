//! Typed Lidarr API v1 client. Structure ported from Seerr
//! (https://github.com/seerr-team/seerr), server/api/servarr/{base,sonarr}.ts
//! Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
//!
//! Endpoint mapping: docs/02-lidarr-metadata-ytdlp.md §1.

use cratearr_core::http::{self, Retry};
use reqwest::{Client, Method, Response, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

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
    #[error("This is already in Lidarr.")]
    Exists,
    /// MusicBrainz, as Lidarr sees it, has nothing with this id.
    #[error("Lidarr does not know this MusicBrainz id.")]
    UnknownId,
    /// Asking again will not help.
    #[error("Lidarr refused: {0}")]
    Rejected(String),
}

/// Part of a 400 answer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct ValidationError {
    property_name: String,
    error_message: String,
    error_code: Option<String>,
}

fn rejection(body: &str) -> Error {
    let Ok(errors) = serde_json::from_str::<Vec<ValidationError>>(body) else {
        return Error::Status(StatusCode::BAD_REQUEST);
    };
    let has_code = |codes: [&str; 2]| {
        let mut found = errors
            .iter()
            .filter_map(|error| error.error_code.as_deref());
        found.any(|code| codes.contains(&code))
    };
    if has_code(["ArtistExistsValidator", "AlbumExistsValidator"]) {
        Error::Exists
    } else if errors
        .iter()
        .any(|error| error.property_name == "MusicbrainzId")
    {
        Error::UnknownId
    } else {
        let messages: Vec<_> = errors
            .into_iter()
            .map(|error| error.error_message)
            .collect();
        Error::Rejected(messages.join(" "))
    }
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

/// An artist in Lidarr's library.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryArtist {
    pub id: i64,
    add_options: Option<Value>,
}

impl LibraryArtist {
    /// After adding an artist, Lidarr loads the albums in the background and then
    /// sets which are monitored. Anything changed before that is overwritten.
    pub fn is_loading(&self) -> bool {
        self.add_options.is_some()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Statistics {
    pub track_file_count: i64,
    pub track_count: i64,
    pub total_track_count: i64,
}

impl Statistics {
    /// Tracks that should be there. `track_count` leaves out the tracks of
    /// albums that are not monitored and have no file.
    pub fn wanted(&self) -> i64 {
        self.total_track_count.max(self.track_count)
    }

    /// Every track has a file.
    pub fn is_complete(&self) -> bool {
        self.track_file_count > 0 && self.track_file_count >= self.wanted()
    }
}

/// An artist with its statistics, as the whole library lists them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncedArtist {
    pub id: i64,
    pub artist_name: String,
    pub foreign_artist_id: String,
    pub links: Option<Vec<Link>>,
    pub images: Option<Vec<Image>>,
    pub statistics: Option<Statistics>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncedAlbum {
    pub id: i64,
    pub artist_id: i64,
    pub title: String,
    pub foreign_album_id: String,
    pub album_type: Option<String>,
    pub release_date: Option<String>,
    pub monitored: bool,
    /// When Lidarr got to know the album
    pub added: Option<String>,
    pub images: Option<Vec<Image>>,
    pub statistics: Option<Statistics>,
}

/// One entry of Lidarr's history. Only what a sync needs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryItem {
    pub artist_id: i64,
    pub album_id: i64,
    pub date: String,
}

/// One download in Lidarr's queue.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QueueItem {
    pub artist_id: Option<i64>,
    pub album_id: Option<i64>,
    pub size: f64,
    pub sizeleft: f64,
    /// `HH:MM:SS`, with days in front when long: `1.02:03:04`
    pub timeleft: Option<String>,
    pub status: Option<String>,
    pub tracked_download_status: Option<String>,
    pub tracked_download_state: Option<String>,
    pub error_message: Option<String>,
    pub status_messages: Option<Vec<StatusMessage>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StatusMessage {
    pub title: Option<String>,
    pub messages: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryAlbum {
    pub id: i64,
    pub foreign_album_id: String,
    #[serde(default)]
    pub monitored: bool,
}

/// How to add an artist, or an album together with its artist.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewArtist {
    pub foreign_artist_id: String,
    pub artist_name: String,
    pub quality_profile_id: i64,
    pub metadata_profile_id: i64,
    pub root_folder_path: String,
}

/// A command that Lidarr runs in the background. `status` is `queued`,
/// `started`, `completed`, `failed`, `aborted`, `cancelled` or `orphaned`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Command {
    pub id: i64,
    pub status: String,
    pub message: Option<String>,
}

impl Command {
    pub fn is_finished(&self) -> bool {
        !matches!(self.status.as_str(), "queued" | "started" | "")
    }

    pub fn is_completed(&self) -> bool {
        self.status == "completed"
    }
}

/// A file that Lidarr has for an album.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackFile {
    pub id: i64,
    pub album_id: i64,
    pub path: String,
}

/// A track of an album, as Lidarr lists it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AlbumTrack {
    pub id: i64,
    pub title: String,
    /// Can be `A1` on vinyl
    pub track_number: String,
    pub absolute_track_number: i64,
    pub medium_number: i64,
    pub has_file: bool,
    /// 0 when there is no file
    pub track_file_id: i64,
}

/// A file that Lidarr found in a folder, and what it thinks it is.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ManualItem {
    pub id: i64,
    pub path: String,
    pub album_release_id: i64,
    pub quality: Value,
    pub rejections: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct HistoryPage {
    total_records: u64,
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
        Self::answer(response).await
    }

    async fn write<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<T, Error> {
        let url = self.api.join(path).map_err(|_| Error::NotLidarr)?;
        let request = self.http.request(method, url).json(body);
        let request = request.header("X-Api-Key", &self.api_key);
        let response = http::send(request, Retry::Never)
            .await
            .map_err(Error::Unreachable)?;
        Self::answer(response).await
    }

    async fn answer<T: DeserializeOwned>(response: Response) -> Result<T, Error> {
        match response.status() {
            StatusCode::BAD_REQUEST => {
                let body = response.text().await.map_err(Error::Unreachable)?;
                Err(rejection(&body))
            }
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

    // Library ---------------------------------------------------------------

    pub async fn artist_by_mbid(&self, mbid: &str) -> Result<Option<LibraryArtist>, Error> {
        let found: Vec<LibraryArtist> = self.query("artist", &[("mbId", mbid)]).await?;
        Ok(found.into_iter().next())
    }

    /// `monitor`: which albums to monitor, `all`, `future` or `none`. Starts no search.
    pub async fn add_artist(
        &self,
        artist: &NewArtist,
        monitor: &str,
        monitor_new_items: &str,
    ) -> Result<LibraryArtist, Error> {
        let mut body = json!(artist);
        body["monitored"] = json!(true);
        body["monitorNewItems"] = json!(monitor_new_items);
        body["addOptions"] = json!({
            "monitor": monitor,
            "monitored": true,
            "searchForMissingAlbums": false,
        });
        self.write(Method::POST, "artist", &body).await
    }

    /// The whole library can be big, so these wait longer than other calls.
    async fn big<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        let mut url = self.api.join(path).map_err(|_| Error::NotLidarr)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let request = self.http.get(url).header("X-Api-Key", &self.api_key);
        let request = request.timeout(std::time::Duration::from_secs(120));
        let response = http::send(request, self.retry)
            .await
            .map_err(Error::Unreachable)?;
        Self::answer(response).await
    }

    pub async fn library_artists(&self) -> Result<Vec<SyncedArtist>, Error> {
        self.big("artist", &[]).await
    }

    /// All albums, with their statistics.
    pub async fn library_albums(&self) -> Result<Vec<SyncedAlbum>, Error> {
        self.big("album", &[]).await
    }

    pub async fn artist_albums(&self, artist_id: i64) -> Result<Vec<SyncedAlbum>, Error> {
        self.big("album", &[("artistId", &artist_id.to_string())])
            .await
    }

    pub async fn library_artist(&self, artist_id: i64) -> Result<Option<SyncedArtist>, Error> {
        let path = format!("artist/{artist_id}");
        match self.get(&path).await {
            // Lidarr answers 404 for an artist it does not have
            Err(Error::NotLidarr) => Ok(None),
            other => other.map(Some),
        }
    }

    /// What happened since `date` (ISO time, UTC).
    pub async fn history_since(&self, date: &str) -> Result<Vec<HistoryItem>, Error> {
        self.big("history/since", &[("date", date)]).await
    }

    /// When files of an album were imported since `date`: one entry for each file.
    pub async fn imports_since(&self, date: &str) -> Result<Vec<HistoryItem>, Error> {
        // 3 is `trackFileImported`
        let query = [("date", date), ("eventType", "3")];
        self.big("history/since", &query).await
    }

    pub async fn queue(&self) -> Result<Vec<QueueItem>, Error> {
        self.query("queue/details", &[("includeAlbum", "false")])
            .await
    }

    pub async fn albums(&self, artist_id: i64) -> Result<Vec<LibraryAlbum>, Error> {
        self.query("album", &[("artistId", &artist_id.to_string())])
            .await
    }

    /// Adds an album that the artist's metadata profile leaves out. The artist
    /// must be in Lidarr already.
    pub async fn add_album(&self, mbid: &str, artist: &NewArtist) -> Result<LibraryAlbum, Error> {
        let body = json!({
            "foreignAlbumId": mbid,
            "monitored": true,
            // Lidarr's own default. Left out it means no, and then downloads of
            // any other edition are not imported.
            "anyReleaseOk": true,
            "addOptions": {"addType": "manual", "searchForNewAlbum": false},
            "artist": artist,
        });
        self.write(Method::POST, "album", &body).await
    }

    pub async fn monitor_albums(&self, album_ids: &[i64]) -> Result<(), Error> {
        let body = json!({"albumIds": album_ids, "monitored": true});
        let _: Value = self.write(Method::PUT, "album/monitor", &body).await?;
        Ok(())
    }

    /// Lidarr ignores monitored albums as long as their artist is not monitored.
    /// `tags` are added to the ones the artist has.
    pub async fn monitor_artist(
        &self,
        artist_id: i64,
        monitor_new_items: Option<&str>,
        tags: &[i64],
    ) -> Result<(), Error> {
        let mut body = json!({
            "artistIds": [artist_id],
            "monitored": true,
            "tags": tags,
            "applyTags": "add",
        });
        if let Some(option) = monitor_new_items {
            body["monitorNewItems"] = json!(option);
        }
        let _: Value = self.write(Method::PUT, "artist/editor", &body).await?;
        Ok(())
    }

    /// Searches the indexers for all monitored albums without files.
    pub async fn search_artist(&self, artist_id: i64) -> Result<(), Error> {
        let body = json!({"name": "ArtistSearch", "artistId": artist_id});
        let _: Value = self.write(Method::POST, "command", &body).await?;
        Ok(())
    }

    pub async fn search_albums(&self, album_ids: &[i64]) -> Result<(), Error> {
        let body = json!({"name": "AlbumSearch", "albumIds": album_ids});
        let _: Value = self.write(Method::POST, "command", &body).await?;
        Ok(())
    }

    // Importing -------------------------------------------------------------

    /// Starts the scan of a folder that Lidarr sees under this path. It
    /// answers at once and imports later: ask `command` until it is finished.
    pub async fn scan_downloaded(&self, path: &str) -> Result<Command, Error> {
        let body = json!({"name": "DownloadedAlbumsScan", "path": path, "importMode": "move"});
        self.write(Method::POST, "command", &body).await
    }

    pub async fn command(&self, id: i64) -> Result<Command, Error> {
        self.get(&format!("command/{id}")).await
    }

    pub async fn track_files(&self, album_id: i64) -> Result<Vec<TrackFile>, Error> {
        self.query("trackfile", &[("albumId", &album_id.to_string())])
            .await
    }

    pub async fn album_tracks(&self, album_id: i64) -> Result<Vec<AlbumTrack>, Error> {
        self.query("track", &[("albumId", &album_id.to_string())])
            .await
    }

    /// What Lidarr makes of the files in a folder.
    pub async fn manual_items(
        &self,
        folder: &str,
        artist_id: i64,
    ) -> Result<Vec<ManualItem>, Error> {
        let query = [
            ("folder", folder),
            ("artistId", &artist_id.to_string()),
            ("filterExistingFiles", "false"),
            ("replaceExistingFiles", "false"),
        ];
        self.big("manualimport", &query).await
    }

    /// Tells Lidarr which album and tracks the files are. `items` follow
    /// `ManualImportUpdateResource`.
    pub async fn update_manual(&self, items: &Value) -> Result<(), Error> {
        let _: Value = self.write(Method::POST, "manualimport", items).await?;
        Ok(())
    }

    /// Imports files that were matched by hand. `files` follow `ManualImportFile`.
    pub async fn import_manual(&self, files: &[Value]) -> Result<Command, Error> {
        let body = json!({"name": "ManualImport", "importMode": "move", "files": files});
        self.write(Method::POST, "command", &body).await
    }

    /// How often Lidarr grabbed a release for the album.
    pub async fn grabs(&self, album_id: i64) -> Result<u64, Error> {
        let query = [
            ("page", "1"),
            ("pageSize", "1"),
            ("albumId", &album_id.to_string()),
            ("eventType", "1"),
        ];
        let page: HistoryPage = self.query("history", &query).await?;
        Ok(page.total_records)
    }

    /// Returns the existing tag if there is one.
    pub async fn create_tag(&self, label: &str) -> Result<Tag, Error> {
        self.write(Method::POST, "tag", &json!({"label": label}))
            .await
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

    #[tokio::test]
    async fn the_import_methods_send_what_lidarr_expects() {
        use wiremock::matchers::{body_json, method, query_param};
        let server = MockServer::start().await;
        let scan =
            json!({"name": "DownloadedAlbumsScan", "path": "/staging/7", "importMode": "move"});
        Mock::given(method("POST"))
            .and(path("/api/v1/command"))
            .and(body_json(scan))
            .respond_with(
                ResponseTemplate::new(201).set_body_json(json!({"id": 5, "status": "queued"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        let manual = json!({"name": "ManualImport", "importMode": "move",
                            "files": [{"path": "/staging/7/a.opus", "trackIds": [3]}]});
        Mock::given(method("POST"))
            .and(path("/api/v1/command"))
            .and(body_json(manual))
            .respond_with(
                ResponseTemplate::new(201).set_body_json(json!({"id": 6, "status": "queued"})),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/api/v1/command/5"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"id": 5, "status": "completed", "message": "done"})),
            )
            .mount(&server)
            .await;
        Mock::given(path("/api/v1/trackfile"))
            .and(query_param("albumId", "9"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!([{"id": 11, "albumId": 9, "path": "/music/a.flac", "size": 1}]),
            ))
            .mount(&server)
            .await;
        let tracks = json!([
            {"id": 3, "title": "A", "trackNumber": "A1", "absoluteTrackNumber": 1,
             "mediumNumber": 1, "hasFile": true, "trackFileId": 11},
            {"id": 4, "title": "B", "trackNumber": "2", "absoluteTrackNumber": 2, "mediumNumber": 1}
        ]);
        Mock::given(path("/api/v1/track"))
            .and(query_param("albumId", "9"))
            .respond_with(ResponseTemplate::new(200).set_body_json(tracks))
            .mount(&server)
            .await;
        let items = json!([{"id": 1, "path": "/staging/7/a.opus", "albumReleaseId": 4,
                            "quality": {"quality": {"id": 19}}, "rejections": [{"reason": "x"}]}]);
        Mock::given(method("GET"))
            .and(path("/api/v1/manualimport"))
            .and(query_param("folder", "/staging/7"))
            .and(query_param("artistId", "2"))
            .and(query_param("filterExistingFiles", "false"))
            .and(query_param("replaceExistingFiles", "false"))
            .respond_with(ResponseTemplate::new(200).set_body_json(items))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/v1/manualimport"))
            .and(body_json(json!([{"id": 1}])))
            .respond_with(ResponseTemplate::new(202).set_body_json(json!([])))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/api/v1/history"))
            .and(query_param("albumId", "9"))
            .and(query_param("eventType", "1"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"totalRecords": 2, "records": []})),
            )
            .mount(&server)
            .await;

        let client = lidarr(&server, "").await;
        let command = client.scan_downloaded("/staging/7").await.unwrap();
        assert_eq!(command.id, 5);
        assert!(!command.is_finished());
        let done = client.command(5).await.unwrap();
        assert!(done.is_finished() && done.is_completed());
        let files = client.track_files(9).await.unwrap();
        assert_eq!((files[0].id, files[0].path.as_str()), (11, "/music/a.flac"));
        let tracks = client.album_tracks(9).await.unwrap();
        assert_eq!(tracks[0].track_number, "A1");
        assert!(tracks[0].has_file && tracks[0].track_file_id == 11);
        assert!(!tracks[1].has_file && tracks[1].track_file_id == 0);
        let found = client.manual_items("/staging/7", 2).await.unwrap();
        assert_eq!(
            (found[0].album_release_id, found[0].rejections.len()),
            (4, 1)
        );
        client.update_manual(&json!([{"id": 1}])).await.unwrap();
        let file = json!({"path": "/staging/7/a.opus", "trackIds": [3]});
        assert_eq!(client.import_manual(&[file]).await.unwrap().id, 6);
        assert_eq!(client.grabs(9).await.unwrap(), 2);
    }

    #[test]
    fn a_command_is_finished_unless_it_is_waiting_or_running() {
        for status in ["queued", "started", ""] {
            let command = Command {
                status: status.into(),
                ..Command::default()
            };
            assert!(!command.is_finished(), "{status}");
        }
        for status in ["completed", "failed", "aborted", "cancelled", "orphaned"] {
            let command = Command {
                status: status.into(),
                ..Command::default()
            };
            assert!(command.is_finished(), "{status}");
            assert_eq!(command.is_completed(), status == "completed");
        }
    }

    #[test]
    fn reads_validation_errors() {
        // Recorded from Lidarr 3.1.6
        let exists = r#"[{"propertyName": "ForeignArtistId", "errorCode": "ArtistExistsValidator",
            "errorMessage": "This artist has already been added."}]"#;
        assert!(matches!(rejection(exists), Error::Exists));
        let unknown = r#"[{"propertyName": "MusicbrainzId",
            "errorMessage": "An album with this ID was not found"}]"#;
        assert!(matches!(rejection(unknown), Error::UnknownId));
        let profile = r#"[{"propertyName": "QualityProfileId",
            "errorCode": "QualityProfileExistsValidator",
            "errorMessage": "Quality Profile does not exist"}]"#;
        let error = rejection(profile).to_string();
        assert_eq!(error, "Lidarr refused: Quality Profile does not exist");
        assert!(matches!(rejection("oops"), Error::Status(_)));
    }
}
