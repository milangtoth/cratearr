//! Requests from the click to the album in Lidarr. The fake Lidarr keeps a
//! library and behaves like version 3.1.6 where that matters: it loads a new
//! artist's albums late and only then sets what is monitored.

use std::sync::{Arc, Mutex, MutexGuard};

use wiremock::{Request as Received, Respond, matchers::path_regex};

use super::*;
use crate::config::FallbackEnv;
use crate::jobs::{self, Kind};

mod availability;
mod discover;
mod fallback;

/// Track names and an album name that try to leave their folder
const TRICKS: [&str; 4] = ["../../escape", "/etc/absolute", "a/b\\c", ""];
const BAND: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const NAMESAKE: &str = "aaaaaaaa-0000-4000-8000-000000000002";
/// The album cover on Deezer (the test seeds its image cache)
const COVER: &str = "https://cdn-images.dzcdn.net/images/cover/aaaa/500x500-000000-80-0-0.jpg";
/// Where Lidarr's covers come from
const LIDARR_COVER: &str = "https://images.lidarr.audio/cache/https://coverartarchive.org/c";
const FIRST: &str = "bbbbbbbb-0000-4000-8000-000000000001";
const DRILL: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const THIRD: &str = "bbbbbbbb-0000-4000-8000-000000000003";

struct Album {
    id: i64,
    mbid: String,
    monitored: bool,
    /// Tracks with a file, and all tracks
    files: i64,
    total: i64,
}

#[derive(Default)]
struct Library {
    down: bool,
    /// No link from MusicBrainz to Deezer
    no_link: bool,
    /// How often the artist is asked for before its albums are loaded
    loading: u32,
    /// The body it was added with
    artist: Option<Value>,
    artist_monitored: bool,
    tags: Vec<i64>,
    albums: Vec<Album>,
    commands: Vec<Value>,
    pushes: Vec<Value>,
    wikidata: Vec<String>,
    /// Answers every list with nothing
    empty: bool,
    queue: Vec<Value>,
    history: Vec<Value>,
    /// What the fake does when told to import files (the fallback's hand-off)
    import: Import,
    /// Where imported files go
    import_dir: Option<std::path::PathBuf>,
    /// Track files: (id, album id)
    trackfiles: Vec<(i64, i64)>,
    next_trackfile: i64,
    /// Which track (1 to 3) has which track file; a file of Lidarr's own
    /// (a FLAC) is listed here by the test
    track_owner: Vec<(i64, i64)>,
    /// Tracks (1 to 3) that get a file of Lidarr's own while it scans
    grabbed_during_scan: Vec<i64>,
    /// Track files that a manual import replaced
    replaced: Vec<i64>,
    next_command: i64,
    /// Commands that import, in order
    imports: Vec<Value>,
    /// How often a command answers "started" before it is "completed"
    started_for: u32,
    command_polls: std::collections::HashMap<i64, u32>,
    grabs: u64,
    /// Album and track names that try to leave their folder
    tricks: bool,
}

/// How the fake Lidarr takes files that the fallback gives it.
#[derive(Default, Clone, Copy, PartialEq)]
enum Import {
    /// Its scan imports every file
    #[default]
    Scan,
    /// Its scan imports this many files; the manual import takes the rest
    Partial(usize),
    /// Its scan imports nothing; the manual import takes all
    ManualOnly,
    /// Nothing is imported, ever
    Never,
    /// Everything is imported at once but the command never ends
    Hangs,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Library>>);

impl Fake {
    fn lock(&self) -> MutexGuard<'_, Library> {
        self.0.lock().unwrap()
    }

    fn monitored(&self) -> Vec<String> {
        let library = self.lock();
        let monitored = library.albums.iter().filter(|album| album.monitored);
        monitored.map(|album| album.mbid.clone()).collect()
    }
}

fn artist_json(library: &Library) -> Value {
    let files: i64 = library.albums.iter().map(|album| album.files).sum();
    let counted = library
        .albums
        .iter()
        .filter(|album| album.monitored || album.files > 0);
    let wanted: i64 = counted.map(|album| album.total).sum();
    let total: i64 = library.albums.iter().map(|album| album.total).sum();
    json!({
        "id": 7,
        "artistName": "The Band",
        "foreignArtistId": BAND,
        "monitored": library.artist_monitored,
        "addOptions": if library.loading > 0 { json!({}) } else { Value::Null },
        "links": [{"url": "https://www.deezer.com/artist/399", "name": "deezer"}],
        "statistics": {"trackFileCount": files, "trackCount": wanted, "totalTrackCount": total},
    })
}

fn album_json(album: &Album) -> Value {
    let (title, kind, date) = match album.mbid.as_str() {
        FIRST => ("First", "Album", "1997-05-21T00:00:00Z"),
        DRILL => ("Drill", "EP", "1992-05-05T00:00:00Z"),
        _ => ("Third", "Album", "2000-01-01T00:00:00Z"),
    };
    let wanted = if album.monitored || album.files > 0 {
        album.total
    } else {
        0
    };
    json!({
        "id": album.id, "foreignAlbumId": album.mbid, "monitored": album.monitored,
        "artistId": 7, "title": title, "albumType": kind, "releaseDate": date,
        "added": "2020-05-05T10:00:00Z",
        "images": [{"coverType": "cover", "url": format!("/MediaCover/Albums/{}/cover.jpg", album.id),
                    "remoteUrl": format!("{LIDARR_COVER}/{}.jpg", album.id)}],
        "statistics": {
            "trackFileCount": album.files, "trackCount": wanted, "totalTrackCount": album.total,
        },
    })
}

fn found_album(mbid: &str, title: &str, kind: &str, date: &str, artist: &str) -> Value {
    json!({
        "title": title, "foreignAlbumId": mbid, "albumType": kind, "releaseDate": date,
        "artist": {"artistName": "The Band", "foreignArtistId": artist},
    })
}

/// Every file below a folder
fn files_in(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Takes files like Lidarr does with `importMode: move`: out of the folder,
/// into a library, with a track file each. The album is the first one it has.
fn import_files(library: &mut Library, command: &str, body: &Value) {
    let mode = library.import;
    let files: Vec<std::path::PathBuf> = if command == "ManualImport" {
        let paths = body["files"].as_array().unwrap();
        paths
            .iter()
            .map(|file| file["path"].as_str().unwrap().into())
            .collect()
    } else {
        files_in(std::path::Path::new(body["path"].as_str().unwrap()))
    };
    let take = match (mode, command) {
        (Import::Never, _) | (Import::ManualOnly, "DownloadedAlbumsScan") => 0,
        (Import::Partial(count), "DownloadedAlbumsScan") => count,
        _ => files.len(),
    };
    let dir = library.import_dir.clone().expect("a folder for imports");
    let album = library
        .albums
        .iter()
        .position(|album| album.mbid == FIRST)
        .expect("an album");
    let tracks: Vec<i64> = if command == "ManualImport" {
        let items = body["files"].as_array().unwrap();
        items
            .iter()
            .map(|file| file["trackIds"][0].as_i64().unwrap() - 1000)
            .collect()
    } else {
        (1..).take(files.len()).collect()
    };
    for (path, track) in files.into_iter().zip(tracks).take(take) {
        let owner = library.track_owner.iter().position(|(n, _)| *n == track);
        if let Some(index) = owner {
            // A scan refuses a track that has a file; a manual import replaces it
            if command != "ManualImport" {
                continue;
            }
            let (_, old) = library.track_owner.remove(index);
            library.trackfiles.retain(|(id, _)| *id != old);
            library.replaced.push(old);
        }
        let name = path.file_name().unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::rename(&path, dir.join(name)).unwrap();
        library.next_trackfile += 1;
        let id = 500 + library.next_trackfile;
        library.trackfiles.push((id, library.albums[album].id));
        library.track_owner.push((track, id));
        library.albums[album].files += 1;
    }
}

fn invalid(property: &str, code: Option<&str>, message: &str) -> (u16, Value) {
    let error = json!({"propertyName": property, "errorCode": code, "errorMessage": message});
    (400, json!([error]))
}

fn lidarr(library: &mut Library, request: &Received) -> (u16, Value) {
    if library.down {
        return (503, json!({"message": "Service unavailable"}));
    }
    let query = |name: &str| {
        let mut pairs = request.url.query_pairs();
        pairs
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let path = request.url.path().strip_prefix("/lidarr/api/v1/").unwrap();
    match (request.method.as_str(), path) {
        ("GET", "qualityprofile" | "metadataprofile") => (200, json!([{"id": 1, "name": "Any"}])),
        ("GET", "rootfolder") => (200, json!([{"id": 1, "path": "/music"}])),
        ("GET", "tag") => (200, json!([{"id": 3, "label": "vinyl"}])),
        ("POST", "tag") => (201, json!({"id": 9, "label": body["label"]})),
        ("GET", "artist/lookup") => {
            let link = if library.no_link { 1 } else { 399 };
            let links = json!([{"url": format!("https://www.deezer.com/artist/{link}")}]);
            let term = query("term").unwrap();
            let band = json!({"artistName": "The Band", "foreignArtistId": BAND, "links": links});
            let other = json!({"artistName": "The Band", "foreignArtistId": NAMESAKE});
            match term.strip_prefix("lidarr:") {
                Some(BAND) => (200, json!([band])),
                Some(_) => (200, json!([])),
                None => (200, json!([other, band])),
            }
        }
        ("GET", "album/lookup") => {
            let all = [
                found_album(FIRST, "First", "Album", "1997-05-21T00:00:00Z", BAND),
                found_album(DRILL, "Drill", "EP", "1992-05-05T00:00:00Z", BAND),
                found_album(THIRD, "Third", "Album", "2000-01-01T00:00:00Z", BAND),
                found_album(NAMESAKE, "First", "Album", "1997-01-01T00:00:00Z", NAMESAKE),
            ];
            let term = query("term").unwrap();
            let id = term.strip_prefix("lidarr:");
            let found = all
                .into_iter()
                .filter(|album| id.is_none_or(|id| album["foreignAlbumId"] == id));
            (200, found.collect())
        }
        ("GET", "artist") if query("mbId").is_none() => {
            if library.artist.is_none() || library.empty {
                return (200, json!([]));
            }
            (200, json!([artist_json(library)]))
        }
        ("GET", "artist/7") => match library.artist {
            Some(_) if !library.empty => (200, artist_json(library)),
            _ => (404, json!({"message": "NotFound"})),
        },
        ("GET", "history/since") => (200, json!(library.history)),
        ("GET", "queue/details") => (200, json!(library.queue)),
        ("GET", "artist") => {
            if library.artist.is_none() || query("mbId").as_deref() != Some(BAND) {
                return (200, json!([]));
            }
            let answer = json!([artist_json(library)]);
            if library.loading > 0 {
                library.loading -= 1;
                if library.loading == 0 {
                    let monitor = library.artist.as_ref().unwrap()["addOptions"]["monitor"].clone();
                    library.artist_monitored = monitor != "none";
                    for (id, mbid) in [(71, FIRST), (73, THIRD)] {
                        let mbid = mbid.into();
                        let monitored = monitor == "all";
                        library.albums.push(Album {
                            id,
                            mbid,
                            monitored,
                            files: 0,
                            total: 10,
                        });
                    }
                }
            }
            (200, answer)
        }
        ("POST", "artist") => {
            if body["foreignArtistId"] != BAND {
                return invalid(
                    "MusicbrainzId",
                    None,
                    "An artist with this ID was not found",
                );
            }
            if body["qualityProfileId"] == 99 {
                let code = Some("QualityProfileExistsValidator");
                return invalid("QualityProfileId", code, "Quality Profile does not exist");
            }
            assert!(library.artist.is_none(), "added twice");
            library.artist = Some(body);
            library.loading = 2;
            (201, artist_json(library))
        }
        ("GET", "album") if library.empty => (200, json!([])),
        ("GET", "album") => (200, library.albums.iter().map(album_json).collect()),
        ("POST", "album") => {
            assert_eq!(library.loading, 0, "Lidarr would undo this");
            let mbid = body["foreignAlbumId"].as_str().unwrap().to_owned();
            assert_eq!(body["addOptions"]["addType"], "manual");
            assert_eq!(body["anyReleaseOk"], true);
            let album = Album {
                id: 72,
                mbid,
                monitored: true,
                files: 0,
                total: 10,
            };
            let answer = album_json(&album);
            library.albums.push(album);
            (201, answer)
        }
        ("PUT", "album/monitor") => {
            assert_eq!(library.loading, 0, "Lidarr would undo this");
            for album in &mut library.albums {
                if body["albumIds"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(album.id))
                {
                    album.monitored = true;
                }
            }
            (202, json!([]))
        }
        ("PUT", "artist/editor") => {
            assert_eq!(body["applyTags"], "add");
            library.artist_monitored = body["monitored"] == true;
            library.tags = serde_json::from_value(body["tags"].clone()).unwrap();
            (202, json!([]))
        }
        ("GET", "trackfile") => {
            let album: i64 = query("albumId").unwrap().parse().unwrap();
            let files = library.trackfiles.iter().filter(|(_, a)| *a == album);
            let files = files.map(
                |(id, a)| json!({"id": id, "albumId": a, "path": format!("/music/{id}.opus")}),
            );
            (200, files.collect())
        }
        ("GET", "track") => {
            let owner = library.track_owner.clone();
            let tracks = (1..=3).map(|n| {
                let file = owner
                    .iter()
                    .find(|(track, _)| *track == n)
                    .map(|(_, id)| *id);
                json!({"id": 1000 + n, "title": format!("Track {n}"), "trackNumber": n.to_string(),
                       "absoluteTrackNumber": n, "mediumNumber": 1,
                       "hasFile": file.is_some(), "trackFileId": file.unwrap_or(0)})
            });
            (200, tracks.collect())
        }
        ("GET", "history") => (200, json!({"totalRecords": library.grabs, "records": []})),
        ("GET", "manualimport") => {
            let folder = query("folder").unwrap();
            let files = files_in(std::path::Path::new(&folder));
            let items = files.iter().enumerate().map(|(index, path)| {
                json!({"id": index + 1, "path": path.display().to_string(), "albumReleaseId": 5,
                       "quality": {"quality": {"id": 4, "name": "MP3-320"}}, "rejections": []})
            });
            (200, items.collect())
        }
        ("POST", "manualimport") => (202, json!([])),
        ("GET", command) if command.starts_with("command/") => {
            let id: i64 = command.trim_start_matches("command/").parse().unwrap();
            let polls = library.command_polls.entry(id).or_default();
            *polls += 1;
            let done = library.import != Import::Hangs && *polls > library.started_for;
            let status = if done { "completed" } else { "started" };
            (200, json!({"id": id, "status": status}))
        }
        ("POST", "command") => {
            let name = body["name"].as_str().unwrap_or_default().to_owned();
            library.next_command += 1;
            let id = library.next_command;
            if name == "DownloadedAlbumsScan" || name == "ManualImport" {
                library.imports.push(body.clone());
                if name == "DownloadedAlbumsScan" {
                    for track in std::mem::take(&mut library.grabbed_during_scan) {
                        library.trackfiles.push((900 + track, 71));
                        library.track_owner.push((track, 900 + track));
                    }
                }
                import_files(library, &name, &body);
            } else {
                library.commands.push(body);
            }
            (201, json!({"id": id, "status": "queued"}))
        }
        other => panic!("unexpected call: {other:?}"),
    }
}

impl Respond for Fake {
    fn respond(&self, request: &Received) -> ResponseTemplate {
        let mut library = self.lock();
        let path = request.url.path();
        let (status, body) = if path.starts_with("/lidarr/") {
            lidarr(&mut library, request)
        } else if path.starts_with("/wikidata/") {
            let ids = library.wikidata.iter();
            let rows: Vec<_> = ids.map(|id| json!({"mbid": {"value": id}})).collect();
            (200, json!({"results": {"bindings": rows}}))
        } else if path == "/ntfy/" {
            assert_eq!(request.headers["authorization"], "Bearer ntfy-token");
            library
                .pushes
                .push(serde_json::from_slice(&request.body).unwrap());
            (200, json!({}))
        } else {
            let artist = json!({"id": 399, "name": "The Band"});
            let album = |id: i64, title: &str, kind: &str, date: &str| json!({"id": id, "title": title, "record_type": kind, "release_date": date, "artist": artist});
            let all = [
                album(201, "First (Remastered 2009)", "album", "2009-01-01"),
                album(202, "Drill EP", "ep", "1992-05-05"),
                album(203, "Something Else", "album", "2003-01-01"),
            ];
            match path.trim_start_matches("/deezer/") {
                "artist/399" => (200, artist),
                "album/201" => (
                    200,
                    json!({"id": 201, "title": "First (Remastered 2009)", "record_type": "album",
                           "release_date": "2009-01-01", "artist": artist, "nb_tracks": 3,
                           "duration": 620, "cover_big": COVER}),
                ),
                "album/201/tracks" => {
                    let names = if library.tricks {
                        TRICKS
                    } else {
                        ["Alpha", "Bravo", "Charlie", ""]
                    };
                    let tracks = [(names[0], 200), (names[1], 180), (names[2], 240)];
                    let data = tracks.iter().enumerate().map(|(index, (title, seconds))| {
                        json!({"id": 9000 + index, "title": title, "duration": seconds,
                               "track_position": index + 1, "disk_number": 1, "artist": artist})
                    });
                    (200, json!({"data": data.collect::<Vec<_>>(), "total": 3}))
                }
                "artist/399/albums" => (200, json!({"data": all, "total": 3})),
                _ => (
                    200,
                    json!({"error": {"type": "DataException", "message": "no data", "code": 800}}),
                ),
            }
        };
        ResponseTemplate::new(status).set_body_json(body)
    }
}

struct Setup {
    server: Server,
    owner: String,
    fake: Fake,
    _http: MockServer,
}

impl Setup {
    async fn new() -> Self {
        Self::with_fallback(FallbackEnv::default()).await
    }

    async fn with_fallback(fallback: FallbackEnv) -> Self {
        let http = MockServer::start().await;
        let fake = Fake::default();
        Mock::given(path_regex(".*"))
            .respond_with(fake.clone())
            .mount(&http)
            .await;
        let env = EnvSettings {
            ntfy: Some(EnvNtfy {
                url: format!("{}/ntfy/music", http.uri()),
                token: "ntfy-token".into(),
            }),
            application_url: Some("https://music.example.com".into()),
            ..EnvSettings::default()
        };
        let (server, owner) = Server::start_full(env, fallback, &http.uri())
            .await
            .set_up()
            .await;
        let address = http.address();
        let lidarr = json!({
            "name": "Lidarr", "hostname": "127.0.0.1", "port": address.port(), "baseUrl": "/lidarr",
            "apiKey": LIDARR_KEY, "useSsl": false, "isDefault": true, "tagRequests": true,
            "activeProfileId": 1, "activeMetadataProfileId": 1, "activeDirectory": "/music",
            "tags": [3],
        });
        let answer = server.post("/settings/lidarr", &owner, lidarr).await;
        assert!(answer.status.is_success(), "{}", answer.body);
        Self {
            server,
            owner,
            fake,
            _http: http,
        }
    }

    async fn request(&self, cookie: &str, body: Value) -> Value {
        let answer = self.server.post("/request", cookie, body).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.body);
        answer.json()
    }

    async fn show(&self, request: &Value) -> Value {
        let path = format!("/request/{}", request["id"]);
        self.server.get(&path, &self.owner).await.json()
    }

    async fn act(&self, request: &Value, action: &str) -> Answer {
        let path = format!("/request/{}/{action}", request["id"]);
        self.server.post(&path, &self.owner, json!({})).await
    }

    /// Does one job, without waiting until it is due.
    async fn work_once(&self, kind: Kind) -> bool {
        sqlx::query("UPDATE job SET run_after = 0")
            .execute(&self.server.state.db)
            .await
            .unwrap();
        jobs::run_next(&self.server.state, kind).await.unwrap()
    }

    async fn work(&self) {
        for kind in [Kind::Send, Kind::Push] {
            let mut runs = 0;
            while self.work_once(kind).await {
                runs += 1;
                assert!(runs < 20, "never finishes");
            }
        }
    }
}

fn everything(monitor: &str) -> Value {
    json!({"artistId": "deezer:399", "monitor": monitor})
}

fn albums(ids: &[&str]) -> Value {
    json!({"artistId": "deezer:399", "albumIds": ids})
}

const REQUEST: u32 = Permission::Request.bits();

#[tokio::test]
async fn future_adds_the_artist_and_leaves_existing_albums_alone() {
    let setup = Setup::new().await;
    let request = setup.request(&setup.owner, everything("future")).await;
    assert_eq!(request["status"], 2);
    setup.work().await;

    let request = setup.show(&request).await;
    assert_eq!(request["fulfillmentState"], "sent", "{request}");
    assert!(setup.fake.monitored().is_empty());
    let library = setup.fake.lock();
    let added = library.artist.as_ref().unwrap();
    assert_eq!(added["foreignArtistId"], BAND);
    assert_eq!(added["monitorNewItems"], "all");
    assert_eq!(added["addOptions"]["monitor"], "future");
    assert!(library.artist_monitored);
    assert_eq!(library.tags, [3, 9]);
    assert!(library.commands.is_empty(), "nothing to search for");
}

#[tokio::test]
async fn a_pending_request_reaches_ntfy_and_approval_adds_the_music() {
    let setup = Setup::new().await;
    let (_, ann) = setup.server.user(&setup.owner, "ann", REQUEST).await;
    let request = setup.request(&ann, everything("all")).await;
    assert_eq!(request["status"], 1);
    setup.work().await;
    assert!(setup.fake.lock().artist.is_none(), "not approved yet");
    {
        let library = setup.fake.lock();
        let [push] = &library.pushes[..] else {
            panic!("one message")
        };
        assert_eq!(push["topic"], "music");
        assert_eq!(push["title"], "New request: The Band");
        assert_eq!(push["message"], "ann requested all albums.");
        assert_eq!(
            push["click"],
            "https://music.example.com/requests?filter=pending"
        );
    }

    let path = format!("/request/{}/approve", request["id"]);
    let answer = setup.server.post(&path, &ann, json!({})).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert_eq!(setup.act(&request, "approve").await.status, StatusCode::OK);
    assert_eq!(
        setup.act(&request, "approve").await.status,
        StatusCode::CONFLICT
    );
    setup.work().await;
    assert_eq!(setup.show(&request).await["fulfillmentState"], "sent");
    assert_eq!(setup.fake.monitored(), [FIRST, THIRD]);
    let expected = json!({"name": "ArtistSearch", "artistId": 7});
    assert_eq!(setup.fake.lock().commands, [expected]);
    let answer = setup.act(&request, "decline").await;
    assert_eq!(answer.status, StatusCode::CONFLICT, "already in Lidarr");
}

#[tokio::test]
async fn chosen_albums_are_the_only_ones_monitored() {
    let setup = Setup::new().await;
    // The EP is outside the metadata profile, so Lidarr does not load it itself.
    let body = albums(&["deezer:201", "deezer:202"]);
    let request = setup.request(&setup.owner, body).await;
    setup.work().await;
    let request = setup.show(&request).await;
    assert_eq!(request["fulfillmentState"], "sent", "{request}");
    assert_eq!(setup.fake.monitored(), [FIRST, DRILL]);
    let library = setup.fake.lock();
    assert_eq!(library.artist.as_ref().unwrap()["monitorNewItems"], "none");
    assert!(library.artist_monitored);
    let search = json!({"name": "AlbumSearch", "albumIds": [72, 71]});
    assert_eq!(library.commands, [search]);
}

#[tokio::test]
async fn an_artist_without_a_link_waits_for_a_person() {
    let setup = Setup::new().await;
    setup.fake.lock().no_link = true;
    let request = setup.request(&setup.owner, everything("future")).await;
    setup.work().await;
    let request = setup.show(&request).await;
    assert_eq!(request["fulfillmentState"], "needs_mapping");
    assert!(setup.fake.lock().artist.is_none());
    assert_eq!(
        setup.fake.lock().pushes[0]["title"],
        "Needs mapping: The Band"
    );

    let media = &request["artist"]["id"];
    let path = format!("/request/{}/candidates/{media}", request["id"]);
    let candidates = setup.server.get(&path, &setup.owner).await.json();
    assert_eq!(candidates.as_array().unwrap().len(), 2);
    assert_eq!(candidates[0]["linked"], false);

    let path = format!("/request/{}/mapping", request["id"]);
    let map = async |mbid: &str| {
        let body = json!({"mediaId": media, "mbid": mbid});
        setup.server.post(&path, &setup.owner, body).await
    };
    assert_eq!(map("The Band").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(map(NAMESAKE).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(map(BAND).await.status, StatusCode::OK);
    setup.work().await;
    assert_eq!(setup.show(&request).await["fulfillmentState"], "sent");
}

#[tokio::test]
async fn wikidata_helps_unless_it_is_ambiguous() {
    for (ids, expected) in [
        (vec![BAND], "sent"),
        (vec![BAND, NAMESAKE], "needs_mapping"),
    ] {
        let setup = Setup::new().await;
        setup.fake.lock().no_link = true;
        setup.fake.lock().wikidata = ids.into_iter().map(Into::into).collect();
        let request = setup.request(&setup.owner, everything("future")).await;
        setup.work().await;
        assert_eq!(setup.show(&request).await["fulfillmentState"], expected);
    }
}

#[tokio::test]
async fn an_unclear_album_waits_and_can_be_mapped() {
    let setup = Setup::new().await;
    let body = albums(&["deezer:203", "deezer:201"]);
    let request = setup.request(&setup.owner, body).await;
    setup.work().await;
    let request = setup.show(&request).await;
    assert_eq!(request["fulfillmentState"], "needs_mapping");
    let unclear: Vec<_> = request["albums"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|album| album["needsMapping"] == true)
        .collect();
    assert_eq!(unclear.len(), 1);
    assert_eq!(unclear[0]["title"], "Something Else");
    let path = format!("/request/{}/mapping", request["id"]);
    let map = async |mbid: &str| {
        let body = json!({"mediaId": unclear[0]["id"], "mbid": mbid});
        setup.server.post(&path, &setup.owner, body).await.status
    };
    assert_eq!(
        map(NAMESAKE).await,
        StatusCode::BAD_REQUEST,
        "another artist's"
    );
    assert_eq!(map(THIRD).await, StatusCode::OK);
    setup.work().await;
    assert_eq!(setup.show(&request).await["fulfillmentState"], "sent");
    assert_eq!(setup.fake.monitored(), [FIRST, THIRD]);
}

#[tokio::test]
async fn waits_while_lidarr_is_down() {
    let setup = Setup::new().await;
    setup.request(&setup.owner, albums(&["deezer:201"])).await;
    setup.work().await;
    // Everything is resolved, so only the sending is left.
    let request = setup.request(&setup.owner, everything("all")).await;
    setup.fake.lock().down = true;
    assert!(setup.work_once(Kind::Send).await);
    let shown = setup.show(&request).await;
    assert_eq!(shown["fulfillmentState"], "retrying");
    assert_eq!(shown["status"], 2);
    let error = shown["fulfillmentError"].as_str().unwrap();
    assert!(error.contains("503"), "{error}");

    setup.fake.lock().down = false;
    setup.work().await;
    assert_eq!(setup.show(&request).await["fulfillmentState"], "sent");
}

#[tokio::test]
async fn a_restart_in_the_middle_resumes() {
    let mut setup = Setup::new().await;
    let request = setup.request(&setup.owner, everything("all")).await;
    // Adds the artist and stops while Lidarr loads it.
    assert!(setup.work_once(Kind::Send).await);
    assert!(setup.fake.lock().artist.is_some());
    assert_eq!(setup.show(&request).await["fulfillmentState"], "queued");
    setup.server.restart().await;
    setup.work().await;
    assert_eq!(setup.show(&request).await["fulfillmentState"], "sent");
    assert_eq!(setup.fake.lock().commands.len(), 1);
}

#[tokio::test]
async fn refusals_are_final_until_someone_retries() {
    let setup = Setup::new().await;
    let request = setup.request(&setup.owner, everything("all")).await;
    sqlx::query("UPDATE media_request SET quality_profile_id = 99")
        .execute(&setup.server.state.db)
        .await
        .unwrap();
    setup.work().await;
    let failed = setup.show(&request).await;
    assert_eq!(failed["status"], 4);
    let error = "Lidarr refused: Quality Profile does not exist";
    assert_eq!(failed["fulfillmentError"], error);
    assert_eq!(setup.fake.lock().pushes[0]["message"], error);

    sqlx::query("UPDATE media_request SET quality_profile_id = NULL")
        .execute(&setup.server.state.db)
        .await
        .unwrap();
    assert_eq!(setup.act(&request, "retry").await.json()["status"], 2);
    setup.work().await;
    assert_eq!(setup.show(&request).await["fulfillmentState"], "sent");
}

#[tokio::test]
async fn permissions_decide_who_may_request_what() {
    let setup = Setup::new().await;
    let server = &setup.server;
    let only_albums = Permission::RequestAlbum.bits();
    let (ann_id, ann) = server.user(&setup.owner, "ann", only_albums).await;
    let (_, bob) = server.user(&setup.owner, "bob", 0).await;
    let (_, eve) = server
        .user(
            &setup.owner,
            "eve",
            REQUEST | Permission::AutoApprove.bits(),
        )
        .await;

    let status =
        async |cookie: &str, body: Value| server.post("/request", cookie, body).await.status;
    assert_eq!(status(&ann, everything("all")).await, StatusCode::FORBIDDEN);
    assert_eq!(
        status(&bob, albums(&["deezer:201"])).await,
        StatusCode::FORBIDDEN
    );
    let mut as_ann = albums(&["deezer:201"]);
    as_ann["userId"] = json!(ann_id);
    assert_eq!(status(&eve, as_ann.clone()).await, StatusCode::FORBIDDEN);
    for wrong in [
        albums(&[]),
        json!({"artistId": "deezer:399", "monitor": "missing"}),
        json!({"artistId": "deezer:399", "monitor": "all", "albumIds": ["deezer:201"]}),
    ] {
        assert_eq!(status(&setup.owner, wrong).await, StatusCode::BAD_REQUEST);
    }

    // Options from somebody who may not choose them are ignored.
    let mut body = albums(&["deezer:201"]);
    body["profileId"] = json!(99);
    let request = setup.request(&ann, body.clone()).await;
    assert!(request.get("options").is_none() && request.get("fulfillmentError").is_none());
    assert_eq!(
        setup.show(&request).await["options"]["profileId"],
        Value::Null
    );
    body["albumIds"] = json!(["deezer:202"]);
    assert_eq!(status(&setup.owner, body).await, StatusCode::BAD_REQUEST);

    let approved = setup.request(&eve, albums(&["deezer:202"])).await;
    assert_eq!(approved["status"], 2);
    as_ann["albumIds"] = json!(["deezer:203"]);
    let for_ann = setup.request(&setup.owner, as_ann).await;
    assert_eq!(for_ann["requestedBy"]["id"], ann_id);

    // Everybody sees their own requests only.
    let mine = server.get("/request", &ann).await.json();
    assert_eq!(mine["pageInfo"]["results"], 2);
    let path = format!("/request/{}", approved["id"]);
    assert_eq!(server.get(&path, &ann).await.status, StatusCode::FORBIDDEN);
    assert_eq!(
        server.get("/user/1/requests", &ann).await.status,
        StatusCode::FORBIDDEN
    );
    let all = server
        .get("/request?filter=approved", &setup.owner)
        .await
        .json();
    assert_eq!(all["pageInfo"]["results"], 2);
    let count = server.get("/request/count", &ann).await.json();
    assert_eq!((&count["pending"], &count["total"]), (&json!(1), &json!(2)));
    let user = server
        .get(&format!("/user/{ann_id}"), &setup.owner)
        .await
        .json();
    assert_eq!(user["requestCount"], 2);
    assert_eq!(
        server.get("/service/lidarr", &ann).await.status,
        StatusCode::FORBIDDEN
    );
    let answer = server.get("/service/lidarr", &setup.owner).await;
    assert!(!answer.body.contains(LIDARR_KEY));
}

#[tokio::test]
async fn nothing_is_requested_twice() {
    let setup = Setup::new().await;
    let server = &setup.server;
    let (ann_id, ann) = server.user(&setup.owner, "ann", REQUEST).await;
    let first = setup.request(&ann, albums(&["deezer:201"])).await;
    let again = async |body: Value| server.post("/request", &ann, body).await.status;
    assert_eq!(again(albums(&["deezer:201"])).await, StatusCode::CONFLICT);
    let second = setup
        .request(&ann, albums(&["deezer:201", "deezer:202"]))
        .await;
    assert_eq!(
        second["albums"].as_array().unwrap().len(),
        1,
        "only the new one"
    );

    let status = async |path: &str| server.get(path, &ann).await.json()["status"].clone();
    let album_status = async |index: usize| {
        let albums = server.get("/artist/deezer:399/albums", &ann).await.json();
        let ids: Vec<_> = albums.as_array().unwrap().iter().collect();
        let id = format!("deezer:{}", 201 + index);
        ids.iter().find(|album| album["id"] == id).unwrap()["status"].clone()
    };
    assert_eq!(album_status(0).await, 2);
    assert_eq!(album_status(2).await, 1);
    assert_eq!(status("/artist/deezer:399").await, 1);

    // An edit may keep what the request already has.
    let path = format!("/request/{}", second["id"]);
    let edit = async |body: Value| server.call(Method::PUT, &path, &ann, body).await;
    let edited = edit(albums(&["deezer:202", "deezer:203"])).await;
    assert_eq!(
        edited.json()["albums"].as_array().unwrap().len(),
        2,
        "{}",
        edited.body
    );
    assert_eq!(setup.act(&second, "approve").await.status, StatusCode::OK);
    assert_eq!(
        edit(albums(&["deezer:202"])).await.status,
        StatusCode::CONFLICT
    );
    let delete = server.call(Method::DELETE, &path, &ann, Value::Null).await;
    assert_eq!(delete.status, StatusCode::FORBIDDEN, "it is approved");
    assert_eq!(album_status(1).await, 3);

    let all = setup.request(&ann, everything("all")).await;
    assert_eq!(status("/artist/deezer:399").await, 2);
    assert_eq!(again(everything("future")).await, StatusCode::CONFLICT);
    assert_eq!(setup.act(&all, "decline").await.json()["status"], 3);
    assert_eq!(setup.act(&first, "decline").await.status, StatusCode::OK);
    assert_eq!(album_status(0).await, 1, "can be requested again");

    server
        .call(
            Method::DELETE,
            &format!("/user/{ann_id}"),
            &setup.owner,
            Value::Null,
        )
        .await;
    assert_eq!(
        server.get("/request", &setup.owner).await.json()["pageInfo"]["results"],
        0
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM media WHERE status <> 1")
        .fetch_one(&server.state.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn the_same_music_from_two_sources_becomes_one() {
    let setup = Setup::new().await;
    let by_mbid = format!("mbid:{BAND}");
    // No link at first, so the two are not known to be the same.
    setup.fake.lock().no_link = true;
    let body = json!({"artistId": by_mbid, "albumIds": [format!("mbid:{FIRST}")]});
    let one = setup.request(&setup.owner, body).await;
    setup.fake.lock().no_link = false;
    let two = setup
        .request(&setup.owner, albums(&["deezer:201", "deezer:202"]))
        .await;
    setup.work().await;
    let (one, two) = (setup.show(&one).await, setup.show(&two).await);
    assert_eq!(one["fulfillmentState"], "sent", "{one}");
    assert_eq!(two["fulfillmentState"], "sent", "{two}");
    assert_eq!(one["artist"]["id"], two["artist"]["id"]);
    assert_eq!(one["albums"][0]["id"], two["albums"][1]["id"]);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM media")
        .fetch_one(&setup.server.state.db)
        .await
        .unwrap();
    assert_eq!(rows, 3, "one artist and two albums");
    assert_eq!(setup.fake.monitored(), [FIRST, DRILL]);
}

#[tokio::test]
async fn ntfy_settings_stay_private() {
    let setup = Setup::new().await;
    let path = "/settings/notifications/ntfy";
    let view = setup.server.get(path, &setup.owner).await;
    assert!(!view.body.contains("ntfy-token"));
    assert_eq!(view.json()["locked"], json!(["ntfyUrl", "ntfyToken"]));
    let new = json!({"ntfyUrl": "https://ntfy.sh/other", "ntfyToken": ""});
    let answer = setup.server.post(path, &setup.owner, new).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);

    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let save = async |url: &str| {
        let body = json!({"ntfyUrl": url, "ntfyToken": "secret"});
        server.post(path, &owner, body).await
    };
    assert_eq!(
        save("https://ntfy.sh").await.status,
        StatusCode::BAD_REQUEST
    );
    let saved = save("https://ntfy.sh/topic").await;
    assert_eq!(saved.json()["ntfyTokenSet"], true);
    let moved = json!({"ntfyUrl": "https://evil.example.com/topic", "ntfyToken": ""});
    let moved = server.post(path, &owner, moved).await;
    assert_eq!(
        moved.json()["ntfyTokenSet"],
        false,
        "the token stays with its server"
    );
}

#[tokio::test]
async fn mapping_one_of_several_albums_does_not_ask_again() {
    let setup = Setup::new().await;
    let body = albums(&["deezer:203", "deezer:201"]);
    let request = setup.request(&setup.owner, body).await;
    // Two unclear albums
    sqlx::query("UPDATE media SET title = 'Unclear' WHERE deezer_id = 201")
        .execute(&setup.server.state.db)
        .await
        .unwrap();
    setup.work().await;
    let path = format!("/request/{}/mapping", request["id"]);
    let request = setup.show(&request).await;
    for (index, mbid) in [FIRST, THIRD].into_iter().enumerate() {
        let body = json!({"mediaId": request["albums"][index]["id"], "mbid": mbid});
        let answer = setup.server.post(&path, &setup.owner, body).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        setup.work().await;
        let expected = ["needs_mapping", "sent"][index];
        assert_eq!(setup.show(&request).await["fulfillmentState"], expected);
    }
    assert_eq!(setup.fake.lock().pushes.len(), 1);
}
