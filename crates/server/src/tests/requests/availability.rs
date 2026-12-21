//! What Lidarr's library says about music: availability, completed requests,
//! the webhook, the scheduler's jobs and download progress.

use std::time::Duration;

use super::*;
use crate::{schedule, sync};

async fn run(setup: &Setup, job: &str) -> anyhow::Result<()> {
    schedule::execute(&setup.server.state, job, true).await
}

async fn scan(setup: &Setup) {
    run(setup, "lidarr-scan").await.unwrap();
}

fn files(setup: &Setup, mbid: &str, count: i64) {
    for album in &mut setup.fake.lock().albums {
        if album.mbid == mbid {
            album.files = count;
        }
    }
}

/// A library that was there before anybody requested anything.
fn seed(setup: &Setup) {
    let mut library = setup.fake.lock();
    library.artist = Some(json!({"addOptions": {"monitor": "none"}}));
    library.artist_monitored = true;
    for (id, mbid, count) in [(71, FIRST, 10), (73, THIRD, 0)] {
        library.albums.push(Album {
            id,
            mbid: mbid.into(),
            monitored: true,
            files: count,
            total: 10,
        });
    }
}

/// An album of the artist's Deezer page, as the page sees it.
async fn album(setup: &Setup, cookie: &str, deezer: u32) -> Value {
    let albums = setup.server.get("/artist/deezer:399/albums", cookie).await;
    let id = format!("deezer:{deezer}");
    let albums = albums.json();
    let found = albums.as_array().unwrap().iter().find(|a| a["id"] == id);
    found.unwrap().clone()
}

async fn artist(setup: &Setup) -> Value {
    setup
        .server
        .get("/artist/deezer:399", &setup.owner)
        .await
        .json()
}

async fn token(setup: &Setup) -> String {
    setup.server.state.settings.webhook_token().await
}

async fn wait_for(setup: &Setup, request: &Value, status: i64) {
    for _ in 0..40 {
        if setup.show(request).await["status"] == status {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "the request never got status {status}: {}",
        setup.show(request).await
    );
}

#[tokio::test]
async fn an_import_webhook_makes_the_album_available_and_completes_the_request() {
    let setup = Setup::new().await;
    let request = setup.request(&setup.owner, albums(&["deezer:201"])).await;
    setup.work().await;
    assert_eq!(setup.show(&request).await["status"], 2);
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 3);

    files(&setup, FIRST, 10);
    let path = format!("/webhook/lidarr?token={}", token(&setup).await);
    let payload = json!({
        "eventType": "Download", "artist": {"id": 7, "name": "The Band"},
        "album": {"id": 71}, "isUpgrade": false, "someNewField": [1, 2],
    });
    let answer = setup.server.post(&path, "", payload).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    wait_for(&setup, &request, 5).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 5);
    let shown = setup.show(&request).await;
    assert_eq!(shown["albums"][0]["status"], 5);

    let hook = setup
        .server
        .get("/settings/lidarr/webhook", &setup.owner)
        .await;
    assert!(hook.json()["lastReceivedAt"].is_string(), "{}", hook.body);
}

#[tokio::test]
async fn saving_a_lidarr_server_scans_its_library_at_once() {
    let setup = Setup::new().await;
    let owner = &setup.owner;
    // Wait for the scan that the first server started: the library is empty then.
    for _ in 0..40 {
        let jobs = setup.server.get("/settings/jobs", owner).await.json();
        let scan = jobs
            .as_array()
            .unwrap()
            .iter()
            .find(|job| job["id"] == "lidarr-scan");
        if scan.is_some_and(|job| job["lastExecutionTime"].is_string()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    seed(&setup);
    assert_eq!(album(&setup, owner, 201).await["status"], 1);
    // An admin sets a server up after the first start
    let address = setup._http.address();
    let second = json!({
        "name": "Second", "hostname": "127.0.0.1", "port": address.port(), "baseUrl": "/lidarr",
        "apiKey": LIDARR_KEY, "useSsl": false, "isDefault": false,
        "activeProfileId": 1, "activeMetadataProfileId": 1, "activeDirectory": "/music",
    });
    let saved = setup.server.post("/settings/lidarr", owner, second).await;
    assert!(saved.status.is_success(), "{}", saved.body);
    for _ in 0..40 {
        if album(&setup, owner, 201).await["status"] == 5 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the library was not scanned");
}

#[tokio::test]
async fn polling_catches_what_a_missed_webhook_would_have_said() {
    let setup = Setup::new().await;
    let request = setup.request(&setup.owner, albums(&["deezer:201"])).await;
    setup.work().await;
    // The first look only remembers the time.
    run(&setup, "lidarr-recent-sync").await.unwrap();
    files(&setup, FIRST, 10);
    setup.fake.lock().history = vec![json!({"artistId": 7, "albumId": 71, "date": "2026-01-01"})];
    run(&setup, "lidarr-recent-sync").await.unwrap();
    assert_eq!(setup.show(&request).await["status"], 5);
}

#[tokio::test]
async fn webhooks_need_the_token_and_survive_nonsense() {
    let setup = Setup::new().await;
    let good = token(&setup).await;
    let post = async |path: &str, body: Value| setup.server.post(path, "", body).await;
    let test = json!({"eventType": "Test"});
    assert_eq!(
        post("/webhook/lidarr", test.clone()).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post("/webhook/lidarr?token=", test.clone()).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post("/webhook/lidarr?token=wrong", test.clone())
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let path = format!("/webhook/lidarr?token={good}");
    assert_eq!(post(&path, test).await.status, StatusCode::OK);
    for odd in [
        json!({}),
        json!([]),
        json!({"eventType": 5, "artist": "x"}),
        json!({"eventType": "Grab", "artist": {"id": "seven"}}),
        json!({"eventType": "Unheard Of", "artist": {"id": 999999}}),
    ] {
        assert_eq!(post(&path, odd).await.status, StatusCode::OK);
    }
    let raw = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1{path}"))
        .body(Body::from("{not json"))
        .unwrap();
    assert_eq!(setup.server.send(raw).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        setup.server.get("/healthz", "").await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn deleting_in_lidarr_marks_the_album_deleted_and_allows_a_new_request() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 5);
    assert_eq!(
        artist(&setup).await["status"],
        4,
        "one of two albums has files"
    );

    // The album goes away in Lidarr
    setup.fake.lock().albums.retain(|album| album.mbid != FIRST);
    scan(&setup).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 7);
    let answer = setup
        .server
        .post("/request", &setup.owner, albums(&["deezer:201"]))
        .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.body);
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 3);
}

#[tokio::test]
async fn files_that_disappear_mark_the_album_deleted() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    files(&setup, FIRST, 0);
    scan(&setup).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 7);
}

#[tokio::test]
async fn a_lidarr_that_fails_or_lists_nothing_deletes_nothing() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    setup.fake.lock().down = true;
    assert!(run(&setup, "lidarr-scan").await.is_err());
    setup.fake.lock().down = false;
    setup.fake.lock().empty = true;
    scan(&setup).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 5);
    assert_eq!(artist(&setup).await["status"], 4);
    // Asking about one artist is as careful
    let path = format!("/webhook/lidarr?token={}", token(&setup).await);
    let hook = json!({"eventType": "ArtistDelete", "artist": {"id": 7}});
    setup.server.post(&path, "", hook).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 5);
}

#[tokio::test]
async fn library_music_nobody_requested_shows_as_available_and_cannot_be_requested() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    let first = album(&setup, &setup.owner, 201).await;
    assert_eq!(first["status"], 5, "{first}");
    assert_eq!(album(&setup, &setup.owner, 203).await["status"], 1);
    let answer = setup
        .server
        .post("/request", &setup.owner, albums(&["deezer:201"]))
        .await;
    assert_eq!(answer.status, StatusCode::CONFLICT, "{}", answer.body);
    // Other albums of the artist can be requested
    let other = setup
        .server
        .post(
            "/request",
            &setup.owner,
            albums(&["deezer:201", "deezer:203"]),
        )
        .await;
    assert_eq!(other.status, StatusCode::CREATED, "{}", other.body);
    assert_eq!(other.json()["albums"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn some_files_make_an_album_partially_available_and_do_not_complete() {
    let setup = Setup::new().await;
    let request = setup.request(&setup.owner, albums(&["deezer:201"])).await;
    setup.work().await;
    files(&setup, FIRST, 4);
    scan(&setup).await;
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 4);
    assert_eq!(setup.show(&request).await["status"], 2);
    files(&setup, FIRST, 10);
    scan(&setup).await;
    assert_eq!(setup.show(&request).await["status"], 5);
    // Nothing is reopened when the files go
    files(&setup, FIRST, 0);
    scan(&setup).await;
    assert_eq!(setup.show(&request).await["status"], 5);
    assert_eq!(album(&setup, &setup.owner, 201).await["status"], 7);
}

#[tokio::test]
async fn an_artist_request_completes_with_the_artist_but_future_stays_open() {
    let setup = Setup::new().await;
    let future = setup.request(&setup.owner, everything("future")).await;
    setup.work().await;
    let all = setup.request(&setup.owner, everything("all")).await;
    setup.work().await;
    files(&setup, FIRST, 10);
    scan(&setup).await;
    assert_eq!(artist(&setup).await["status"], 4);
    assert_eq!(setup.show(&all).await["status"], 2);
    files(&setup, THIRD, 10);
    scan(&setup).await;
    assert_eq!(artist(&setup).await["status"], 5);
    assert_eq!(setup.show(&all).await["status"], 5);
    assert_eq!(setup.show(&future).await["status"], 2);
    let done = setup
        .server
        .get("/request?filter=completed", &setup.owner)
        .await;
    assert_eq!(done.json()["pageInfo"]["results"], 1);
}

#[tokio::test]
async fn settings_pages_are_for_admins_and_hide_the_token() {
    let setup = Setup::new().await;
    let (_, ann) = setup.server.user(&setup.owner, "ann", REQUEST).await;
    let token = token(&setup).await;
    let server = &setup.server;
    for path in [
        "/settings/jobs",
        "/settings/cache",
        "/settings/lidarr/webhook",
    ] {
        assert_eq!(
            server.get(path, &ann).await.status,
            StatusCode::FORBIDDEN,
            "{path}"
        );
        assert_eq!(
            server.get(path, "").await.status,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    for path in [
        "/settings/jobs/lidarr-scan/run",
        "/settings/cache/images/flush",
    ] {
        assert_eq!(
            server.post(path, &ann, json!({})).await.status,
            StatusCode::FORBIDDEN
        );
    }
    let hook = server
        .get("/settings/lidarr/webhook", &setup.owner)
        .await
        .json();
    assert_eq!(
        hook["path"],
        format!("/api/v1/webhook/lidarr?token={token}")
    );
    assert_eq!(hook["lastReceivedAt"], Value::Null);
    for path in [
        "/auth/me",
        "/request",
        "/artist/deezer:399",
        "/settings/public",
        "/service/lidarr",
    ] {
        let answer = server.get(path, &ann).await;
        assert!(!answer.body.contains(&token), "{path}");
    }

    let jobs = server.get("/settings/jobs", &setup.owner).await.json();
    let ids: Vec<_> = jobs
        .as_array()
        .unwrap()
        .iter()
        .map(|job| job["id"].clone())
        .collect();
    for id in [
        "lidarr-scan",
        "lidarr-recent-sync",
        "download-sync",
        "availability-sync",
        "cache-clean-up",
    ] {
        assert!(ids.contains(&json!(id)), "{id}");
    }
    let job = &jobs[0];
    assert!(job["nextExecutionTime"].is_string() || job["running"] == true);
    assert!(job["interval"].is_string() && job["schedule"].is_string());
    let missing = server
        .post("/settings/jobs/nope/run", &setup.owner, json!({}))
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    let ran = server
        .post("/settings/jobs/cache-clean-up/run", &setup.owner, json!({}))
        .await;
    assert_eq!(ran.json()["id"], "cache-clean-up");
}

#[tokio::test]
async fn caches_can_be_listed_and_flushed() {
    let setup = Setup::new().await;
    setup.server.get("/artist/deezer:399", &setup.owner).await;
    let cache = setup
        .server
        .get("/settings/cache", &setup.owner)
        .await
        .json();
    let entries = |cache: &Value| -> i64 {
        let all = cache["providers"].as_array().unwrap().iter();
        all.map(|provider| provider["entries"].as_i64().unwrap())
            .sum()
    };
    assert!(entries(&cache) > 0, "{cache}");
    assert_eq!(cache["images"]["files"], 0);
    for provider in cache["providers"].as_array().unwrap() {
        let path = format!("/settings/cache/{}/flush", provider["id"].as_str().unwrap());
        let answer = setup.server.post(&path, &setup.owner, json!({})).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT);
    }
    let flushed = setup
        .server
        .post("/settings/cache/images/flush", &setup.owner, json!({}))
        .await;
    assert_eq!(flushed.status, StatusCode::NO_CONTENT);
    let cache = setup
        .server
        .get("/settings/cache", &setup.owner)
        .await
        .json();
    assert_eq!(entries(&cache), 0);
    let unknown = setup
        .server
        .post("/settings/cache/nope/flush", &setup.owner, json!({}))
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_queue_shows_progress_and_only_managers_see_why_it_stalls() {
    let setup = Setup::new().await;
    let (_, ann) = setup.server.user(&setup.owner, "ann", REQUEST).await;
    setup.request(&setup.owner, albums(&["deezer:201"])).await;
    setup.work().await;
    assert_eq!(
        album(&setup, &setup.owner, 201).await["download"],
        Value::Null
    );

    setup.fake.lock().queue = vec![json!({
        "artistId": 7, "albumId": 71, "size": 1000.0, "sizeleft": 250.0,
        "timeleft": "00:12:34", "status": "downloading",
        "trackedDownloadStatus": "ok", "trackedDownloadState": "downloading",
    })];
    run(&setup, "download-sync").await.unwrap();
    let download = album(&setup, &ann, 201).await["download"].clone();
    assert_eq!(download["progress"], 0.75, "{download}");
    assert_eq!(download["state"], "downloading");
    assert_eq!(download["timeLeft"], "12m");
    assert_eq!(artist(&setup).await["download"]["state"], "downloading");

    setup.fake.lock().queue = vec![json!({
        "artistId": 7, "albumId": 71, "size": 1000.0, "sizeleft": 0.0,
        "status": "completed", "trackedDownloadStatus": "warning",
        "trackedDownloadState": "importBlocked", "errorMessage": "No files found",
    })];
    run(&setup, "download-sync").await.unwrap();
    let admin = album(&setup, &setup.owner, 201).await["download"].clone();
    assert_eq!(admin["state"], "warning");
    assert_eq!(admin["message"], "No files found");
    let user = album(&setup, &ann, 201).await["download"].clone();
    assert_eq!(user["state"], "warning");
    assert_eq!(user["message"], Value::Null);

    let request = setup.server.get("/request", &setup.owner).await.json();
    assert_eq!(
        request["results"][0]["albums"][0]["download"]["state"],
        "warning"
    );
    setup.fake.lock().queue = vec![];
    run(&setup, "download-sync").await.unwrap();
    assert_eq!(
        album(&setup, &setup.owner, 201).await["download"],
        Value::Null
    );
}

#[tokio::test]
async fn an_available_artist_does_not_complete_a_new_request_at_once() {
    let setup = Setup::new().await;
    seed(&setup);
    setup.fake.lock().albums[1].monitored = false;
    scan(&setup).await;
    assert_eq!(artist(&setup).await["status"], 5);
    let all = setup.request(&setup.owner, everything("all")).await;
    setup.work().await;
    // Something else happened, and Lidarr was not asked about this artist yet
    let nothing = sync::Changes::default();
    sync::finish(&setup.server.state, &nothing).await.unwrap();
    assert_eq!(setup.show(&all).await["status"], 2);
    files(&setup, THIRD, 10);
    scan(&setup).await;
    assert_eq!(setup.show(&all).await["status"], 5);
}

#[tokio::test]
async fn a_scan_does_not_decide_a_match_that_waits_for_a_person() {
    let setup = Setup::new().await;
    setup.fake.lock().no_link = true;
    let request = setup.request(&setup.owner, everything("future")).await;
    setup.work().await;
    seed(&setup);
    scan(&setup).await;
    assert_eq!(setup.show(&request).await["artist"]["needsMapping"], true);
}
