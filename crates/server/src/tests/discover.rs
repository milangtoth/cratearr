//! The Discover page: charts, new releases, genres, Last.fm and the sliders,
//! against recorded provider answers. Nothing here reaches the internet.

use std::time::Instant;

use wiremock::{
    Request as Received,
    matchers::{header, path_regex, query_param},
};

use super::*;
use crate::{auth::now, schedule, sync::iso};

/// "Top Netherlands" and "Top Worldwide"
const NL: &str = "/deezer/playlist/1266971851/tracks";
const WORLDWIDE: &str = "/deezer/playlist/3155776842/tracks";
const KEY: &str = "lastfm-secret-key";

macro_rules! recorded {
    ($name:literal) => {
        ResponseTemplate::new(200).set_body_raw(
            include_str!(concat!("fixtures/", $name, ".json")),
            "application/json",
        )
    };
}

fn artist(id: u64, name: &str, picture: &str) -> Value {
    json!({"id": id, "name": name, "picture_big": picture})
}

const GOOD_PICTURE: &str =
    "https://cdn-images.dzcdn.net/images/artist/aa/500x500-000000-80-0-0.jpg";
/// Deezer sends an address without the id of a picture when it has none.
const NO_PICTURE: &str = "https://cdn-images.dzcdn.net/images/artist//500x500-000000-80-0-0.jpg";

fn track(artist: Value, album: Value) -> Value {
    json!({"id": 1, "title": "Song", "artist": artist, "album": album})
}

fn album(id: u64, title: &str) -> Value {
    let cover = "https://cdn-images.dzcdn.net/images/cover/bb/500x500-000000-80-0-0.jpg";
    let none = "https://cdn-images.dzcdn.net/images/cover//500x500-000000-80-0-0.jpg";
    json!({"id": id, "title": title, "cover_big": if id == 7 { none } else { cover }})
}

/// A chart with what Deezer gets wrong now and then.
fn odd_chart() -> Value {
    let nothing = json!({"id": 5});
    let tracks = [
        track(artist(10, "Alpha", GOOD_PICTURE), album(1, "One")),
        // The same album and artist again
        track(artist(10, "Alpha", GOOD_PICTURE), album(1, "One")),
        track(artist(11, "Beta", GOOD_PICTURE), album(2, "Two")),
        // Compilations are credited to this artist: the album stays, the artist does not
        track(
            artist(5080, "Various Artists", GOOD_PICTURE),
            album(3, "Hits"),
        ),
        // No name, no title, no artist at all
        track(json!({"id": 12}), album(4, "Nameless")),
        track(artist(13, "Gamma", GOOD_PICTURE), nothing),
        track(Value::Null, album(6, "Orphan")),
        track(artist(14, "Delta", NO_PICTURE), album(7, "Seven")),
    ];
    json!({"total": tracks.len(), "data": tracks})
}

/// A chart answer for any other country.
fn other_chart() -> Value {
    json!({"total": 1, "data": [track(artist(20, "Other", GOOD_PICTURE), album(900, "Else"))]})
}

/// An entry of Apple's top list, as the real feed shapes it.
fn entry(id: u64, name: &str, artist: &str, artist_id: Option<u64>, date: Option<String>) -> Value {
    let page = artist_id
        .map(|id| json!({"href": format!("https://music.apple.com/nl/artist/x/{id}?uo=2")}));
    let mut entry = json!({
        "im:name": {"label": name},
        "im:image": [
            {"label": "https://is1-ssl.mzstatic.com/image/thumb/Music/a/55x55bb.png"},
            {"label": "https://is1-ssl.mzstatic.com/image/thumb/Music/a/170x170bb.png"},
        ],
        "id": {"label": "https://music.apple.com/x", "attributes": {"im:id": id.to_string()}},
        "im:artist": {"label": artist, "attributes": page},
    });
    if let Some(date) = date {
        entry["im:releaseDate"] = json!({"label": format!("{date}T00:00:00-07:00")});
    }
    entry
}

/// The date `days` days from now, as Apple writes it.
fn day(days: i64) -> Option<String> {
    Some(iso(now() + days * 86_400)[..10].to_owned())
}

/// What Apple lists: new music, old music, music that is not out yet, and
/// entries that are not what they should be.
fn apple_top() -> Value {
    let raye = || {
        entry(
            6_844_822_230,
            "THIS SYMPHONY MAY CONTAIN HOPE.",
            "RAYE",
            Some(261_686),
            day(-10),
        )
    };
    let entries = vec![
        raye(),
        entry(1, "Fresh - Single", "Newcomer", Some(11), day(-3)),
        entry(2, "Old", "Veteran", Some(12), day(-61)),
        entry(3, "Edge", "Veteran", Some(12), day(-60)),
        entry(4, "Future", "Dreamer", Some(13), day(1)),
        entry(5, "Today", "Newcomer", Some(11), day(0)),
        // The same album twice
        raye(),
        entry(6, "Hits", "Various Artists", Some(80_204_262), day(-2)),
        entry(7, "Nobody", "No Page", None, day(-2)),
        entry(8, "No date", "Newcomer", Some(11), None),
    ];
    json!({"feed": {"entry": entries}})
}

async fn mount(server: &MockServer, at: &str, response: impl wiremock::Respond + 'static) {
    // Below what a test mounts for one path
    let mock = Mock::given(path_regex(at)).respond_with(response);
    mock.with_priority(9).mount(server).await;
}

/// Every provider of Discover on one server.
async fn providers() -> MockServer {
    let server = MockServer::start().await;
    mount(
        &server,
        "^/deezer/playlist/[0-9]+/tracks$",
        ResponseTemplate::new(200).set_body_json(other_chart()),
    )
    .await;
    Mock::given(path(NL))
        .respond_with(recorded!("deezer_chart").set_delay(Duration::from_millis(200)))
        .mount(&server)
        .await;
    Mock::given(path(WORLDWIDE))
        .respond_with(ResponseTemplate::new(200).set_body_json(odd_chart()))
        .mount(&server)
        .await;
    // Without the header, Deezer answers in the language of the caller's address.
    Mock::given(path("/deezer/genre"))
        .and(header("accept-language", "en"))
        .respond_with(recorded!("deezer_genres"))
        .mount(&server)
        .await;
    mount(
        &server,
        "^/deezer/chart/[0-9]+/albums$",
        recorded!("deezer_genre_albums"),
    )
    .await;
    let search = |request: &Received| {
        let asked = request.url.query().unwrap_or_default().to_lowercase();
        if asked.contains("raye") {
            return recorded!("deezer_match");
        }
        ResponseTemplate::new(200).set_body_json(json!({"data": [], "total": 0}))
    };
    mount(&server, "^/deezer/search/album$", search).await;
    let search = |request: &Received| {
        let name = request.url.query_pairs().find(|(key, _)| key == "q");
        let name = name.map(|(_, name)| name.into_owned()).unwrap_or_default();
        let id = 1000 + name.bytes().map(u64::from).sum::<u64>();
        let data = json!([{"id": id, "name": name, "picture_big": GOOD_PICTURE}]);
        ResponseTemplate::new(200).set_body_json(json!({"data": data}))
    };
    mount(&server, "^/deezer/search/artist$", search).await;
    mount(
        &server,
        "^/itunes/[a-z]{2}/rss/topalbums/limit=100/json$",
        ResponseTemplate::new(200).set_body_json(apple_top()),
    )
    .await;
    server
}

async fn start(fake: &MockServer) -> (Server, String) {
    Server::start_with(EnvSettings::default(), &fake.uri())
        .await
        .set_up()
        .await
}

async fn calls(fake: &MockServer, prefix: &str) -> usize {
    let requests = fake.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| r.url.path().starts_with(prefix))
        .count()
}

async fn break_deezer(fake: &MockServer) {
    Mock::given(path_regex("^/deezer/"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(fake)
        .await;
}

fn ids(page: &Value) -> Vec<String> {
    let results = page["results"].as_array().unwrap();
    results
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Waits until the background lookups on Deezer are done.
async fn settle(fake: &MockServer, searches: usize) {
    for _ in 0..100 {
        if calls(fake, "/deezer/search/album").await >= searches {
            tokio::time::sleep(Duration::from_millis(100)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("Deezer was not asked");
}

// Charts --------------------------------------------------------------------

#[tokio::test]
async fn popular_lists_keep_the_order_of_the_chart_and_survive_odd_answers() {
    let fake = providers().await;
    let (server, cookie) = start(&fake).await;

    let page = server.get("/discover/albums/popular", &cookie).await.json();
    assert_eq!(ids(&page), ["deezer:1", "deezer:2", "deezer:3", "deezer:7"]);
    assert_eq!(
        (
            page["page"].clone(),
            page["totalPages"].clone(),
            page["totalResults"].clone()
        ),
        (json!(1), json!(1), json!(4))
    );
    let first = &page["results"][0];
    assert_eq!(first["mediaType"], "album");
    assert_eq!(first["artist"], json!({"id": "deezer:10", "name": "Alpha"}));
    assert!(
        first["image"]
            .as_str()
            .unwrap()
            .starts_with("/imageproxy?url=")
    );
    assert_eq!(
        (first["status"].clone(), first["download"].clone()),
        (json!(1), Value::Null)
    );
    assert_eq!(
        page["results"][3]["image"],
        Value::Null,
        "Deezer has no picture"
    );

    let page = server
        .get("/discover/artists/popular", &cookie)
        .await
        .json();
    assert_eq!(
        ids(&page),
        ["deezer:10", "deezer:11", "deezer:13", "deezer:14"]
    );
    assert_eq!(page["results"][0]["mediaType"], "artist");
    assert_eq!(page["results"][3]["image"], Value::Null);
    assert!(page["results"][0].get("status").is_some());

    // 20 to a page
    let all = json!({"total": 45, "data": (1..=45).map(|n| track(artist(n, &format!("A{n}"), GOOD_PICTURE), album(n, "x"))).collect::<Vec<_>>()});
    Mock::given(path(WORLDWIDE))
        .respond_with(ResponseTemplate::new(200).set_body_json(all))
        .with_priority(1)
        .mount(&fake)
        .await;
    sqlx::query("DELETE FROM provider_cache")
        .execute(&server.state.db)
        .await
        .unwrap();
    let page = server
        .get("/discover/albums/popular?page=3", &cookie)
        .await
        .json();
    assert_eq!(
        (page["totalPages"].clone(), page["totalResults"].clone()),
        (json!(3), json!(45))
    );
    assert_eq!(page["results"].as_array().unwrap().len(), 5);
    let beyond = server
        .get("/discover/albums/popular?page=4", &cookie)
        .await
        .json();
    assert_eq!(beyond["results"], json!([]));
}

#[tokio::test]
async fn statuses_come_from_the_requests_and_the_library() {
    let fake = providers().await;
    let (server, cookie) = start(&fake).await;
    sqlx::query("INSERT INTO media (media_type, title, deezer_id, status) VALUES ('album', 'One', 1, 5), ('artist', 'Beta', 11, 2)")
        .execute(&server.state.db)
        .await
        .unwrap();
    let albums = server.get("/discover/albums/popular", &cookie).await.json();
    assert_eq!(albums["results"][0]["status"], 5);
    assert_eq!(albums["results"][1]["status"], 1);
    let artists = server
        .get("/discover/artists/popular", &cookie)
        .await
        .json();
    assert_eq!(artists["results"][1]["status"], 2);
    assert_eq!(artists["results"][0]["status"], 1);
}

#[tokio::test]
async fn the_region_comes_from_the_override_the_user_the_setting_or_nowhere() {
    let fake = providers().await;
    let (server, owner) = start(&fake).await;
    let (id, ann) = server.user(&owner, "ann", Permission::Request.bits()).await;
    let asked = async |path: &str, cookie: &str| {
        let page = server.get(path, cookie).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.body);
        ids(&page.json())
    };
    let nl = || vec!["deezer:6155526".to_owned(), "deezer:77006962".to_owned()];

    // Nobody chose: the worldwide chart
    assert_eq!(asked("/discover/albums/popular", &ann).await[0], "deezer:1");
    assert_eq!(calls(&fake, WORLDWIDE).await, 1);

    // The main setting
    let set = server
        .post("/settings/main", &owner, json!({"discoverRegion": "NL"}))
        .await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.body);
    assert_eq!(asked("/discover/albums/popular", &ann).await[..2], nl());

    // The user's own choice wins
    sqlx::query("UPDATE user SET discover_region = 'de' WHERE id = ?")
        .bind(id)
        .execute(&server.state.db)
        .await
        .unwrap();
    assert_eq!(
        asked("/discover/albums/popular", &ann).await,
        ["deezer:900"]
    );
    assert_eq!(
        calls(&fake, "/deezer/playlist/1111143121").await,
        1,
        "Germany"
    );

    // So does the override, in any case
    assert_eq!(
        asked("/discover/albums/popular?region=nl", &ann).await[..2],
        nl()
    );
    assert_eq!(
        asked("/discover/artists/popular?region=NL", &ann).await[0],
        "deezer:65"
    );

    // Countries without a chart of their own get the worldwide one
    sqlx::query("UPDATE user SET discover_region = 'ZZ' WHERE id = ?")
        .bind(id)
        .execute(&server.state.db)
        .await
        .unwrap();
    assert_eq!(asked("/discover/albums/popular", &ann).await[0], "deezer:1");
    // A value that is not a country is as good as none, and a bad override is refused
    sqlx::query("UPDATE user SET discover_region = '1;--' WHERE id = ?")
        .bind(id)
        .execute(&server.state.db)
        .await
        .unwrap();
    assert_eq!(asked("/discover/albums/popular", &ann).await[..2], nl());
    assert_eq!(
        asked("/discover/albums/popular?region=", &ann).await[..2],
        nl()
    );
    for bad in ["x", "nld", "n1", "%C3%B1l", "n%20"] {
        let answer = server
            .get(&format!("/discover/albums/popular?region={bad}"), &ann)
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{bad}");
    }

    let regions = server.get("/discover/regions", &ann).await.json();
    let regions = regions.as_array().unwrap();
    assert!(regions.len() > 60);
    assert!(regions.contains(&json!({"code": "NL", "name": "Netherlands"})));
    assert_eq!(
        server.get("/discover/regions", "").await.status,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn genres_have_english_names_and_their_own_charts() {
    let fake = providers().await;
    let (server, cookie) = start(&fake).await;
    let genres = server.get("/discover/genres", &cookie).await.json();
    let names: Vec<_> = genres
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["name"].clone())
        .collect();
    assert_eq!(
        names,
        ["Pop", "Rap/Hip Hop", "Rock", "Dance", "R&B"],
        "'All' is not a genre"
    );
    assert_eq!(genres[0]["id"], 132);
    assert!(
        genres[0]["image"]
            .as_str()
            .unwrap()
            .starts_with("/imageproxy?url=")
    );

    let albums = server
        .get("/discover/albums/popular?genre=132", &cookie)
        .await
        .json();
    assert_eq!(ids(&albums)[0], "deezer:1165943522");
    assert_eq!(albums["results"][0]["artist"]["name"], "Ariana Grande");
    let artists = server
        .get("/discover/artists/popular?genre=132", &cookie)
        .await
        .json();
    assert_eq!(ids(&artists)[..2], ["deezer:1562681", "deezer:805948"]);
    assert_eq!(calls(&fake, "/deezer/chart/132/").await, 2);
    for bad in ["0", "pop", "-1", "1.5", "99999999999999999999"] {
        let answer = server
            .get(&format!("/discover/albums/popular?genre={bad}"), &cookie)
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        server.get("/discover/genres", "").await.status,
        StatusCode::FORBIDDEN
    );
}

// The cache -------------------------------------------------------------------

#[tokio::test]
async fn parallel_visitors_cause_one_call_to_the_provider() {
    let fake = providers().await;
    let (server, cookie) = start(&fake).await;
    let path = "/discover/albums/popular?region=NL";
    let artists = "/discover/artists/popular?region=NL";
    let (a, b, c, d) = tokio::join!(
        server.get(path, &cookie),
        server.get(path, &cookie),
        server.get(artists, &cookie),
        server.get(path, &cookie)
    );
    for answer in [&a, &b, &c, &d] {
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    }
    assert_eq!(a.json(), d.json());
    assert_eq!(calls(&fake, NL).await, 1);
    let start = Instant::now();
    server.get(path, &cookie).await;
    assert!(
        start.elapsed() < Duration::from_millis(100),
        "from the cache"
    );
    assert_eq!(calls(&fake, NL).await, 1);
}

#[tokio::test]
async fn old_lists_are_served_when_the_provider_fails() {
    let fake = providers().await;
    let (server, cookie) = start(&fake).await;
    let lists = [
        "/discover/albums/popular?region=NL",
        "/discover/artists/popular",
        "/discover/genres",
        "/discover/albums/new",
    ];
    let mut before = Vec::new();
    for list in lists {
        before.push(server.get(list, &cookie).await.json());
    }
    settle(&fake, 3).await;
    // Everything is older than 6 hours and every provider is down.
    sqlx::query("UPDATE provider_cache SET fetched_at = fetched_at - 7 * 3600")
        .execute(&server.state.db)
        .await
        .unwrap();
    break_deezer(&fake).await;
    Mock::given(path_regex("^/itunes/"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&fake)
        .await;
    for (list, old) in lists.iter().zip(&before) {
        let answer = server.get(list, &cookie).await;
        assert_eq!(answer.status, StatusCode::OK, "{list}: {}", answer.body);
        if !list.contains("new") {
            assert_eq!(&answer.json(), old, "{list}");
        }
    }
    // Never seen: nothing to serve
    let answer = server
        .get("/discover/albums/popular?region=FR", &cookie)
        .await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
}

// New releases ----------------------------------------------------------------

#[tokio::test]
async fn new_releases_are_from_the_last_60_days_and_get_deezer_ids_later() {
    let fake = providers().await;
    // Deezer is slow: nobody may wait for it.
    Mock::given(path_regex("^/deezer/search/album$"))
        .respond_with(recorded!("deezer_match").set_delay(Duration::from_millis(600)))
        .with_priority(2)
        .mount(&fake)
        .await;
    let (server, cookie) = start(&fake).await;
    let start = Instant::now();
    let page = server.get("/discover/albums/new?region=NL", &cookie).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
    let page = page.json();
    // Newest first; the old, the future, the doubled, the compilation and the unusable are out
    let titles: Vec<_> = page["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["title"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        titles,
        ["Today", "Fresh", "THIS SYMPHONY MAY CONTAIN HOPE.", "Edge"]
    );
    assert_eq!(page["results"][1]["albumType"], "single");
    assert_eq!(page["results"][1]["id"], "apple:1");
    assert_eq!(page["results"][1]["artist"]["id"], "apple:11");
    assert!(
        page["results"][1]["image"]
            .as_str()
            .unwrap()
            .contains("500x500bb")
    );
    assert_eq!(page["results"][0]["status"], 1);

    // Later, Deezer's ids are used where Deezer has the album
    settle(&fake, 4).await;
    let page = server
        .get("/discover/albums/new?region=NL", &cookie)
        .await
        .json();
    let found = &page["results"][2];
    assert_eq!(found["id"], "deezer:1165574672");
    assert_eq!(found["artist"]["name"], "Raye");
    assert!(found["releaseDate"].as_str().unwrap() == day(-10).unwrap());
    assert_eq!(page["results"][1]["id"], "apple:1", "Deezer has not got it");
    // The answers are kept, so nobody asks again
    let asked = calls(&fake, "/deezer/search/album").await;
    server.get("/discover/albums/new?region=NL", &cookie).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(calls(&fake, "/deezer/search/album").await, asked);
}

#[tokio::test]
async fn new_releases_cope_with_a_single_entry_and_with_countries_apple_lacks() {
    let fake = providers().await;
    let one = json!({"feed": {"entry": entry(9, "Solo", "Singer", Some(5), day(-1))}});
    Mock::given(path("/itunes/be/rss/topalbums/limit=100/json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(one))
        .mount(&fake)
        .await;
    let none = json!({"feed": {"author": {}}});
    Mock::given(path("/itunes/fr/rss/topalbums/limit=100/json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(none))
        .mount(&fake)
        .await;
    let (server, cookie) = start(&fake).await;
    let page = server
        .get("/discover/albums/new?region=BE", &cookie)
        .await
        .json();
    assert_eq!(ids(&page), ["apple:9"]);
    let page = server
        .get("/discover/albums/new?region=FR", &cookie)
        .await
        .json();
    assert_eq!(page["results"], json!([]));
    // No chart for this country: Apple's United States
    server.get("/discover/albums/new?region=ZZ", &cookie).await;
    assert_eq!(calls(&fake, "/itunes/us/").await, 1);
    // Without a region, too
    server.get("/discover/albums/new", &cookie).await;
    assert_eq!(calls(&fake, "/itunes/us/").await, 1, "the same list");
}

#[tokio::test]
async fn new_releases_stay_apple_ones_while_deezer_is_down() {
    let fake = providers().await;
    break_deezer(&fake).await;
    let (server, cookie) = start(&fake).await;
    let page = server.get("/discover/albums/new?region=NL", &cookie).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(ids(&page.json())[0], "apple:5");
    // The lookups stop at the first failure and are not kept
    tokio::time::sleep(Duration::from_millis(300)).await;
    let kept: i64 =
        sqlx::query_scalar("SELECT count(*) FROM provider_cache WHERE key LIKE '%|deezer|match|%'")
            .fetch_one(&server.state.db)
            .await
            .unwrap();
    assert_eq!(kept, 0);
}

// The job -------------------------------------------------------------------

#[tokio::test]
async fn the_job_fills_the_caches_so_pages_are_quick_and_survive_an_outage() {
    let fake = providers().await;
    let (server, owner) = start(&fake).await;
    server
        .post("/settings/main", &owner, json!({"discoverRegion": "NL"}))
        .await;
    let (id, _) = server.user(&owner, "ann", Permission::Request.bits()).await;
    sqlx::query("UPDATE user SET discover_region = 'DE' WHERE id = ?")
        .bind(id)
        .execute(&server.state.db)
        .await
        .unwrap();
    let genre = json!({"type": 201, "title": "Pop albums", "data": "132"});
    assert_eq!(
        server
            .post("/settings/discover/add", &owner, genre)
            .await
            .status,
        StatusCode::CREATED
    );

    let jobs = server.get("/settings/jobs", &owner).await.json();
    let job = jobs
        .as_array()
        .unwrap()
        .iter()
        .find(|job| job["id"] == "discover-refresh");
    assert_eq!(job.expect("listed")["interval"], "hours");

    schedule::execute(&server.state, "discover-refresh", true)
        .await
        .unwrap();
    break_deezer(&fake).await;
    for list in [
        "/discover/albums/popular",
        "/discover/albums/popular?region=DE",
        "/discover/artists/popular?region=NL",
        "/discover/genres",
        "/discover/albums/new",
        "/discover/albums/popular?genre=132",
    ] {
        let start = Instant::now();
        let answer = server.get(list, &owner).await;
        assert_eq!(answer.status, StatusCode::OK, "{list}: {}", answer.body);
        assert!(start.elapsed() < Duration::from_millis(100), "{list}");
    }
    // The lookups of the job are kept as well
    let page = server.get("/discover/albums/new", &owner).await.json();
    assert!(
        ids(&page).contains(&"deezer:1165574672".to_owned()),
        "{page}"
    );
}

#[tokio::test]
async fn the_job_reports_what_failed_and_still_does_the_rest() {
    let fake = providers().await;
    Mock::given(path_regex("^/itunes/"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&fake)
        .await;
    let (server, _) = start(&fake).await;
    let error = schedule::execute(&server.state, "discover-refresh", true)
        .await
        .unwrap_err();
    assert!(format!("{error}").contains("new releases"), "{error}");
    assert!(
        calls(&fake, "/deezer/genre").await > 0,
        "genres were still fetched"
    );
}

// Similar artists -----------------------------------------------------------

#[tokio::test]
async fn similar_artists_follow_the_last_request() {
    let fake = providers().await;
    mount(
        &fake,
        "^/deezer/artist/399/related$",
        recorded!("deezer_related"),
    )
    .await;
    mount(&fake, "^/deezer/artist/399$", recorded!("deezer_artist")).await;
    let (server, owner) = start(&fake).await;
    let nothing = server.get("/discover/artists/similar", &owner).await.json();
    assert_eq!(
        (nothing["results"].clone(), nothing["basedOn"].clone()),
        (json!([]), Value::Null)
    );

    let db = &server.state.db;
    sqlx::query("INSERT INTO media (id, media_type, title, deezer_id) VALUES (50, 'artist', 'Old', 5), (51, 'artist', 'Radiohead', 399)")
        .execute(db)
        .await
        .unwrap();
    for (media, status) in [(50, 2), (51, 2)] {
        sqlx::query("INSERT INTO media_request (media_id, monitor, status, requested_by) VALUES (?, 'all', ?, 1)")
            .bind(media)
            .bind(status)
            .execute(db)
            .await
            .unwrap();
    }
    let page = server.get("/discover/artists/similar", &owner).await.json();
    assert_eq!(
        page["basedOn"],
        json!({"id": "deezer:399", "name": "Radiohead"})
    );
    assert_eq!(page["results"][0]["mediaType"], "artist");
    assert!(page["totalResults"].as_u64().unwrap() > 0, "{page}");

    // Others' requests do not count
    let (_, ann) = server.user(&owner, "ann", Permission::Request.bits()).await;
    let page = server.get("/discover/artists/similar", &ann).await.json();
    assert_eq!(page["basedOn"], Value::Null);
}

// Last.fm ---------------------------------------------------------------------

async fn lastfm(fake: &MockServer) {
    let top = json!({"artists": {"artist": [
        {"name": "Radiohead", "mbid": "a74b1b7f-71a5-4011-9441-d0b5e4122711", "playcount": "5"},
        {"name": "No Id", "mbid": ""},
        {"name": "Sixth", "mbid": "not-an-id"},
        {"name": ""},
    ]}});
    let tags = json!({"tags": {"tag": {"name": "rock", "reach": "1"}}});
    // One entry comes as an object
    let tag_artists = json!({"topartists": {"artist": {"name": "Only One", "mbid": ""}}});
    for (method, body) in [
        ("chart.gettopartists", top),
        ("chart.gettoptags", tags),
        ("tag.gettopartists", tag_artists),
    ] {
        Mock::given(path("/lastfm/"))
            .and(query_param("method", method))
            .and(query_param("api_key", KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(fake)
            .await;
    }
}

#[tokio::test]
async fn lastfm_parts_exist_only_with_a_key() {
    let fake = providers().await;
    lastfm(&fake).await;
    let (server, owner) = start(&fake).await;
    let shown = async || {
        let list = server.get("/settings/discover", &owner).await.json();
        let types: Vec<_> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["type"].as_i64().unwrap())
            .collect();
        types
    };
    let custom = json!({"type": 203, "title": "Post rock", "data": "post-rock"});
    assert_eq!(
        server
            .post("/settings/discover/add", &owner, custom)
            .await
            .status,
        StatusCode::CREATED
    );
    assert_eq!(shown().await, [1, 2, 101, 103, 102, 107, 104]);
    assert_eq!(
        server.get("/settings/public", "").await.json()["lastfmEnabled"],
        false
    );
    for list in [
        "/discover/lastfm/artists",
        "/discover/lastfm/tags",
        "/discover/tag/rock/artists",
    ] {
        let answer = server.get(list, &owner).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{list}");
    }
    assert_eq!(calls(&fake, "/lastfm/").await, 0);

    let set = server
        .post("/settings/metadata", &owner, json!({"lastfmApiKey": KEY}))
        .await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.body);
    assert_eq!(
        shown().await,
        [1, 2, 101, 103, 102, 107, 104, 105, 106, 203]
    );
    assert_eq!(
        server.get("/settings/public", "").await.json()["lastfmEnabled"],
        true
    );

    let artists = server.get("/discover/lastfm/artists", &owner).await;
    assert!(!artists.body.contains(KEY));
    let artists = artists.json();
    // Those that cannot be opened are left out; the rest has the MusicBrainz id until Deezer is asked
    assert_eq!(
        ids(&artists)[0],
        "mbid:a74b1b7f-71a5-4011-9441-d0b5e4122711"
    );
    assert_eq!(artists["totalResults"], 1, "{artists}");
    for _ in 0..60 {
        if calls(&fake, "/deezer/search/artist").await >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(150)).await;
    let artists = server.get("/discover/lastfm/artists", &owner).await.json();
    // Radiohead, "No Id" and "Sixth", by Deezer's ids
    let names = [(1000_u64, "Radiohead"), (1000, "No Id"), (1000, "Sixth")];
    let expected: Vec<String> = names
        .iter()
        .map(|(base, name)| format!("deezer:{}", base + name.bytes().map(u64::from).sum::<u64>()))
        .collect();
    assert_eq!(ids(&artists), expected);
    assert_eq!(
        artists["results"][0]["image"].as_str().map(|i| &i[..16]),
        Some("/imageproxy?url=")
    );

    let tags = server.get("/discover/lastfm/tags", &owner).await.json();
    assert_eq!(tags, json!([{"name": "rock"}]));
    // One entry as an object; it has no MusicBrainz id, so it waits for Deezer
    let only = server
        .get("/discover/tag/rock/artists", &owner)
        .await
        .json();
    assert_eq!(only["totalResults"], 0);
    for _ in 0..60 {
        if calls(&fake, "/deezer/search/artist").await >= 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(150)).await;
    let only = server
        .get("/discover/tag/rock/artists", &owner)
        .await
        .json();
    assert_eq!(only["totalResults"], 1);
    assert_eq!(only["results"][0]["name"], "Only One");
}

#[tokio::test]
async fn a_tag_goes_into_the_address_encoded() {
    let fake = providers().await;
    let tag = "a&b=c/d?e#f ü\"";
    Mock::given(path("/lastfm/"))
        .and(query_param("method", "tag.gettopartists"))
        .and(query_param("tag", tag))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"topartists": {"artist": [
                {"name": "Match", "mbid": "a74b1b7f-71a5-4011-9441-d0b5e4122711"}
            ]}})),
        )
        .mount(&fake)
        .await;
    let (server, owner) = start(&fake).await;
    server
        .post("/settings/metadata", &owner, json!({"lastfmApiKey": KEY}))
        .await;
    let encoded = "a%26b%3Dc%2Fd%3Fe%23f%20%C3%BC%22";
    let found = server
        .get(&format!("/discover/tag/{encoded}/artists"), &owner)
        .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.body);
    assert_eq!(found.json()["totalResults"], 1);
    let requests = fake.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|r| r.url.path() == "/lastfm/" || !r.url.path().contains("Match"))
    );
    // Control characters are refused
    let answer = server.get("/discover/tag/a%0Ab/artists", &owner).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

// Sliders ---------------------------------------------------------------------

async fn list(server: &Server, cookie: &str) -> Vec<Value> {
    let answer = server.get("/settings/discover", cookie).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    answer.json().as_array().unwrap().clone()
}

fn types(sliders: &[Value]) -> Vec<i64> {
    sliders
        .iter()
        .map(|slider| slider["type"].as_i64().unwrap())
        .collect()
}

fn id_of(sliders: &[Value], kind: i64) -> i64 {
    sliders.iter().find(|s| s["type"] == kind).unwrap()["id"]
        .as_i64()
        .unwrap()
}

async fn put(server: &Server, cookie: &str, path: &str, body: Value) -> Answer {
    server.call(Method::PUT, path, cookie, body).await
}

async fn delete(server: &Server, cookie: &str, path: &str) -> Answer {
    server.call(Method::DELETE, path, cookie, Value::Null).await
}

#[tokio::test]
async fn sliders_start_with_the_default_order_and_can_be_reordered_and_switched_off() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let (_, ann) = server.user(&owner, "ann", Permission::Request.bits()).await;
    let sliders = list(&server, &owner).await;
    assert_eq!(types(&sliders), [1, 2, 101, 103, 102, 107, 104]);
    assert_eq!(
        sliders[0],
        json!({"id": sliders[0]["id"], "type": 1, "title": null, "data": null, "enabled": true, "isBuiltIn": true, "order": 0})
    );
    assert!(
        sliders
            .windows(2)
            .all(|pair| pair[0]["order"].as_i64() < pair[1]["order"].as_i64())
    );

    // Reverse the first three and switch the fourth off
    let order = |kinds: &[(i64, bool)]| {
        json!(
            kinds
                .iter()
                .map(|(kind, enabled)| json!({"id": id_of(&sliders, *kind), "enabled": enabled}))
                .collect::<Vec<_>>()
        )
    };
    let new = order(&[(101, true), (2, true), (1, true), (103, false)]);
    assert_eq!(
        server
            .post("/settings/discover", &ann, new.clone())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .post("/settings/discover", "", new.clone())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let saved = server.post("/settings/discover", &owner, new).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let saved = saved.json();
    assert_eq!(
        types(saved.as_array().unwrap()),
        [101, 2, 1, 103, 102, 107, 104]
    );
    assert_eq!(saved[3]["enabled"], false);
    assert_eq!(
        list(&server, &owner).await,
        saved.as_array().unwrap().clone()
    );
    // People who are not admins only see what is on
    assert_eq!(
        types(&list(&server, &ann).await),
        [101, 2, 1, 102, 107, 104]
    );
    assert_eq!(
        server.get("/settings/discover", "").await.status,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_bad_list_changes_nothing() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let before = list(&server, &owner).await;
    let (one, two, three) = (id_of(&before, 1), id_of(&before, 2), id_of(&before, 101));
    let entry = |id: i64, enabled: bool| json!({"id": id, "enabled": enabled});
    for bad in [
        json!([entry(three, false), entry(one, false), entry(9999, true)]),
        json!([entry(three, false), entry(one, false), entry(three, true)]),
        json!([entry(0, true)]),
        json!([{"enabled": true}]),
        json!([{"id": "1"}]),
        json!({"id": 1}),
        json!("order"),
    ] {
        let answer = server.post("/settings/discover", &owner, bad.clone()).await;
        assert!(answer.status.is_client_error(), "{bad}: {}", answer.status);
        assert_eq!(list(&server, &owner).await, before, "{bad}");
    }
    // Sliders that are not named keep their places
    let partial = server
        .post(
            "/settings/discover",
            &owner,
            json!([entry(three, true), entry(one, true)]),
        )
        .await;
    assert_eq!(partial.status, StatusCode::OK);
    let after = list(&server, &owner).await;
    assert_eq!(types(&after), [101, 2, 1, 103, 102, 107, 104]);
    assert_eq!(id_of(&after, 2), two);
    // An empty list is fine
    assert_eq!(
        server
            .post("/settings/discover", &owner, json!([]))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(list(&server, &owner).await, after);
}

#[tokio::test]
async fn custom_sliders_are_added_edited_and_deleted_by_admins() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let (_, ann) = server.user(&owner, "ann", Permission::Request.bits()).await;
    let add = |body: Value| server.post("/settings/discover/add", &owner, body);

    let genre = json!({"type": 201, "title": " Pop ", "data": "132"});
    assert_eq!(
        server
            .post("/settings/discover/add", &ann, genre.clone())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let added = add(genre).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    let pop = added.json();
    assert_eq!(
        (
            pop["title"].clone(),
            pop["data"].clone(),
            pop["isBuiltIn"].clone()
        ),
        (json!("Pop"), json!("132"), json!(false))
    );
    let search = add(json!({"type": 204, "title": "Shoegaze", "data": "shoegaze"}))
        .await
        .json();
    assert_eq!(
        types(&list(&server, &owner).await),
        [1, 2, 101, 103, 102, 107, 104, 201, 204]
    );
    assert_eq!(search["order"], 8);

    for bad in [
        json!({"type": 1, "title": "x", "data": "y"}),
        json!({"type": 999, "title": "x", "data": "y"}),
        json!({"type": 201, "title": "x", "data": "pop"}),
        json!({"type": 202, "title": "x", "data": "../13"}),
        json!({"type": 204, "title": "", "data": "y"}),
        json!({"type": 204, "title": "x", "data": " "}),
        json!({"type": 204, "title": "x".repeat(101), "data": "y"}),
        json!({"type": 204, "title": "x", "data": "y".repeat(201)}),
        json!({"type": "204", "title": "x", "data": "y"}),
        json!({"type": 204, "title": "x"}),
        json!({"type": 204, "title": null, "data": "y"}),
    ] {
        let answer = add(bad.clone()).await;
        assert!(answer.status.is_client_error(), "{bad}");
    }
    assert_eq!(list(&server, &owner).await.len(), 9);

    let path = format!("/settings/discover/{}", pop["id"]);
    let edited = put(
        &server,
        &owner,
        &path,
        json!({"title": "Rock", "data": "152"}),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    assert_eq!(edited.json()["data"], "152");
    assert_eq!(edited.json()["type"], 201, "the type stays");
    assert_eq!(
        put(&server, &ann, &path, json!({"title": "x", "data": "1"}))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        put(
            &server,
            &owner,
            &path,
            json!({"title": "x", "data": "rock"})
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        put(
            &server,
            &owner,
            "/settings/discover/9999",
            json!({"title": "x", "data": "1"})
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // Built-in sliders are neither edited nor deleted
    let built_in = list(&server, &owner).await;
    let first = format!("/settings/discover/{}", id_of(&built_in, 1));
    assert_eq!(
        put(&server, &owner, &first, json!({"title": "x", "data": "1"}))
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        delete(&server, &owner, &first).await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        delete(&server, &ann, &path).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        delete(&server, &owner, &path).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        delete(&server, &owner, &path).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        types(&list(&server, &owner).await),
        [1, 2, 101, 103, 102, 107, 104, 204]
    );
}

#[tokio::test]
async fn built_in_sliders_that_a_later_version_adds_appear_without_a_reset() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let before = list(&server, &owner).await;
    // As if the database came from a version that had one slider fewer, and the
    // admin had put things in their own order
    let (genres, popular) = (id_of(&before, 104), id_of(&before, 101));
    sqlx::query("DELETE FROM discover_slider WHERE type = 104")
        .execute(&server.state.db)
        .await
        .unwrap();
    let order =
        json!([{"id": popular, "enabled": false}, {"id": id_of(&before, 1), "enabled": true}]);
    assert_eq!(
        server
            .post("/settings/discover", &owner, order)
            .await
            .status,
        StatusCode::OK
    );
    let after = list(&server, &owner).await;
    assert_eq!(types(&after), [101, 2, 1, 103, 102, 107, 104]);
    assert_ne!(id_of(&after, 104), genres);
    assert_eq!(after[0]["enabled"], false, "the admin's choices stay");
    assert_eq!(after[6]["enabled"], true);
    let positions: Vec<_> = after.iter().map(|s| s["order"].as_i64().unwrap()).collect();
    assert_eq!(positions, (0..7).collect::<Vec<_>>());

    // Reset: the default order, all on, no custom sliders
    server
        .post(
            "/settings/discover/add",
            &owner,
            json!({"type": 204, "title": "x", "data": "y"}),
        )
        .await;
    let reset = server
        .post("/settings/discover/reset", &owner, json!({}))
        .await;
    assert_eq!(reset.status, StatusCode::OK);
    let reset = reset.json();
    assert_eq!(
        types(reset.as_array().unwrap()),
        [1, 2, 101, 103, 102, 107, 104]
    );
    assert!(
        reset
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["enabled"] == true)
    );
    let (_, ann) = server.user(&owner, "ann", Permission::Request.bits()).await;
    assert_eq!(
        server
            .post("/settings/discover/reset", &ann, json!({}))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn sliders_added_in_parallel_do_not_clash() {
    let (server, owner) = Server::ready(EnvSettings::default()).await;
    let add = |n: u32| {
        server.post(
            "/settings/discover/add",
            &owner,
            json!({"type": 204, "title": format!("S{n}"), "data": "x"}),
        )
    };
    let (a, b, c, d) = tokio::join!(add(1), add(2), add(3), list(&server, &owner));
    for answer in [a, b, c] {
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.body);
    }
    assert!(d.len() >= 7);
    let all = list(&server, &owner).await;
    assert_eq!(all.len(), 10);
    let positions: Vec<_> = all.iter().map(|s| s["order"].as_i64().unwrap()).collect();
    assert_eq!(positions, (0..10).collect::<Vec<_>>());
}

#[tokio::test]
async fn apple_s_recorded_feed_is_read_whole() {
    let fake = MockServer::start().await;
    Mock::given(path("/nl/rss/topalbums/limit=100/json"))
        .respond_with(recorded!("apple_topalbums"))
        .mount(&fake)
        .await;
    let url = format!("{}/", fake.uri()).parse().unwrap();
    let http = cratearr_core::http::client().unwrap();
    let apple = cratearr_metadata::itunes::Itunes::new(http, url);
    let albums = apple.top_albums("nl").await.unwrap();
    let names: Vec<_> = albums
        .iter()
        .map(|a| (a.id.as_str(), a.title.as_str(), a.album_type.as_str()))
        .collect();
    assert_eq!(
        names[0],
        (
            "apple:6844822230",
            "THIS SYMPHONY MAY CONTAIN HOPE.",
            "album"
        )
    );
    assert_eq!(names[4], ("apple:1792023479", "Danse Macabre", "ep"));
    assert_eq!(albums.len(), 5);
    assert_eq!(albums[0].artist.id, "apple:261686");
    assert_eq!(albums[0].release_date.as_deref().map(str::len), Some(10));
    let image = albums[0].image.as_deref().unwrap();
    assert!(image.contains("500x500bb.png"), "{image}");
}

#[tokio::test]
async fn all_means_worldwide_for_a_user_and_settings_refuse_what_is_not_a_country() {
    let fake = providers().await;
    let (server, owner) = start(&fake).await;
    let (id, ann) = server.user(&owner, "ann", Permission::Request.bits()).await;
    server
        .post("/settings/main", &owner, json!({"discoverRegion": "nl"}))
        .await;
    assert_eq!(
        server.get("/settings/main", &owner).await.json()["discoverRegion"],
        "NL"
    );
    let first = async |path: &str| ids(&server.get(path, &ann).await.json())[0].clone();
    assert_eq!(first("/discover/albums/popular").await, "deezer:6155526");
    assert_eq!(
        first("/discover/albums/popular?region=all").await,
        "deezer:1"
    );

    let profile = format!("/user/{id}/settings/main");
    let save = async |region: &str| {
        server
            .post(&profile, &ann, json!({"discoverRegion": region}))
            .await
    };
    assert_eq!(save("all").await.status, StatusCode::OK);
    assert_eq!(
        server.get(&profile, &ann).await.json()["discoverRegion"],
        "all"
    );
    assert_eq!(first("/discover/albums/popular").await, "deezer:1");
    assert_eq!(save("").await.status, StatusCode::OK);
    assert_eq!(first("/discover/albums/popular").await, "deezer:6155526");
    assert_eq!(save("de").await.status, StatusCode::OK);
    assert_eq!(
        server.get(&profile, &ann).await.json()["discoverRegion"],
        "DE"
    );
    for bad in ["x", "nld", "ZZ", "n1", "world"] {
        assert_eq!(save(bad).await.status, StatusCode::BAD_REQUEST, "{bad}");
        let main = server
            .post("/settings/main", &owner, json!({"discoverRegion": bad}))
            .await;
        assert_eq!(main.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    // An old value that is not valid falls back to the main setting
    sqlx::query("UPDATE user SET discover_region = 'Netherlands' WHERE id = ?")
        .bind(id)
        .execute(&server.state.db)
        .await
        .unwrap();
    assert_eq!(first("/discover/albums/popular").await, "deezer:6155526");
}
