mod common;

use std::time::{Duration, Instant};

use common::{Fake, discovery_wanted};
use cratearr_fallback::{
    CancellationToken, Error, Fallback, Link, Verdict, WantedAlbum, WantedTrack,
};

const SEARCH: &str = "cat {fixtures}/search_albums.json";
const ALBUM: &str = "cat {fixtures}/album_playlist.json";

fn fake_album() -> Fake {
    Fake::new(&[("#albums", SEARCH), ("browse/", ALBUM)])
}

#[tokio::test]
async fn finds_the_album_and_stops_at_a_sure_match() {
    let fake = fake_album();
    let found = fake.fallback().find(&discovery_wanted()).await.unwrap();
    assert_eq!(found.len(), 1);
    let best = &found[0];
    assert_eq!(best.verdict(), Verdict::Download, "{best:?}");
    assert_eq!(best.title, "Discovery");
    assert_eq!(best.artist, "Daft Punk");
    assert!(
        best.url
            .starts_with("https://music.youtube.com/playlist?list=OLAK5uy_")
    );
    assert!(!best.by_track);
    assert_eq!(best.tracks.len(), 14);
    let one = best.tracks[0].as_ref().unwrap();
    assert_eq!(one.url, "https://music.youtube.com/watch?v=fa5IWHDbftI");
    assert_eq!(one.duration_s, Some(321));
    assert_eq!(one.channel.as_deref(), Some("Daft Punk"));
    // One search and one album page, not ten.
    assert_eq!(fake.calls().len(), 2);
}

#[tokio::test]
async fn yt_dlp_gets_safe_arguments_and_user_text_only_in_the_query() {
    let fake = fake_album();
    let mut wanted = discovery_wanted();
    wanted.artist = "--exec=touch /tmp/x".into();
    wanted.title = "a\" ; rm -rf / #albums\n".into();
    let _ = fake.fallback().find(&wanted).await.unwrap();
    for call in fake.calls() {
        for flag in ["--ignore-config", "--no-exec", "--no-plugin-dirs"] {
            assert!(call.iter().any(|a| a == flag), "{flag} missing in {call:?}");
        }
        let url = call.last().unwrap();
        assert!(url.starts_with("https://music.youtube.com/"), "{url}");
        assert_eq!(call[call.len() - 2], "--");
        assert!(!call.iter().any(|a| a.starts_with("--exec")));
        assert!(!url.contains(' ') && !url.contains('\n'));
    }
    // The text is URL-encoded inside the one query value.
    let search = &fake.calls()[0];
    assert!(search.last().unwrap().contains("q=--exec%3Dtouch"));
}

#[tokio::test]
async fn cache_and_programs_are_ours() {
    let fake = fake_album();
    let _ = fake.fallback().find(&discovery_wanted()).await.unwrap();
    let call = &fake.calls()[0];
    let at = call.iter().position(|a| a == "--cache-dir").unwrap();
    assert!(call[at + 1].ends_with("/cache/yt-dlp"));
    // The fake deno and ffmpeg do not exist, so no flag points at them.
    assert!(
        !call
            .iter()
            .any(|a| a == "--js-runtimes" || a == "--ffmpeg-location")
    );
}

#[tokio::test]
async fn falls_back_to_single_tracks_when_no_album_matches() {
    let other = "cat {fixtures}/album_other.json";
    let fake = Fake::new(&[
        ("#albums", SEARCH),
        ("browse/", other),
        ("#songs", "cat {fixtures}/search_songs.json"),
        ("watch?v=", "cat {fixtures}/video_info.json"),
    ]);
    let wanted = WantedAlbum {
        artist: "Daft Punk".into(),
        title: "Aerodynamic".into(),
        release_date: None,
        album_type: "Single".into(),
        tracks: vec![WantedTrack {
            disc: 1,
            position: 1,
            title: "Aerodynamic".into(),
            duration_s: Some(214),
            isrc: None,
        }],
    };
    let found = fake.fallback().find(&wanted).await.unwrap();
    let best = &found[0];
    assert!(best.by_track, "{best:?}");
    assert_eq!(best.verdict(), Verdict::Download, "{best:?}");
    let track = best.tracks[0].as_ref().unwrap();
    assert_eq!(track.url, "https://music.youtube.com/watch?v=52fNscjkST4");
    // The remix result and the medley were not looked up: only one `watch` call.
    let watches = fake
        .calls()
        .iter()
        .filter(|c| c.last().is_some_and(|u| u.contains("/watch?v=")))
        .count();
    assert_eq!(watches, 1);
}

#[tokio::test]
async fn a_wrong_track_length_is_not_taken() {
    let fake = Fake::new(&[
        ("#albums", "echo '{\"entries\": []}'"),
        ("#songs", "cat {fixtures}/search_songs.json"),
        ("watch?v=", "cat {fixtures}/video_info.json"),
    ]);
    let mut wanted = discovery_wanted();
    wanted.tracks = vec![wanted.tracks[1].clone()];
    wanted.tracks[0].duration_s = Some(300);
    // Every result has the wrong length, so nothing is taken.
    assert!(fake.fallback().find(&wanted).await.unwrap().is_empty());
}

#[tokio::test]
async fn blocks_stop_everything() {
    for message in [
        "ERROR: unable to download: HTTP Error 429: Too Many Requests",
        "ERROR: [youtube] x: Sign in to confirm you’re not a bot. Use --cookies",
        "WARNING: x\nERROR: unable to download video data: HTTP Error 403: Forbidden",
    ] {
        let fake = Fake::new(&[("#albums", &format!("echo '{message}' >&2; exit 1"))]);
        let error = fake.fallback().find(&discovery_wanted()).await.unwrap_err();
        assert!(
            matches!(error, Error::Blocked { .. }),
            "{message}: {error:?}"
        );
        assert_eq!(fake.calls().len(), 1);
    }
}

#[tokio::test]
async fn a_gone_album_page_is_skipped() {
    let fake = Fake::new(&[
        ("#albums", SEARCH),
        (
            "browse/MPREb_7ltM34kr0mH",
            "echo 'ERROR: [youtube:tab] x: This playlist does not exist' >&2; exit 1",
        ),
        ("browse/", ALBUM),
    ]);
    let found = fake.fallback().find(&discovery_wanted()).await.unwrap();
    assert_eq!(found[0].verdict(), Verdict::Download);
}

#[tokio::test]
async fn nothing_found_is_an_empty_list() {
    let fake = Fake::new(&[
        ("#albums", "echo '{\"entries\": []}'"),
        ("#songs", "echo '{\"entries\": []}'"),
    ]);
    assert!(
        fake.fallback()
            .find(&discovery_wanted())
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn garbage_output_is_an_error_not_a_panic() {
    let fake = Fake::new(&[("#albums", "echo 'not json'")]);
    let error = fake.fallback().find(&discovery_wanted()).await.unwrap_err();
    assert!(matches!(error, Error::Failed(_)), "{error:?}");
}

#[tokio::test]
async fn missing_program() {
    let fake = fake_album();
    let mut options = fake.options();
    options.programs.yt_dlp = fake.dir.path().join("does-not-exist");
    let error = Fallback::new(options)
        .find(&discovery_wanted())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Missing("yt-dlp")), "{error:?}");
}

#[tokio::test]
async fn an_album_without_tracks_is_refused() {
    let fake = fake_album();
    let mut wanted = discovery_wanted();
    wanted.tracks.clear();
    assert!(fake.fallback().find(&wanted).await.is_err());
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn lookups_keep_their_pace() {
    let fake = Fake::new(&[
        ("#albums", SEARCH),
        ("browse/", "cat {fixtures}/album_other.json"),
        ("#songs", "echo '{\"entries\": []}'"),
    ]);
    let mut options = fake.options();
    options.timing.pace = Duration::from_millis(120);
    let mut wanted = discovery_wanted();
    wanted.tracks.truncate(1);
    let start = Instant::now();
    let _ = Fallback::new(options).find(&wanted).await.unwrap();
    // Search, five album pages and one song search: six gaps.
    assert!(
        start.elapsed() >= Duration::from_millis(5 * 120),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn cancel_ends_a_slow_lookup_and_its_children() {
    let fake = Fake::new(&[(
        "#albums",
        "sleep 300 & echo $! > \"$DIR/child\"; echo $$ > \"$DIR/shell\"; wait",
    )]);
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let marker = fake.dir.path().join("shell");
    tokio::spawn(async move {
        // Cancel once the script is really running.
        while !marker.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        stop.cancel();
    });
    let start = Instant::now();
    let error = fake
        .fallback()
        .find_cancellable(&discovery_wanted(), &cancel)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Cancelled), "{error:?}");
    assert!(start.elapsed() < Duration::from_secs(5));
    for file in ["child", "shell"] {
        let pid = common::read_pid(&fake.dir.path().join(file)).await;
        assert!(common::gone(&pid).await, "{file} {pid} still there");
    }
}

#[tokio::test]
async fn a_stuck_lookup_times_out() {
    let fake = Fake::new(&[("#albums", "sleep 300 & echo $! > \"$DIR/child\"; wait")]);
    let mut options = fake.options();
    options.timing.lookup = Duration::from_millis(1500);
    let error = Fallback::new(options)
        .find(&discovery_wanted())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::TimedOut), "{error:?}");
    let pid = common::read_pid(&fake.dir.path().join("child")).await;
    assert!(common::gone(&pid).await);
}

#[tokio::test]
async fn a_link_is_read_by_its_own_address_and_a_single_video_needs_a_single_track() {
    let fake = Fake::new(&[
        ("playlist?list=", ALBUM),
        ("watch?v=", "cat {fixtures}/video_info.json"),
    ]);
    let token = CancellationToken::new();
    let link = Link::parse(
        "https://www.youtube.com/playlist?list=OLAK5uy_mz6eafmqdRHSaR4IwG0ll6J6rgv0_ZpGw&si=x",
    )
    .unwrap();
    let found = fake
        .fallback()
        .load_link(&link, &discovery_wanted(), &token)
        .await
        .unwrap();
    assert!(found.from_link);
    assert_eq!(found.tracks.iter().flatten().count(), 14);
    assert_eq!(fake.calls().len(), 1);
    assert_eq!(
        fake.calls()[0].last().unwrap(),
        "https://music.youtube.com/playlist?list=OLAK5uy_mz6eafmqdRHSaR4IwG0ll6J6rgv0_ZpGw"
    );
    // One video, fourteen wanted tracks: refused before YouTube is asked
    let video = Link::parse("https://youtu.be/52fNscjkST4").unwrap();
    let error = fake
        .fallback()
        .load_link(&video, &discovery_wanted(), &token)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, Error::Link(m) if m == "This link is a single video, but the album has 14 tracks."),
        "{error:?}"
    );
    assert_eq!(fake.calls().len(), 1);
}
