//! The yt-dlp fallback: a fake yt-dlp, deno and ffmpeg (shell scripts that log
//! their calls), the stateful fake Lidarr and a Deezer album with durations.
//! No internet, no real programs.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use super::*;
use crate::{fallback, schedule};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tests/fixtures");
const IDS: [&str; 3] = ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa3"];

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// What YouTube Music answers: a search with one album, and the album page.
/// `shift` makes every length differ by that many seconds.
fn youtube(dir: &Path, shift: u32) {
    youtube_named(dir, shift, ["Alpha", "Bravo", "Charlie", "First"]);
}

fn youtube_named(dir: &Path, shift: u32, names: [&str; 4]) {
    let search = json!({
        "id": "The Band First - albums", "title": "The Band First - albums", "_type": "playlist",
        "entries": [{"id": "MPREb_aaaaaaaaaaa", "url": "https://music.youtube.com/browse/MPREb_aaaaaaaaaaa",
                     "ie_key": "YoutubeTab", "_type": "url"}],
    });
    let tracks = [(names[0], 200), (names[1], 180), (names[2], 240)];
    let entries = tracks.iter().zip(IDS).map(|((title, seconds), id)| {
        json!({"title": title, "duration": seconds + shift, "channel": "The Band",
               "uploader": "The Band", "id": id,
               "url": format!("https://music.youtube.com/watch?v={id}"),
               "ie_key": "Youtube", "_type": "url"})
    });
    let album = json!({
        "id": "OLAK5uy_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "title": format!("Album - {}", names[3]),
        "_type": "playlist", "playlist_count": 3,
        "webpage_url": "https://www.youtube.com/playlist?list=OLAK5uy_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "entries": entries.collect::<Vec<_>>(),
    });
    fs::write(dir.join("search.json"), search.to_string()).unwrap();
    fs::write(dir.join("album.json"), album.to_string()).unwrap();
}

const OPUS: &str = "echo 'CRATEARR|downloading|1000|4000|NA|9|NA|NA'; \
    echo 'CRATEARR|downloading|4000|4000|NA|0|NA|NA'; cp \"$FIXTURES/silence.opus\" \"$dest\"";

struct Fb {
    setup: Setup,
    tools: tempfile::TempDir,
    staging: PathBuf,
    library: PathBuf,
    lidarr_dir: PathBuf,
}

impl Fb {
    async fn new() -> Self {
        Self::build(true).await
    }

    async fn build(with_library: bool) -> Self {
        let tools = tempfile::tempdir().unwrap();
        let root = tools.path();
        let (staging, library, lidarr_dir) = (
            root.join("staging"),
            root.join("library"),
            root.join("lidarr"),
        );
        for dir in [&staging, &library, &lidarr_dir] {
            fs::create_dir_all(dir).unwrap();
        }
        youtube(root, 0);
        let yt_dlp = root.join("yt-dlp");
        script(
            &yt_dlp,
            &format!(
                "DIR='{dir}'\nFIXTURES='{FIXTURES}'\n\
                 printf '%s\\037' \"$@\" >> \"$DIR/calls.log\"; printf '\\n' >> \"$DIR/calls.log\"\n\
                 out=''; prev=''\nfor a in \"$@\"; do [ \"$prev\" = '-o' ] && out=\"$a\"; prev=\"$a\"; done\n\
                 stem=$(printf '%s' \"$out\" | sed 's/%(ext)s$//')\ndest=\"${{stem}}opus\"\n\
                 [ -f \"$DIR/mode\" ] && . \"$DIR/mode\"\n\
                 case \"$*\" in\n\
                 *--version*) echo 2026.12.01 ;;\n\
                 *'#albums'*) cat \"$DIR/search.json\" ;;\n\
                 *browse/*|*playlist?list=*) cat \"$DIR/album.json\" ;;\n\
                 *watch?v=*) {OPUS} ;;\n\
                 *) echo 'ERROR: no rule' >&2; exit 9 ;;\nesac\n",
                dir = root.display()
            ),
        );
        let deno = root.join("deno");
        script(&deno, "echo 'deno 2.9.9 (stable)'");
        let ffmpeg = root.join("ffmpeg");
        script(&ffmpeg, "echo 'ffmpeg version 7.1 Copyright'");
        let env = FallbackEnv {
            staging_dir: Some(staging.clone()),
            library_dir: with_library.then(|| library.clone()),
            yt_dlp: Some(yt_dlp),
            deno: Some(deno),
            ffmpeg: Some(ffmpeg),
        };
        let setup = Setup::with_fallback(env).await;
        setup.fake.lock().import_dir = Some(lidarr_dir.clone());
        setup.server.state.fallback.tune(|tuning| {
            tuning.pause = 3600;
            tuning.poll = Duration::from_millis(5);
            tuning.import_wait = Duration::from_millis(600);
            tuning.retry_wait = 0;
            tuning.timing.pace = Duration::ZERO;
            tuning.timing.retry = Duration::from_millis(5);
            tuning.timing.stale_link = Duration::from_millis(5);
        });
        Self {
            setup,
            tools,
            staging,
            library,
            lidarr_dir,
        }
    }

    /// Switches how the fake yt-dlp acts, with shell lines that run first.
    fn mode(&self, shell: &str) {
        fs::write(self.tools.path().join("mode"), shell).unwrap();
    }

    fn calls(&self) -> usize {
        let log = fs::read_to_string(self.tools.path().join("calls.log")).unwrap_or_default();
        log.lines()
            .filter(|line| !line.contains("--version"))
            .count()
    }

    fn all_calls(&self) -> usize {
        let log = fs::read_to_string(self.tools.path().join("calls.log")).unwrap_or_default();
        log.lines().count()
    }

    async fn enable(&self, extra: Value) {
        let mut body = json!({"enabled": true});
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            body[key] = value;
        }
        let answer = self
            .setup
            .server
            .post("/settings/fallback", &self.setup.owner, body)
            .await;
        assert!(answer.status.is_success(), "{}", answer.body);
    }

    /// An approved request for the first album, sent to Lidarr.
    async fn request(&self) -> (Value, i64) {
        let request = self
            .setup
            .request(&self.setup.owner, albums(&["deezer:201"]))
            .await;
        self.setup.work().await;
        let shown = self.setup.show(&request).await;
        let album = shown["albums"][0]["id"]
            .as_i64()
            .unwrap_or_else(|| panic!("{shown}"));
        (request, album)
    }

    async fn start(&self, cookie: &str, request: &Value, album: i64) -> Answer {
        let path = format!("/request/{}/fallback", request["id"]);
        self.setup
            .server
            .post(&path, cookie, json!({"albumIds": [album]}))
            .await
    }

    async fn jobs(&self) -> Vec<Value> {
        let answer = self
            .setup
            .server
            .get("/fallback?take=50", &self.setup.owner)
            .await;
        answer.json()["results"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    async fn job(&self) -> Value {
        let jobs = self.jobs().await;
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        jobs[0].clone()
    }

    async fn state(&self) -> String {
        let id = self.job().await["id"].as_i64().unwrap();
        sqlx::query_scalar("SELECT state FROM download_job WHERE id = ?")
            .bind(id)
            .fetch_one(&self.setup.server.state.db)
            .await
            .unwrap()
    }

    /// Runs jobs until there is nothing left that can run.
    async fn run(&self) {
        for _ in 0..40 {
            if !fallback::process_next(&self.setup.server.state)
                .await
                .unwrap()
            {
                return;
            }
        }
        panic!("never finishes");
    }

    async fn post(&self, path: &str, body: Value) -> Answer {
        self.setup.server.post(path, &self.setup.owner, body).await
    }
}

fn files_below(dir: &Path) -> Vec<PathBuf> {
    files_in(dir)
}

#[tokio::test]
async fn feature_off_never_runs_a_program() {
    let fb = Fb::new().await;
    let (request, album) = fb.request().await;
    // Pages, the tick job and a start all leave the fake alone
    for path in [
        "/settings/fallback",
        "/settings/fallback/health",
        "/fallback",
        "/fallback/count",
        "/settings/public",
    ] {
        let _ = fb.setup.server.get(path, &fb.setup.owner).await;
    }
    let _ = fb.setup.server.get("/request", &fb.setup.owner).await;
    let _ = fb
        .setup
        .server
        .get("/artist/deezer:399/albums", &fb.setup.owner)
        .await;
    schedule::execute(&fb.setup.server.state, "fulfillment-tick", true)
        .await
        .unwrap();
    schedule::execute(&fb.setup.server.state, "ytdlp-health", true)
        .await
        .unwrap();
    fallback::startup(&fb.setup.server.state).await;
    assert_eq!(
        fb.start(&fb.setup.owner, &request, album).await.status,
        StatusCode::CONFLICT
    );
    assert!(
        !fallback::process_next(&fb.setup.server.state)
            .await
            .unwrap()
    );
    assert_eq!(fb.all_calls(), 0, "no program was started");
    let shown = fb.setup.show(&request).await;
    assert_eq!(shown["albums"][0]["canFallback"], false, "{shown}");
}

#[tokio::test]
async fn a_sure_match_downloads_tags_and_goes_to_lidarr() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    let shown = fb.setup.show(&request).await;
    assert_eq!(shown["albums"][0]["canFallback"], true, "{shown}");
    let started = fb.start(&fb.setup.owner, &request, album).await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    assert_eq!(
        fb.start(&fb.setup.owner, &request, album).await.status,
        StatusCode::CONFLICT,
        "one job at a time"
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    // Lidarr moved the files out of our folder
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
    assert!(
        files_below(&fb.staging)
            .iter()
            .all(|file| !file.display().to_string().contains("opus"))
    );
    let shown = fb.setup.show(&request).await;
    assert_eq!(shown["albums"][0]["lossy"]["codec"], "opus", "{shown}");
    assert!(!fb.setup.fake.lock().imports.is_empty());
    // Cleaned up: a second run has nothing to do
    assert!(
        !fallback::process_next(&fb.setup.server.state)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn the_manual_import_takes_what_the_scan_left() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.setup.fake.lock().import = Import::Partial(1);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(
        files_below(&fb.lidarr_dir).len(),
        3,
        "the rest came by manual import"
    );
    let library = fb.setup.fake.lock();
    let names: Vec<_> = library
        .imports
        .iter()
        .map(|body| body["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["DownloadedAlbumsScan", "ManualImport"]);
}

#[tokio::test]
async fn a_slow_lidarr_fails_the_job_without_deleting_its_files() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.setup.fake.lock().import = Import::Hangs;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "failed");
    let message = fb.job().await["error"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(message.contains("Lidarr"), "{message}");
}

#[tokio::test]
async fn without_lidarr_the_music_stays_in_the_library_folder_and_survives_a_scan() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    // Lidarr does not know the album: no MusicBrainz link
    fb.setup.fake.lock().albums.clear();
    sqlx::query("UPDATE media SET mbid = NULL WHERE id = ?")
        .bind(album)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(files_below(&fb.library).len(), 3);
    assert_eq!(album_status(&fb, album).await, 5);
    // Later the artist is in Lidarr with the album at 0 files: it stays available
    {
        let mut library = fb.setup.fake.lock();
        library.artist = Some(json!({"addOptions": {"monitor": "none"}}));
        library.albums.push(Album {
            id: 71,
            mbid: FIRST.into(),
            monitored: true,
            files: 0,
            total: 10,
        });
    }
    schedule::execute(&fb.setup.server.state, "lidarr-scan", true)
        .await
        .unwrap();
    assert_eq!(
        album_status(&fb, album).await,
        5,
        "a scan does not take it away"
    );
    // Never the lossy badge cleared by an empty Lidarr either
    let _ = request;
}

async fn album_status(fb: &Fb, album: i64) -> i64 {
    sqlx::query_scalar("SELECT status FROM media WHERE id = ?")
        .bind(album)
        .fetch_one(&fb.setup.server.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn no_library_folder_and_no_lidarr_match_fails_with_a_clear_message() {
    let fb = Fb::build(false).await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    fb.setup.fake.lock().albums.clear();
    sqlx::query("UPDATE media SET mbid = NULL WHERE id = ?")
        .bind(album)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "failed");
    let job = fb.job().await;
    assert!(
        job["error"].as_str().unwrap().contains("library folder"),
        "{job}"
    );
    assert_eq!(fb.calls(), 0, "nothing was downloaded for nowhere to go");
}

#[tokio::test]
async fn a_weak_match_waits_for_review_and_can_be_accepted_or_retried() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    // Every length is off by 25 s: a possible match, not a sure one
    youtube(fb.tools.path(), 25);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    let state = fb.state().await;
    if state != "review" {
        panic!("{state}: {}", fb.job().await);
    }
    assert_eq!(
        fb.calls(),
        2,
        "one search and one album page, nothing downloaded"
    );
    let counts = fb
        .setup
        .server
        .get("/fallback/count", &fb.setup.owner)
        .await
        .json();
    assert_eq!(counts["review"], 1);
    let id = fb.job().await["id"].as_i64().unwrap();
    let detail = fb
        .setup
        .server
        .get(&format!("/fallback/{id}"), &fb.setup.owner)
        .await
        .json();
    assert!(
        !detail["candidates"].as_array().unwrap().is_empty(),
        "{detail}"
    );
    // Only managers may decide
    let (_, ann) = fb.setup.server.user(&fb.setup.owner, "ann", REQUEST).await;
    let path = format!("/fallback/{id}/accept");
    assert_eq!(
        fb.setup
            .server
            .post(&path, &ann, json!({"candidate": 0}))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fb.post(&path, json!({"candidate": 9})).await.status,
        StatusCode::BAD_REQUEST
    );
    assert!(
        fb.post(&path, json!({"candidate": 0}))
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    // A job that is over can't be accepted or cancelled again
    assert_eq!(
        fb.post(&path, json!({"candidate": 0})).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        fb.post(&format!("/fallback/{id}/cancel"), json!({}))
            .await
            .status,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn cancel_and_retry_work_from_the_review_queue() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    youtube(fb.tools.path(), 25);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    let id = fb.job().await["id"].as_i64().unwrap();
    let cancelled = fb.post(&format!("/fallback/{id}/cancel"), json!({})).await;
    assert!(cancelled.status.is_success(), "{}", cancelled.body);
    assert_eq!(fb.state().await, "cancelled");
    let retried = fb.post(&format!("/fallback/{id}/retry"), json!({})).await;
    assert!(retried.status.is_success(), "{}", retried.body);
    assert_eq!(fb.state().await, "matching");
    // Retry of a job that runs is refused
    assert_eq!(
        fb.post(&format!("/fallback/{id}/retry"), json!({}))
            .await
            .status,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn only_managers_see_the_queue_and_users_start_only_their_own() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    let owner = &fb.setup.owner;
    let plain = Permission::Request.bits();
    let with = plain | Permission::RequestFallback.bits();
    let (_, bob) = fb.setup.server.user(owner, "bob", plain).await;
    let (_, ann) = fb.setup.server.user(owner, "ann", with).await;
    for path in ["/fallback", "/fallback/count"] {
        assert_eq!(
            fb.setup.server.get(path, &bob).await.status,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    assert_eq!(
        fb.setup.server.get("/settings/fallback", &bob).await.status,
        StatusCode::FORBIDDEN
    );
    // The request is the owner's: neither can start it
    assert_eq!(
        fb.start(&bob, &request, album).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fb.start(&ann, &request, album).await.status,
        StatusCode::FORBIDDEN
    );
    // ann's own request
    let own = fb.setup.request(&ann, albums(&["deezer:203"])).await;
    assert_eq!(own["status"], 1, "needs approval first");
    let path = format!("/request/{}/fallback", own["id"]);
    let answer = fb
        .setup
        .server
        .post(&path, &ann, json!({"albumIds": [1]}))
        .await;
    assert_eq!(answer.status, StatusCode::CONFLICT, "{}", answer.body);
}

#[tokio::test]
async fn blocked_pauses_the_queue_and_the_job_waits() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.mode("case \"$*\" in *watch?v=*) echo 'ERROR: Sign in to confirm you are not a bot' >&2; exit 1;; esac");
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "queued");
    let calls = fb.calls();
    assert!(fb.setup.server.state.fallback.paused_until() > 0);
    assert!(
        !fallback::process_next(&fb.setup.server.state)
            .await
            .unwrap()
    );
    assert_eq!(fb.calls(), calls, "paused: nothing is asked of YouTube");
    let settings = fb
        .setup
        .server
        .get("/settings/fallback/health", &fb.setup.owner)
        .await;
    assert!(settings.status.is_success(), "{}", settings.body);
}

#[tokio::test]
async fn a_restart_resumes_every_state_without_importing_twice() {
    let mut fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    // YouTube blocks once: the job waits, queued, with its match chosen
    fb.mode("case \"$*\" in *watch?v=*) echo 'ERROR: HTTP Error 429' >&2; exit 1;; esac");
    fb.run().await;
    assert_eq!(fb.state().await, "queued");
    fb.mode("");
    let id = fb.job().await["id"].as_i64().unwrap();
    // The process died while downloading, and the pause is over
    sqlx::query("UPDATE download_job SET state = 'downloading' WHERE id = ?")
        .bind(id)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM job_state WHERE id = 'fallback-pause'")
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    fb.setup.server.restart().await;
    fallback::startup(&fb.setup.server.state).await;
    fb.setup.server.state.fallback.tune(|tuning| {
        tuning.poll = Duration::from_millis(5);
        tuning.import_wait = Duration::from_millis(600);
        tuning.timing.retry = Duration::from_millis(5);
    });
    assert_eq!(fb.state().await, "queued");
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
    // Another start-up after the import changes nothing and imports nothing
    let imports = fb.setup.fake.lock().imports.len();
    fallback::startup(&fb.setup.server.state).await;
    fb.run().await;
    assert_eq!(fb.setup.fake.lock().imports.len(), imports);
    let _ = &mut fb;
}

#[tokio::test]
async fn switching_off_stops_running_jobs_and_starts_nothing() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    let answer = fb
        .setup
        .server
        .post(
            "/settings/fallback",
            &fb.setup.owner,
            json!({"enabled": false}),
        )
        .await;
    assert!(answer.status.is_success(), "{}", answer.body);
    let calls = fb.all_calls();
    assert!(
        !fallback::process_next(&fb.setup.server.state)
            .await
            .unwrap()
    );
    schedule::execute(&fb.setup.server.state, "fulfillment-tick", true)
        .await
        .unwrap();
    assert_eq!(fb.all_calls(), calls);
    assert_eq!(fb.state().await, "cancelled");
}

#[tokio::test]
async fn triggers_fire_just_after_their_time_and_only_once() {
    let fb = Fb::new().await;
    fb.enable(json!({"triggers": {"unmapped": {"enabled": true, "hours": 72}}}))
        .await;
    let (request, _) = fb.request().await;
    let id = request["id"].as_i64().unwrap();
    let db = &fb.setup.server.state.db;
    let tick = || async {
        schedule::execute(&fb.setup.server.state, "fulfillment-tick", true)
            .await
            .unwrap();
        fb.jobs().await.len()
    };
    sqlx::query("UPDATE media_request SET fulfillment_state = 'needs_mapping' WHERE id = ?")
        .bind(id)
        .execute(db)
        .await
        .unwrap();
    let hours = |count: i64| (crate::auth::now() - count * 3600).to_string();
    // Just before: 71 hours
    sqlx::query("UPDATE media_request SET fulfillment_since = ? WHERE id = ?")
        .bind(hours(71).parse::<i64>().unwrap() - 3000)
        .bind(id)
        .execute(db)
        .await
        .unwrap();
    assert_eq!(tick().await, 0);
    // Just after: 72 hours and a bit
    sqlx::query("UPDATE media_request SET fulfillment_since = ? WHERE id = ?")
        .bind(hours(72).parse::<i64>().unwrap() - 60)
        .bind(id)
        .execute(db)
        .await
        .unwrap();
    assert_eq!(tick().await, 1);
    assert_eq!(tick().await, 1, "one job per album");
    // After a cancel, nobody starts it again automatically
    let job = fb.job().await["id"].as_i64().unwrap();
    fb.post(&format!("/fallback/{job}/cancel"), json!({})).await;
    assert_eq!(tick().await, 1);
    assert_eq!(fb.state().await, "cancelled");
}

#[tokio::test]
async fn an_upgrade_clears_the_lossy_flag() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done");
    let shown = fb.setup.show(&request).await;
    assert!(shown["albums"][0]["lossy"].is_object(), "{shown}");
    // Lidarr replaces our files by others (new track file ids)
    {
        let mut library = fb.setup.fake.lock();
        for file in &mut library.trackfiles {
            file.0 += 1000;
        }
    }
    schedule::execute(&fb.setup.server.state, "lidarr-scan", true)
        .await
        .unwrap();
    let shown = fb.setup.show(&request).await;
    assert!(shown["albums"][0]["lossy"].is_null(), "{shown}");
}

#[tokio::test]
async fn names_with_path_tricks_stay_inside_the_folders() {
    for lidarr in [true, false] {
        let fb = Fb::new().await;
        fb.enable(json!({})).await;
        fb.setup.fake.lock().tricks = true;
        youtube_named(
            fb.tools.path(),
            0,
            [TRICKS[0], TRICKS[1], TRICKS[2], "First"],
        );
        let (request, album) = fb.request().await;
        if !lidarr {
            fb.setup.fake.lock().albums.clear();
            sqlx::query("UPDATE media SET mbid = NULL WHERE id = ?")
                .bind(album)
                .execute(&fb.setup.server.state.db)
                .await
                .unwrap();
        }
        assert!(
            fb.start(&fb.setup.owner, &request, album)
                .await
                .status
                .is_success()
        );
        fb.run().await;
        assert_eq!(fb.state().await, "done", "{}", fb.job().await);
        // Everything that was written is below the folders we gave
        let root = fs::canonicalize(fb.tools.path()).unwrap();
        for file in files_below(&root) {
            let name = file.strip_prefix(&root).unwrap().display().to_string();
            let known = [
                "staging",
                "library",
                "lidarr",
                "calls.log",
                "search.json",
                "album.json",
                "yt-dlp",
                "deno",
                "ffmpeg",
                "mode",
            ];
            assert!(
                known.iter().any(|k| name.starts_with(k)),
                "{name} is somewhere else"
            );
            assert!(
                file.strip_prefix(&root)
                    .unwrap()
                    .components()
                    .all(|c| c.as_os_str() != ".."),
                "{name}"
            );
        }
        assert!(!root.parent().unwrap().join("escape").exists());
        assert!(!root.join("escape").exists());
        let count = if lidarr {
            files_below(&fb.lidarr_dir)
        } else {
            files_below(&fb.library)
        };
        assert_eq!(count.len(), 3);
    }
}

#[tokio::test]
async fn when_lidarr_imports_nothing_the_job_fails_and_when_it_only_takes_the_manual_import_it_works()
 {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.setup.fake.lock().import = Import::Never;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "failed");
    let message = fb.job().await["error"].as_str().unwrap().to_owned();
    assert!(message.contains("did not import"), "{message}");
    assert!(
        !message.contains(&fb.staging.display().to_string()),
        "no paths: {message}"
    );

    // Retry, and now only the manual import works
    fb.setup.fake.lock().import = Import::ManualOnly;
    let id = fb.job().await["id"].as_i64().unwrap();
    assert!(
        fb.post(&format!("/fallback/{id}/retry"), json!({}))
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
}

#[tokio::test]
async fn a_lidarr_that_does_not_answer_keeps_the_job_waiting_for_the_import() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    // Lidarr goes away before the hand-off: matching and downloading need it not
    fb.setup.fake.lock().down = true;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fallback::process_next(&fb.setup.server.state)
        .await
        .unwrap();
    assert_eq!(fb.state().await, "importing", "{}", fb.job().await);
    assert!(
        fb.job().await["error"]
            .as_str()
            .unwrap()
            .contains("not answering")
    );
    let opus = |fb: &Fb| {
        files_below(&fb.staging)
            .iter()
            .filter(|f| f.extension().is_some_and(|e| e == "opus"))
            .count()
    };
    assert_eq!(opus(&fb), 3, "our files wait for Lidarr");
    assert!(fb.setup.fake.lock().imports.is_empty());
    fb.setup.fake.lock().down = false;
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
}

/// A FLAC of Lidarr's own, for a track (1 to 3).
fn flac(fb: &Fb, track: i64) -> PathBuf {
    let path = fb.lidarr_dir.join(format!("flac{track}.flac"));
    fs::write(&path, b"fLaC").unwrap();
    let mut library = fb.setup.fake.lock();
    let album = library.albums.iter().find(|album| album.mbid == FIRST);
    let album = album.map(|album| album.id).unwrap();
    library.trackfiles.push((900 + track, album));
    library.track_owner.push((track, 900 + track));
    path
}

#[tokio::test]
async fn a_hand_off_never_replaces_files_that_lidarr_has() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.setup.fake.lock().import = Import::ManualOnly;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    // A FLAC was grabbed while we worked: every track has a file
    let flacs: Vec<_> = (1..=3).map(|track| flac(&fb, track)).collect();
    fb.run().await;
    assert_eq!(fb.state().await, "cancelled", "{}", fb.job().await);
    assert_eq!(fb.job().await["error"], "Lidarr has this music now.");
    let library = fb.setup.fake.lock();
    assert!(library.imports.is_empty(), "nothing was imported");
    assert!(library.replaced.is_empty());
    assert_eq!(library.trackfiles.len(), 3);
    assert!(flacs.iter().all(|file| file.is_file()));
    drop(library);
    assert!(
        files_below(&fb.staging)
            .iter()
            .all(|file| file.extension().is_none_or(|e| e != "opus")),
        "our files are gone"
    );
}

#[tokio::test]
async fn a_manual_import_leaves_out_tracks_that_have_a_file() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.setup.fake.lock().import = Import::ManualOnly;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    let flac = flac(&fb, 1);
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    let library = fb.setup.fake.lock();
    assert!(library.replaced.is_empty(), "the FLAC was not replaced");
    assert!(library.track_owner.contains(&(1, 901)));
    assert!(flac.is_file());
    let manual = library
        .imports
        .iter()
        .find(|body| body["name"] == "ManualImport")
        .unwrap();
    assert_eq!(manual["files"].as_array().unwrap().len(), 2, "{manual}");
    drop(library);
    assert_eq!(
        files_below(&fb.lidarr_dir).len(),
        3,
        "the FLAC and two of ours"
    );
}

#[tokio::test]
async fn music_that_arrived_meanwhile_cancels_the_job_before_youtube_is_asked() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    sqlx::query("UPDATE media SET status = 5 WHERE id = ?")
        .bind(album)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    fb.run().await;
    assert_eq!(fb.state().await, "cancelled");
    assert_eq!(fb.job().await["error"], "Lidarr has this music now.");
    assert_eq!(fb.calls(), 0, "no call to YouTube");
}

#[tokio::test]
async fn music_that_arrived_before_the_hand_off_cancels_the_job() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    fb.setup.fake.lock().down = true;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fallback::process_next(&fb.setup.server.state)
        .await
        .unwrap();
    assert_eq!(fb.state().await, "importing");
    sqlx::query("UPDATE media SET status = 4 WHERE id = ?")
        .bind(album)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    fb.setup.fake.lock().down = false;
    fb.run().await;
    assert_eq!(fb.state().await, "cancelled", "{}", fb.job().await);
    assert!(fb.setup.fake.lock().imports.is_empty());
}

#[tokio::test]
async fn a_half_downloaded_album_fails_and_hands_nothing_over() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.mode("case \"$*\" in *aaaaaaaaaa2*) echo 'ERROR: Video unavailable' >&2; exit 1;; esac");
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "failed", "{}", fb.job().await);
    let error = fb.job().await["error"].as_str().unwrap().to_owned();
    assert!(
        error.starts_with("1 of 3 tracks could not be downloaded"),
        "{error}"
    );
    assert!(fb.setup.fake.lock().imports.is_empty());
    assert!(files_below(&fb.lidarr_dir).is_empty());
    assert!(
        files_below(&fb.library).is_empty() && !fb.staging.join("1").exists(),
        "nothing was placed"
    );
}

#[tokio::test]
async fn a_match_that_lacks_a_track_waits_for_a_person() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    // YouTube has two of the three tracks
    let path = fb.tools.path().join("album.json");
    let mut album: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    album["entries"].as_array_mut().unwrap().pop();
    fs::write(&path, album.to_string()).unwrap();
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    let state = fb.state().await;
    assert!(["review", "failed"].contains(&state.as_str()), "{state}");
    assert!(fb.setup.fake.lock().imports.is_empty());
}

#[tokio::test]
async fn retry_needs_an_approved_request_with_chosen_albums() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.setup.fake.lock().import = Import::Never;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "failed");
    let id = fb.job().await["id"].as_i64().unwrap();
    // The request is declined after the job failed
    sqlx::query("UPDATE media_request SET status = 3 WHERE id = ?")
        .bind(request["id"].as_i64().unwrap())
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    let answer = fb.post(&format!("/fallback/{id}/retry"), json!({})).await;
    assert_eq!(answer.status, StatusCode::CONFLICT, "{}", answer.body);
    assert_eq!(fb.state().await, "failed");
    // Approved again: it works
    sqlx::query("UPDATE media_request SET status = 2 WHERE id = ?")
        .bind(request["id"].as_i64().unwrap())
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    let answer = fb.post(&format!("/fallback/{id}/retry"), json!({})).await;
    assert!(answer.status.is_success(), "{}", answer.body);
}

#[tokio::test]
async fn every_way_of_fulfilling_a_request_is_recorded() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT source, outcome FROM fulfillment_attempt ORDER BY id")
            .fetch_all(&fb.setup.server.state.db)
            .await
            .unwrap();
    // Sending to Lidarr was written inside its own transaction, not lost to a lock
    assert_eq!(
        rows,
        [
            ("lidarr".into(), "ok".into()),
            ("youtube_music".into(), "ok".into())
        ]
    );
}

/// Waits until the job is in this state.
async fn wait_for(fb: &Fb, wanted: &str) {
    for _ in 0..400 {
        let jobs = fb.jobs().await;
        if jobs.first().is_some_and(|job| job["state"] == wanted) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never {wanted}: {:?}", fb.jobs().await);
}

/// The server runs the worker; here it is a task of the test.
fn spawn_worker(fb: &Fb) -> tokio::task::JoinHandle<()> {
    let state = fb.setup.server.state.clone();
    tokio::spawn(async move {
        fallback::process_next(&state).await.unwrap();
    })
}

#[tokio::test]
async fn cancelling_while_importing_stops_the_wait_and_keeps_lidarrs_files() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    // Lidarr takes the files but its command never ends
    fb.setup.fake.lock().import = Import::Hangs;
    fb.setup.server.state.fallback.tune(|tuning| {
        tuning.import_wait = Duration::from_secs(30);
    });
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    let worker = spawn_worker(&fb);
    wait_for(&fb, "importing").await;
    let id = fb.job().await["id"].as_i64().unwrap();
    let begun = std::time::Instant::now();
    let answer = fb.post(&format!("/fallback/{id}/cancel"), json!({})).await;
    assert!(answer.status.is_success(), "{}", answer.body);
    tokio::time::timeout(Duration::from_secs(5), worker)
        .await
        .expect("the wait for Lidarr ended")
        .unwrap();
    assert!(begun.elapsed() < Duration::from_secs(5));
    assert_eq!(fb.state().await, "cancelled");
    // Nothing was imported a second time and Lidarr's files stay
    assert_eq!(fb.setup.fake.lock().imports.len(), 1);
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
    let outcome: String =
        sqlx::query_scalar("SELECT outcome FROM fulfillment_attempt WHERE job_id = ?")
            .bind(id)
            .fetch_one(&fb.setup.server.state.db)
            .await
            .unwrap();
    assert_eq!(outcome, "error");
}

#[tokio::test]
async fn deleting_the_request_during_a_download_stops_the_job_and_cleans_up() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.mode("case \"$*\" in *watch?v=*) sleep 2;; esac");
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    let worker = spawn_worker(&fb);
    wait_for(&fb, "downloading").await;
    let path = format!("/request/{}", request["id"]);
    let answer = fb
        .setup
        .server
        .call(Method::DELETE, &path, &fb.setup.owner, Value::Null)
        .await;
    assert!(answer.status.is_success(), "{}", answer.body);
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .expect("the job stopped")
        .unwrap();
    let states: Vec<String> = sqlx::query_scalar("SELECT state FROM download_job")
        .fetch_all(&fb.setup.server.state.db)
        .await
        .unwrap();
    assert!(
        states.iter().all(|state| state == "cancelled"),
        "{states:?}"
    );
    assert!(fb.setup.fake.lock().imports.is_empty());
    assert!(files_below(&fb.lidarr_dir).is_empty());
    assert!(
        files_below(&fb.staging)
            .iter()
            .all(|file| file.extension().is_none_or(|e| e != "opus")),
        "nothing of ours is left"
    );
}

#[tokio::test]
async fn deleting_the_album_during_a_download_ends_the_job_quietly() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    fb.mode("case \"$*\" in *watch?v=*) sleep 2;; esac");
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    let worker = spawn_worker(&fb);
    wait_for(&fb, "downloading").await;
    sqlx::query("DELETE FROM media WHERE id = ?")
        .bind(album)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .expect("the job stopped")
        .unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM download_job WHERE state <> 'cancelled'")
            .fetch_one(&fb.setup.server.state.db)
            .await
            .unwrap();
    assert_eq!(left, 0);
    assert!(fb.setup.fake.lock().imports.is_empty());
    assert!(files_below(&fb.lidarr_dir).is_empty());
    assert!(
        files_below(&fb.staging)
            .iter()
            .all(|file| file.extension().is_none_or(|e| e != "opus"))
    );
}

#[tokio::test]
async fn unreachable_and_not_grabbed_fire_only_after_their_time() {
    let fb = Fb::new().await;
    fb.enable(json!({"triggers": {
        "unreachable": {"enabled": true, "hours": 24},
        "notGrabbed": {"enabled": true, "days": 14},
    }}))
    .await;
    let (request, _) = fb.request().await;
    let id = request["id"].as_i64().unwrap();
    let db = &fb.setup.server.state.db;
    let tick = || async {
        schedule::execute(&fb.setup.server.state, "fulfillment-tick", true)
            .await
            .unwrap();
        fb.jobs().await.len()
    };
    let set = async |state: &str, age: i64| {
        sqlx::query(
            "UPDATE media_request SET fulfillment_state = ?, fulfillment_since = ? WHERE id = ?",
        )
        .bind(state)
        .bind(crate::auth::now() - age)
        .bind(id)
        .execute(db)
        .await
        .unwrap();
    };
    let cancel_all = async || {
        sqlx::query("DELETE FROM download_job")
            .execute(db)
            .await
            .unwrap();
    };
    let (hour, day) = (3600, 86_400);
    // Retrying for 23 h 59 min: not yet. For 24 h 1 min: yes
    set("retrying", 24 * hour - 60).await;
    assert_eq!(tick().await, 0);
    set("retrying", 24 * hour + 60).await;
    assert_eq!(tick().await, 1);
    cancel_all().await;
    // Sent 13 d 23 h 59 min ago: not yet, and 14 d 1 min ago: yes, if never grabbed
    set("sent", 14 * day - 60).await;
    fb.setup.fake.lock().grabs = 0;
    assert_eq!(tick().await, 0);
    set("sent", 14 * day + 60).await;
    fb.setup.fake.lock().grabs = 1;
    assert_eq!(
        tick().await,
        0,
        "Lidarr grabbed something: it is working on it"
    );
    fb.setup.fake.lock().grabs = 0;
    assert_eq!(tick().await, 1);
    let trigger: String = sqlx::query_scalar("SELECT trigger FROM download_job")
        .fetch_one(db)
        .await
        .unwrap();
    assert_eq!(trigger, "notGrabbed");
}

#[tokio::test]
async fn a_restart_resumes_matching_tagging_and_importing_and_keeps_a_review() {
    // matching: the process died before the match was found
    let mut fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    assert_eq!(fb.state().await, "matching");
    fb.setup.server.restart().await;
    fallback::startup(&fb.setup.server.state).await;
    fb.setup.server.state.fallback.tune(|tuning| {
        tuning.poll = Duration::from_millis(5);
        tuning.timing.pace = Duration::ZERO;
    });
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
    assert_eq!(fb.setup.fake.lock().imports.len(), 1);

    // tagging: died after the downloads, with half-written files around
    let mut fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    fb.mode("case \"$*\" in *watch?v=*) echo 'ERROR: HTTP Error 429' >&2; exit 1;; esac");
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    fb.mode("");
    let id = fb.job().await["id"].as_i64().unwrap();
    fs::create_dir_all(fb.staging.join(id.to_string()).join("half")).unwrap();
    fs::write(fb.staging.join(id.to_string()).join("half/x.opus"), b"x").unwrap();
    sqlx::query("UPDATE download_job SET state = 'tagging' WHERE id = ?")
        .bind(id)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM job_state WHERE id = 'fallback-pause'")
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    fb.setup.server.restart().await;
    fallback::startup(&fb.setup.server.state).await;
    fb.setup.server.state.fallback.tune(|tuning| {
        tuning.poll = Duration::from_millis(5);
        tuning.import_wait = Duration::from_millis(600);
        tuning.timing.pace = Duration::ZERO;
        tuning.timing.retry = Duration::from_millis(5);
    });
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(
        files_below(&fb.lidarr_dir).len(),
        3,
        "no leftover of the half"
    );
    assert_eq!(fb.setup.fake.lock().imports.len(), 1);

    // importing: Lidarr was away when the process died
    let mut fb = Fb::new().await;
    fb.enable(json!({})).await;
    let (request, album) = fb.request().await;
    fb.setup.fake.lock().down = true;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fallback::process_next(&fb.setup.server.state)
        .await
        .unwrap();
    assert_eq!(fb.state().await, "importing");
    fb.setup.server.restart().await;
    fallback::startup(&fb.setup.server.state).await;
    fb.setup.server.state.fallback.tune(|tuning| {
        tuning.poll = Duration::from_millis(5);
        tuning.import_wait = Duration::from_millis(600);
        tuning.retry_wait = 0;
    });
    assert_eq!(fb.state().await, "importing", "not started again");
    fb.setup.fake.lock().down = false;
    sqlx::query("UPDATE download_job SET retry_at = NULL")
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    assert_eq!(files_below(&fb.lidarr_dir).len(), 3);
    assert_eq!(fb.setup.fake.lock().imports.len(), 1, "imported once");

    // review: waits for a person across restarts, and nothing is asked of YouTube
    let mut fb = Fb::new().await;
    fb.enable(json!({})).await;
    youtube(fb.tools.path(), 25);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "review");
    let calls = fb.calls();
    fb.setup.server.restart().await;
    fallback::startup(&fb.setup.server.state).await;
    fb.run().await;
    assert_eq!(fb.state().await, "review");
    assert_eq!(fb.calls(), calls);
    let _ = &mut fb;
}

#[tokio::test]
async fn a_job_that_enters_review_sends_a_needs_review_push() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    youtube(fb.tools.path(), 25);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "review");
    fb.setup.work().await;
    let library = fb.setup.fake.lock();
    let push = library
        .pushes
        .iter()
        .find(|push| push["title"] == "Needs review: The Band")
        .unwrap_or_else(|| panic!("{:?}", library.pushes));
    assert!(
        push["click"].as_str().unwrap().ends_with("/fallback"),
        "{push}"
    );
}

#[tokio::test]
async fn the_cover_is_embedded_in_every_file() {
    use lofty::{file::TaggedFileExt, probe::Probe};
    use sha2::{Digest, Sha256};
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    // The image cache has the cover already: no internet
    let cache = fb.setup.server.state.image_dir.clone();
    fs::create_dir_all(&cache).unwrap();
    let name = hex::encode(Sha256::digest(COVER));
    fs::copy(format!("{FIXTURES}/cover.jpg"), cache.join(name)).unwrap();
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    let files = files_below(&fb.lidarr_dir);
    assert_eq!(files.len(), 3);
    for file in files {
        let tagged = Probe::open(&file).unwrap().read().unwrap();
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag()).unwrap();
        let [picture] = tag.pictures() else {
            panic!("one cover in {}", file.display())
        };
        assert_eq!(
            picture.data(),
            fs::read(format!("{FIXTURES}/cover.jpg")).unwrap(),
            "the cover of the provider"
        );
    }
}

#[tokio::test]
async fn files_that_arrive_during_the_scan_are_not_replaced_either() {
    for (grabbed, state, manual) in [(vec![1, 2, 3], "cancelled", 0), (vec![1], "done", 2)] {
        let fb = Fb::new().await;
        fb.enable(json!({})).await;
        let (request, album) = fb.request().await;
        {
            let mut library = fb.setup.fake.lock();
            library.import = Import::ManualOnly;
            library.grabbed_during_scan = grabbed.clone();
        }
        let started = fb.start(&fb.setup.owner, &request, album).await;
        assert!(started.status.is_success());
        fb.run().await;
        assert_eq!(fb.state().await, state, "{}", fb.job().await);
        {
            let library = fb.setup.fake.lock();
            assert!(library.grabbed_during_scan.is_empty(), "they came in");
            assert!(library.replaced.is_empty(), "nothing was replaced");
            let imports = library.imports.iter();
            let files = imports.filter_map(|body| body["files"].as_array());
            assert_eq!(files.map(Vec::len).sum::<usize>(), manual);
        }
        let ours: Option<String> = sqlx::query_scalar("SELECT trackfile_ids FROM download_job")
            .fetch_one(&fb.setup.server.state.db)
            .await
            .unwrap();
        assert!(!ours.unwrap_or_default().contains("901"), "not ours");
    }
}

const LINK: &str = "https://music.youtube.com/playlist?list=PLaaaaaaaaaaaaaaaaaaaa";

#[tokio::test]
async fn a_link_always_goes_to_review_and_a_retry_forgets_it() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    youtube(fb.tools.path(), 25);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    fb.run().await;
    assert_eq!(fb.state().await, "review");
    let id = fb.job().await["id"].as_i64().unwrap();
    // The link is perfect, but a person still looks at it
    youtube(fb.tools.path(), 0);
    let path = format!("/fallback/{id}/link");
    let answer = fb
        .post(&path, json!({"url": format!("{LINK}&si=tracking")}))
        .await;
    assert!(answer.status.is_success(), "{}", answer.body);
    assert_eq!(fb.state().await, "matching");
    let before = fb.calls();
    fb.run().await;
    assert_eq!(fb.state().await, "review", "{}", fb.job().await);
    assert_eq!(fb.calls(), before + 1, "one lookup of the link");
    let detail = fb
        .setup
        .server
        .get(&format!("/fallback/{id}"), &fb.setup.owner)
        .await
        .json();
    assert_eq!(detail["link"], LINK);
    assert_eq!(detail["candidates"][0]["fromLink"], true);
    assert!(
        detail["candidates"][0]["score"].as_f64().unwrap() >= 0.85,
        "{detail}"
    );
    assert_eq!(
        detail["candidateCount"],
        detail["candidates"].as_array().unwrap().len()
    );
    let urls: Vec<_> = detail["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["url"])
        .collect();
    assert_eq!(urls.len(), 1, "the same address twice: {urls:?}");
    // A cancelled job takes a match without a new search
    assert!(
        fb.post(&format!("/fallback/{id}/cancel"), json!({}))
            .await
            .status
            .is_success()
    );
    let accepted = fb
        .post(&format!("/fallback/{id}/accept"), json!({"candidate": 0}))
        .await;
    assert!(accepted.status.is_success(), "{}", accepted.body);
    fb.run().await;
    assert_eq!(fb.state().await, "done", "{}", fb.job().await);
    // A retry clears the link
    sqlx::query("UPDATE download_job SET state = 'failed' WHERE id = ?")
        .bind(id)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    sqlx::query("UPDATE media SET status = 2 WHERE id = ?")
        .bind(album)
        .execute(&fb.setup.server.state.db)
        .await
        .unwrap();
    let retried = fb.post(&format!("/fallback/{id}/retry"), json!({})).await;
    assert!(retried.status.is_success(), "{}", retried.body);
    assert_eq!(retried.json()["link"], Value::Null);
}

#[tokio::test]
async fn a_link_is_checked_before_anything_is_asked_of_youtube() {
    let fb = Fb::new().await;
    fb.enable(json!({})).await;
    youtube(fb.tools.path(), 25);
    let (request, album) = fb.request().await;
    assert!(
        fb.start(&fb.setup.owner, &request, album)
            .await
            .status
            .is_success()
    );
    let id = fb.job().await["id"].as_i64().unwrap();
    let path = format!("/fallback/{id}/link");
    // Still matching: too early
    assert_eq!(
        fb.post(&path, json!({"url": LINK})).await.status,
        StatusCode::CONFLICT
    );
    fb.run().await;
    let calls = fb.calls();
    for bad in [
        "https://music.youtube.com/playlist?list=RDCLAK5uy_abc",
        "https://www.youtube.com/playlist?list=WL",
        "https://music.youtube.com/playlist?list=LL",
        "https://music.youtube.com.evil.example/playlist?list=PLabc",
        "http://music.youtube.com/watch?v=fa5IWHDbftI",
        "https://music.youtube.com:8443/watch?v=fa5IWHDbftI",
        "--exec=id",
    ] {
        let answer = fb.post(&path, json!({"url": bad})).await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{bad}: {}",
            answer.body
        );
    }
    // Only managers may use a link
    let (_, ann) = fb.setup.server.user(&fb.setup.owner, "ann", REQUEST).await;
    let answer = fb
        .setup
        .server
        .post(&path, &ann, json!({"url": LINK}))
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert_eq!(fb.state().await, "review");
    assert_eq!(fb.calls(), calls);
}
