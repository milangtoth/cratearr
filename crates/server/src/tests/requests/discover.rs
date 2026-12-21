//! "Recently added": when an album became available, with the fake Lidarr.

use super::*;
use crate::{auth::now, schedule, sync::iso};

async fn scan(setup: &Setup) {
    schedule::execute(&setup.server.state, "lidarr-scan", true)
        .await
        .unwrap();
}

/// A library that was there before anybody requested anything: two albums with
/// files, one without. Lidarr imported the first at the date in its history.
fn seed(setup: &Setup) {
    let mut library = setup.fake.lock();
    library.artist = Some(json!({"addOptions": {"monitor": "none"}}));
    library.artist_monitored = true;
    for (id, mbid, files) in [(71, FIRST, 10), (72, DRILL, 10), (73, THIRD, 0)] {
        let total = 10;
        let monitored = true;
        let mbid = mbid.into();
        library.albums.push(Album {
            id,
            mbid,
            monitored,
            files,
            total,
        });
    }
    let import = |date: &str| json!({"artistId": 7, "albumId": 71, "date": date});
    library.history = vec![
        import("2019-01-01T00:00:00Z"),
        import("2021-03-04T05:06:07.123456Z"),
    ];
}

fn files(setup: &Setup, mbid: &str, count: i64) {
    for album in &mut setup.fake.lock().albums {
        if album.mbid == mbid {
            album.files = count;
        }
    }
}

async fn recent(setup: &Setup) -> Value {
    let answer = setup
        .server
        .get("/discover/albums/recent", &setup.owner)
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    answer.json()
}

fn titles(page: &Value) -> Vec<String> {
    let results = page["results"].as_array().unwrap();
    results
        .iter()
        .map(|a| a["title"].as_str().unwrap().to_owned())
        .collect()
}

async fn stamp(setup: &Setup, mbid: &str) -> Option<String> {
    sqlx::query_scalar("SELECT available_at FROM media WHERE mbid = ?")
        .bind(mbid)
        .fetch_one(&setup.server.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_first_scan_of_a_library_uses_the_dates_lidarr_knows() {
    let setup = Setup::new().await;
    seed(&setup);
    let before = iso(now());
    scan(&setup).await;

    assert_eq!(
        stamp(&setup, FIRST).await.as_deref(),
        Some("2021-03-04T05:06:07Z")
    );
    // Lidarr has no import for this one: the day it got to know the album
    assert_eq!(
        stamp(&setup, DRILL).await.as_deref(),
        Some("2020-05-05T10:00:00Z")
    );
    assert_eq!(
        stamp(&setup, THIRD).await,
        None,
        "no files, nothing to date"
    );
    let page = recent(&setup).await;
    assert_eq!(titles(&page), ["First", "Drill"]);
    assert_eq!(
        (
            page["page"].clone(),
            page["totalPages"].clone(),
            page["totalResults"].clone()
        ),
        (json!(1), json!(1), json!(2))
    );
    let first = &page["results"][0];
    assert_eq!(first["id"], format!("mbid:{FIRST}"));
    assert_eq!(first["mediaType"], "album");
    assert_eq!(
        first["artist"],
        json!({"id": format!("mbid:{BAND}"), "name": "The Band"})
    );
    assert_eq!(first["releaseDate"], "1997-05-21");
    assert_eq!(first["albumType"], "album");
    assert_eq!(first["status"], 5);
    let image = first["image"].as_str().unwrap();
    assert!(
        image.starts_with("/imageproxy?url=https%3A%2F%2Fimages.lidarr.audio"),
        "{image}"
    );
    assert!(image.ends_with("71.jpg"), "{image}");
    // Nothing of the library is new
    let newest: Option<String> = sqlx::query_scalar("SELECT max(available_at) FROM media")
        .fetch_one(&setup.server.state.db)
        .await
        .unwrap();
    assert!(newest.unwrap() < before);

    // Scanning again changes nothing
    scan(&setup).await;
    assert_eq!(
        stamp(&setup, FIRST).await.as_deref(),
        Some("2021-03-04T05:06:07Z")
    );
}

#[tokio::test]
async fn albums_that_arrive_later_are_new_and_those_that_come_back_are_new_again() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    let before = iso(now());

    // An import after the first scan
    files(&setup, THIRD, 10);
    scan(&setup).await;
    assert!(stamp(&setup, THIRD).await.unwrap() >= before);
    assert_eq!(titles(&recent(&setup).await), ["Third", "First", "Drill"]);

    // Deleted in Lidarr: gone from the list
    files(&setup, FIRST, 0);
    scan(&setup).await;
    let gone = setup
        .server
        .get(
            "/artist/mbid:aaaaaaaa-0000-4000-8000-000000000001/albums",
            &setup.owner,
        )
        .await;
    assert_eq!(gone.status, StatusCode::OK);
    assert_eq!(titles(&recent(&setup).await), ["Third", "Drill"]);

    // And back: new again, not as old as it was
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let back = iso(now());
    files(&setup, FIRST, 10);
    scan(&setup).await;
    assert!(stamp(&setup, FIRST).await.unwrap() >= back);
    assert_eq!(titles(&recent(&setup).await), ["First", "Third", "Drill"]);
}

#[tokio::test]
async fn a_library_from_before_this_version_is_dated_by_the_next_scan() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    // What 0.5.0 left: available albums without a date, and a scan done before
    sqlx::query("UPDATE media SET available_at = NULL")
        .execute(&setup.server.state.db)
        .await
        .unwrap();
    assert_eq!(recent(&setup).await["results"], json!([]));
    let before = iso(now());
    scan(&setup).await;
    assert_eq!(
        stamp(&setup, FIRST).await.as_deref(),
        Some("2021-03-04T05:06:07Z")
    );
    assert_eq!(titles(&recent(&setup).await), ["First", "Drill"]);
    let newest: Option<String> = sqlx::query_scalar("SELECT max(available_at) FROM media")
        .fetch_one(&setup.server.state.db)
        .await
        .unwrap();
    assert!(newest.unwrap() < before);
}

#[tokio::test]
async fn a_download_through_the_webhook_is_new_at_once() {
    let setup = Setup::new().await;
    seed(&setup);
    scan(&setup).await;
    let before = iso(now());
    files(&setup, THIRD, 10);
    let token = setup.server.state.settings.webhook_token().await;
    let payload = json!({"eventType": "Download", "artist": {"id": 7, "name": "The Band"}, "album": {"id": 73}});
    let answer = setup
        .server
        .post(&format!("/webhook/lidarr?token={token}"), "", payload)
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    for _ in 0..40 {
        if stamp(&setup, THIRD).await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let got = stamp(&setup, THIRD).await.unwrap();
    assert!(got >= before, "{got} {before}");
    assert_eq!(titles(&recent(&setup).await)[0], "Third");
}

#[tokio::test]
async fn polling_before_the_first_scan_does_not_make_the_library_new() {
    let setup = Setup::new().await;
    seed(&setup);
    // The polling job creates the cursor row first
    schedule::execute(&setup.server.state, "lidarr-recent-sync", true)
        .await
        .unwrap();
    let before = iso(now());
    scan(&setup).await;
    let newest: Option<String> = sqlx::query_scalar("SELECT max(available_at) FROM media")
        .fetch_one(&setup.server.state.db)
        .await
        .unwrap();
    assert!(newest.unwrap() < before);
    assert_eq!(titles(&recent(&setup).await), ["First", "Drill"]);
}
