//! Search, artists, albums and images against recorded provider answers.

use std::{
    collections::BTreeSet,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Instant,
};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use wiremock::matchers::{path_regex, query_param};

use super::*;
use crate::{catalog::Catalog, config::EnvLidarr, settings::Settings};

const RADIOHEAD: &str = "mbid:a74b1b7f-71a5-4011-9441-d0b5e4122711";
const OK_COMPUTER: &str = "mbid:b1392450-e666-3926-a536-22c65f834433";

fn json_file(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(text, "application/json")
}

macro_rules! recorded {
    ($name:literal) => {
        json_file(include_str!(concat!("fixtures/", $name, ".json")))
    };
}

async fn answer(server: &MockServer, at: &str, response: ResponseTemplate) {
    Mock::given(path(at))
        .respond_with(response)
        .mount(server)
        .await;
}

/// All providers on one server, each below its own path.
async fn providers() -> MockServer {
    let server = MockServer::start().await;
    for (at, response) in [
        ("/lidarr/api/v1/search", recorded!("lidarr_search")),
        ("/lidarr/api/v1/artist/lookup", recorded!("lidarr_artist")),
        ("/lidarr/api/v1/album/lookup", recorded!("lidarr_album")),
        ("/deezer/search/artist", recorded!("deezer_artists")),
        ("/deezer/search/album", recorded!("deezer_albums")),
        ("/deezer/artist/399", recorded!("deezer_artist")),
        (
            "/deezer/artist/399/albums",
            recorded!("deezer_artist_albums"),
        ),
        ("/deezer/artist/399/related", recorded!("deezer_related")),
    ] {
        answer(&server, at, response).await;
    }
    Mock::given(path_regex(r"^/deezer/album/\d+/tracks$"))
        .respond_with(recorded!("deezer_tracks"))
        .mount(&server)
        .await;
    Mock::given(path_regex(r"^/deezer/album/\d+$"))
        .respond_with(recorded!("deezer_album"))
        .mount(&server)
        .await;
    for (entity, response) in [
        ("musicArtist", recorded!("itunes_artists")),
        ("album", recorded!("itunes_albums")),
    ] {
        Mock::given(path("/itunes/search"))
            .and(query_param("entity", entity))
            .respond_with(response)
            .mount(&server)
            .await;
    }
    server
}

fn with_lidarr(server: &MockServer) -> EnvSettings {
    EnvSettings {
        lidarr: Some(EnvLidarr {
            url: format!("{}/lidarr", server.uri()).parse().unwrap(),
            api_key: LIDARR_KEY.into(),
        }),
        ..EnvSettings::default()
    }
}

async fn requests_to(server: &MockServer, prefix: &str) -> usize {
    let requests = server.received_requests().await.unwrap();
    let matching = requests.iter().filter(|r| r.url.path().starts_with(prefix));
    matching.count()
}

/// Makes `prefix` answer with an error from now on.
async fn break_provider(server: &MockServer, prefix: &str) {
    Mock::given(path_regex(format!("^{prefix}/")))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn search_asks_lidarr_first_and_only_once() {
    let fake = providers().await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;

    let page = server.get("/search?query=radiohead", &cookie).await.json();
    assert_eq!(page["source"], "lidarr");
    let artist = &page["results"][0];
    assert_eq!(artist["mediaType"], "artist");
    assert_eq!(artist["id"], RADIOHEAD);
    let image = artist["image"].as_str().unwrap();
    assert!(image.starts_with("/imageproxy?url=https%3A%2F%2Fimages.lidarr.audio"));
    assert_eq!(page["results"][1]["mediaType"], "album");
    assert_eq!(page["results"][1]["releaseDate"], Value::Null, "year 0001");
    assert_eq!(page["results"][1]["secondaryTypes"], json!(["live"]));

    let start = Instant::now();
    let again = server.get("/search?query=%20RadioHead%20", &cookie).await;
    assert!(start.elapsed() < Duration::from_millis(50));
    assert_eq!(again.json(), page);
    assert_eq!(requests_to(&fake, "/lidarr").await, 1);
    assert_eq!(requests_to(&fake, "/deezer").await, 0);
}

#[tokio::test]
async fn search_falls_back_to_deezer_and_then_itunes() {
    let fake = providers().await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;

    break_provider(&fake, "/lidarr").await;
    let page = server.get("/search?query=one", &cookie).await.json();
    assert_eq!(page["source"], "deezer");
    assert_eq!(page["totalPages"], 15);
    assert_eq!(page["results"][0]["id"], "deezer:399");
    assert_eq!(page["results"][2]["artist"]["name"], "Radiohead");

    let asked = requests_to(&fake, "/lidarr").await;
    let page = server.get("/search?query=one&page=2", &cookie).await.json();
    assert_eq!(
        page["source"], "deezer",
        "later pages stay with their source"
    );
    assert_eq!(requests_to(&fake, "/lidarr").await, asked);

    // Deezer reports its rate limit with status 200.
    let quota =
        json!({"error": {"type": "Exception", "message": "Quota limit exceeded", "code": 4}});
    Mock::given(path_regex("^/deezer/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(quota))
        .with_priority(1)
        .mount(&fake)
        .await;
    let page = server.get("/search?query=two", &cookie).await.json();
    assert_eq!(page["source"], "apple");
    assert_eq!(page["results"][0]["id"], "apple:657515");

    break_provider(&fake, "/itunes").await;
    let answer = server.get("/search?query=three", &cookie).await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn search_waits_three_seconds_for_lidarr() {
    let fake = providers().await;
    let slow = recorded!("lidarr_search").set_delay(Duration::from_millis(3500));
    Mock::given(path("/lidarr/api/v1/search"))
        .respond_with(slow)
        .with_priority(1)
        .mount(&fake)
        .await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;

    let start = Instant::now();
    let page = server.get("/search?query=radiohead", &cookie).await.json();
    assert_eq!(page["source"], "deezer");
    assert!(start.elapsed() < Duration::from_millis(3400));

    // Lidarr's answer arrives later and is there for the next visitor.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let page = server.get("/search?query=radiohead", &cookie).await.json();
    assert_eq!(page["source"], "lidarr");
}

#[tokio::test]
async fn pages_seen_before_survive_an_outage() {
    let fake = providers().await;
    let (mut server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;
    let pages = [
        "/search?query=radiohead".to_owned(),
        format!("/artist/{RADIOHEAD}"),
        format!("/artist/{RADIOHEAD}/albums"),
        format!("/artist/{RADIOHEAD}/related"),
        format!("/album/{OK_COMPUTER}"),
    ];
    let mut before = Vec::new();
    for page in &pages {
        before.push(server.get(page, &cookie).await.json());
    }

    sqlx::query("UPDATE provider_cache SET fetched_at = fetched_at - 20 * 24 * 60 * 60")
        .execute(&server.state.db)
        .await
        .unwrap();
    drop(fake);
    server.restart().await;
    for (page, before) in pages.iter().zip(before) {
        let answer = server.get(page, &cookie).await;
        assert_eq!(answer.status, StatusCode::OK, "{page}");
        assert_eq!(answer.json(), before, "{page}");
    }
}

#[tokio::test]
async fn old_answers_are_refreshed_in_the_background_and_then_deleted() {
    let fake = providers().await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;
    server.get("/search?query=radiohead", &cookie).await;
    let age = |days: i64| {
        sqlx::query("UPDATE provider_cache SET fetched_at = fetched_at - ? * 86400")
            .bind(days)
            .execute(&server.state.db)
    };
    let count = || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM provider_cache")
            .fetch_one(&server.state.db)
    };

    age(1).await.unwrap();
    server.get("/search?query=radiohead", &cookie).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(requests_to(&fake, "/lidarr").await, 2);

    server.state.catalog.clean_up().await.unwrap();
    assert_eq!(count().await.unwrap(), 1);
    age(31).await.unwrap();
    server.state.catalog.clean_up().await.unwrap();
    assert_eq!(count().await.unwrap(), 0);
}

#[tokio::test]
async fn artist_page_joins_lidarr_and_deezer_by_link() {
    let fake = providers().await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;

    let artist = server
        .get(&format!("/artist/{RADIOHEAD}"), &cookie)
        .await
        .json();
    assert_eq!(artist["name"], "Radiohead");
    assert_eq!(artist["source"], "lidarr");
    assert_eq!(artist["deezerId"], 399);
    assert!(artist["backdrop"].is_string());
    let albums = server
        .get(&format!("/artist/{RADIOHEAD}/albums"), &cookie)
        .await
        .json();
    assert_eq!(albums[0]["releaseDate"], "2025-08-13", "newest first");
    assert_eq!(albums[0]["artist"]["name"], "Radiohead");
    let related = server
        .get(&format!("/artist/{RADIOHEAD}/related"), &cookie)
        .await
        .json();
    assert_eq!(related[0]["name"], "Jeff Buckley");
}

#[tokio::test]
async fn lidarr_albums_get_their_tracks_from_deezer() {
    let fake = providers().await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;
    let album = server
        .get(&format!("/album/{OK_COMPUTER}"), &cookie)
        .await
        .json();
    assert_eq!(album["title"], "OK Computer");
    assert_eq!(album["source"], "lidarr");
    assert_eq!(album["trackCount"], 12);
    assert_eq!(album["tracksSource"], "deezer");
    assert_eq!(album["tracks"][0]["title"], "15 Step");
    // The one with the same title, not the 2017 reissue
    assert_eq!(requests_to(&fake, "/deezer/album/14879699/tracks").await, 1);

    let album = server.get("/album/deezer:14880659", &cookie).await.json();
    assert_eq!(album["tracksSource"], Value::Null);
    assert_eq!(album["genres"], json!(["Alternative"]));
    assert_eq!(album["label"], "XL Recordings");

    // Without Deezer the album still shows, only without tracks.
    let (server, cookie) = Server::ready(with_lidarr(&fake)).await;
    let album = server.get(&format!("/album/{OK_COMPUTER}"), &cookie).await;
    assert_eq!(album.status, StatusCode::OK);
    assert_eq!(album.json()["tracks"], json!([]));
}

#[tokio::test]
async fn unknown_music_is_not_found() {
    let fake = MockServer::start().await;
    let missing = json!({"error": {"type": "DataException", "message": "no data", "code": 800}});
    answer(
        &fake,
        "/deezer/artist/1",
        ResponseTemplate::new(200).set_body_json(missing),
    )
    .await;
    answer(&fake, "/lidarr/api/v1/artist/lookup", json_file("[]")).await;
    let (server, cookie) = Server::start_with(with_lidarr(&fake), &fake.uri())
        .await
        .set_up()
        .await;
    for page in [
        "/artist/deezer:1".to_owned(),
        format!("/artist/{RADIOHEAD}"),
        "/artist/399".to_owned(),
        "/album/spotify:1".to_owned(),
    ] {
        let answer = server.get(&page, &cookie).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{page}");
    }
    for query in ["/search", "/search?query=%20"] {
        let answer = server.get(query, &cookie).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn lastfm_fills_in_the_biography_and_its_key_stays_secret() {
    const KEY: &str = "lastfm-secret-key";
    let fake = providers().await;
    let about = json!({"artist": {
        "bio": {"content": "Formed in 1985. <a href=\"https://www.last.fm/music/x\">Read more</a>."},
        "tags": {"tag": [{"name": "alternative"}, {"name": "rock"}]},
    }});
    Mock::given(path("/lastfm/"))
        .and(query_param("api_key", KEY))
        .and(query_param("artist", "Radiohead"))
        .respond_with(ResponseTemplate::new(200).set_body_json(about))
        .mount(&fake)
        .await;
    let (server, cookie) = Server::start_with(EnvSettings::default(), &fake.uri())
        .await
        .set_up()
        .await;

    let artist = server.get("/artist/deezer:399", &cookie).await.json();
    assert_eq!(artist["overview"], "");
    let saved = server
        .post("/settings/metadata", &cookie, json!({"lastfmApiKey": KEY}))
        .await;
    assert_eq!(saved.json(), json!({"lastfmApiKeySet": true, "locked": []}));
    let artist = server.get("/artist/deezer:399", &cookie).await.json();
    assert_eq!(artist["overview"], "Formed in 1985.");
    assert_eq!(artist["overviewSource"], "lastfm");
    assert_eq!(artist["genres"], json!(["alternative", "rock"]));

    let env = EnvSettings {
        lastfm_api_key: Some(KEY.into()),
        ..EnvSettings::default()
    };
    let (server, cookie) = Server::ready(env).await;
    let view = server.get("/settings/metadata", &cookie).await;
    assert_eq!(view.json()["locked"], json!(["lastfmApiKey"]));
    assert!(!view.body.contains(KEY));
    let change = json!({"lastfmApiKey": "other"});
    let answer = server.post("/settings/metadata", &cookie, change).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn music_and_images_need_a_sign_in() {
    let (server, cookie) = Server::ready(EnvSettings::default()).await;
    for page in ["/search?query=x", "/artist/deezer:1", "/album/deezer:1"] {
        assert_eq!(server.get(page, "").await.status, StatusCode::FORBIDDEN);
    }

    let image = |url: &str, cookie: &str| {
        let request = Request::get(format!("/imageproxy?url={url}"))
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        server.send(request)
    };
    let cover = "https://cdn-images.dzcdn.net/images/cover/x/500x500.jpg";
    assert_eq!(image(cover, "").await.status, StatusCode::FORBIDDEN);
    for url in ["http://127.0.0.1:8686/", "https://example.com/a.jpg", "x"] {
        assert_eq!(image(url, &cookie).await.status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn cached_images_are_served_and_cleaned_up() {
    use sha2::{Digest, Sha256};
    let (server, cookie) = Server::ready(EnvSettings::default()).await;
    let url = "https://cdn-images.dzcdn.net/images/cover/x/500x500.jpg";
    let dir = &server.state.image_dir;
    std::fs::create_dir_all(dir).unwrap();
    let file = dir.join(hex::encode(Sha256::digest(url)));
    // ASCII after the signature, because the test helper reads text.
    std::fs::write(&file, b"GIF89a").unwrap();

    let request = Request::get(format!("/imageproxy?url={url}"))
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();
    let response = app(server.state.clone()).oneshot(request).await.unwrap();
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/gif");
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );

    crate::images::clean_up(dir).unwrap();
    assert!(file.exists());
    let month_ago = SystemTime::now() - Duration::from_secs(31 * 24 * 60 * 60);
    let handle = std::fs::File::options().write(true).open(&file).unwrap();
    handle.set_modified(month_ago).unwrap();
    crate::images::clean_up(dir).unwrap();
    assert!(!file.exists());
}

/// Sends every host name to the fake server and writes the names down.
struct Recorder {
    to: SocketAddr,
    hosts: Arc<Mutex<BTreeSet<String>>>,
}

impl Resolve for Recorder {
    fn resolve(&self, name: Name) -> Resolving {
        self.hosts.lock().unwrap().insert(name.as_str().to_owned());
        let addresses: Addrs = Box::new(std::iter::once(self.to));
        Box::pin(async { Ok(addresses) })
    }
}

#[tokio::test]
async fn browsing_never_contacts_musicbrainz() {
    let fake = providers().await;
    let hosts = Arc::<Mutex<BTreeSet<String>>>::default();
    let recorder = Recorder {
        to: *fake.address(),
        hosts: Arc::clone(&hosts),
    };
    let http = reqwest::Client::builder()
        .dns_resolver(Arc::new(recorder))
        .build()
        .unwrap();
    let port = fake.address().port();
    let url = |at: &str| format!("http://{at}").parse().unwrap();
    let env = EnvSettings {
        lidarr: Some(EnvLidarr {
            url: url(&format!("lidarr.test:{port}/lidarr")),
            api_key: LIDARR_KEY.into(),
        }),
        lastfm_api_key: Some("key".into()),
        ..EnvSettings::default()
    };
    let server = Server::start(EnvSettings::default()).await;
    let db = server.state.db.clone();
    let settings = Arc::new(Settings::load(db.clone(), env).await.unwrap());
    let catalog = Catalog::new(
        db,
        http,
        settings,
        Providers {
            deezer: url(&format!("api.deezer.com:{port}/deezer/")),
            itunes: url(&format!("itunes.apple.com:{port}/itunes/")),
            lastfm: url(&format!("ws.audioscrobbler.com:{port}/lastfm/")),
            wikidata: url(&format!("query.wikidata.org:{port}/wikidata/")),
        },
    );

    for id in [RADIOHEAD, "deezer:399"] {
        let id = id.parse().unwrap();
        catalog.artist(&id).await.unwrap();
        catalog.artist_albums(&id).await.unwrap();
        catalog.related(&id).await.unwrap();
    }
    for id in [OK_COMPUTER, "deezer:14880659"] {
        catalog.album(&id.parse().unwrap()).await.unwrap();
    }
    catalog.search("radiohead", 1).await.unwrap();
    catalog.search("radiohead", 2).await.unwrap();
    break_provider(&fake, "/lidarr").await;
    break_provider(&fake, "/deezer").await;
    catalog.search("other", 1).await.unwrap();

    let hosts: Vec<_> = hosts.lock().unwrap().iter().cloned().collect();
    assert_eq!(
        hosts,
        [
            "api.deezer.com",
            "itunes.apple.com",
            "lidarr.test",
            "ws.audioscrobbler.com"
        ]
    );
}
