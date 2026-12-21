mod common;

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::{Fake, fixture, gone, read_pid, script};
use cratearr_fallback::{CancellationToken, Downloaded, Error, Fallback, Progress, SourceTrack};

fn track(id: &str) -> SourceTrack {
    SourceTrack {
        url: format!("https://music.youtube.com/watch?v={id}"),
        title: "Aerodynamic".into(),
        duration_s: Some(213),
        channel: Some("Daft Punk".into()),
        score: 1.0,
        by_position: false,
    }
}

const OPUS: &str = "echo 'CRATEARR|downloading|1000|4000|NA|9|NA|NA'; \
    echo 'CRATEARR|downloading|2000|4000|NA|4|NA|NA'; \
    echo 'CRATEARR|downloading|4000|4000|NA|0|NA|NA'; \
    echo '[ExtractAudio] Destination: x'; cp {fixtures}/silence.opus \"$dest\"";

async fn get(
    fallback: &Fallback,
    track: &SourceTrack,
    dir: &Path,
    name: &str,
) -> (Result<Downloaded, Error>, Vec<f32>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let result = fallback
        .download(
            track,
            dir,
            name,
            move |p: Progress| sink.lock().unwrap().push(p.fraction),
            CancellationToken::new(),
        )
        .await;
    let seen = seen.lock().unwrap().clone();
    (result, seen)
}

#[test]
fn futures_can_move_between_threads() {
    fn is_send<T: Send>(_: &T) {}
    let fallback = Fallback::new(cratearr_fallback::Options::new("/nonexistent"));
    let track = track("52fNscjkST4");
    let album = common::discovery_wanted();
    is_send(&fallback.find(&album));
    is_send(&fallback.download(
        &track,
        Path::new("/x"),
        "x",
        |_| {},
        CancellationToken::new(),
    ));
}

#[tokio::test]
async fn downloads_opus_in_an_ogg_container_with_progress() {
    let fake = Fake::new(&[("watch?v=52fNscjkST4", OPUS)]);
    let out = tempfile::tempdir().unwrap();
    let (result, seen) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "01").await;
    let done = result.unwrap();
    assert_eq!(done.path, out.path().join("01.opus"));
    assert_eq!(done.codec, "opus");
    assert!(done.bitrate_kbps.is_some());
    assert!(fs::read(&done.path).unwrap().starts_with(b"OggS"));
    assert_eq!(seen, vec![0.0, 0.25, 0.5, 1.0, 1.0]);

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    for flag in [
        "--ignore-config",
        "--no-exec",
        "--no-playlist",
        "-x",
        "--newline",
    ] {
        assert!(call.iter().any(|a| a == flag), "{flag} in {call:?}");
    }
    let at = call.iter().position(|a| a == "--audio-format").unwrap();
    assert_eq!(call[at + 1], "best", "never re-encode");
    assert!(!call.iter().any(|a| a.contains("mp3") || a.contains("flac")));
    assert_eq!(call[call.len() - 2], "--");
    assert_eq!(
        call.last().unwrap(),
        "https://music.youtube.com/watch?v=52fNscjkST4"
    );
    let at = call.iter().position(|a| a == "-o").unwrap();
    assert_eq!(call[at + 1], format!("{}/01.%(ext)s", out.path().display()));
}

#[tokio::test]
async fn keeps_m4a_as_it_is() {
    let fake = Fake::new(&[("watch?v=", "cp {fixtures}/silence.m4a \"${stem}m4a\"")]);
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "02").await;
    let done = result.unwrap();
    assert_eq!(done.path, out.path().join("02.m4a"));
    assert_eq!(done.codec, "aac");
}

#[tokio::test]
async fn a_webm_is_copied_into_ogg_without_re_encoding() {
    let fake = Fake::new(&[(
        "watch?v=",
        "printf '\\032\\105\\337\\243webm-ish-content' > \"${stem}webm\"",
    )]);
    let ffmpeg = fake.dir.path().join("ffmpeg");
    script(
        &ffmpeg,
        &format!(
            "printf '%s\\037' \"$@\" > \"{}/ffmpeg.log\"\nfor last; do :; done\ncp {} \"$last\"",
            fake.dir.path().display(),
            fixture("silence.opus")
        ),
    );
    let mut options = fake.options();
    options.programs.ffmpeg = ffmpeg;
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(
        &Fallback::new(options),
        &track("52fNscjkST4"),
        out.path(),
        "03",
    )
    .await;
    let done = result.unwrap();
    assert_eq!(done.path, out.path().join("03.opus"));
    assert!(fs::read(&done.path).unwrap().starts_with(b"OggS"));
    assert!(!out.path().join("03.webm").exists());
    let log = fs::read_to_string(fake.dir.path().join("ffmpeg.log")).unwrap();
    let args: Vec<&str> = log.split('\u{1f}').collect();
    let at = args.iter().position(|a| *a == "-c:a").unwrap();
    assert_eq!(args[at + 1], "copy");
    assert!(args.contains(&"-vn"));
    // yt-dlp was told where ffmpeg is.
    let call = &fake.calls()[0];
    assert!(call.iter().any(|a| a == "--ffmpeg-location"));
}

#[tokio::test]
async fn something_that_is_not_audio_fails() {
    let fake = Fake::new(&[("watch?v=", "echo '<html>nope</html>' > \"${stem}opus\"")]);
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "04").await;
    assert!(matches!(result, Err(Error::Failed(_))), "{result:?}");
}

#[tokio::test]
async fn blocks_and_unavailable_videos_are_not_retried() {
    for (message, blocked, calls) in [
        // One 403 gets one fresh try; the second is a block.
        (
            "ERROR: unable to download video data: HTTP Error 403: Forbidden",
            true,
            2,
        ),
        (
            "ERROR: unable to download: HTTP Error 429: Too Many Requests",
            true,
            1,
        ),
        (
            "ERROR: [youtube] x: Sign in to confirm you’re not a bot",
            true,
            1,
        ),
        (
            "ERROR: [youtube] x: Video unavailable. This video is private",
            false,
            1,
        ),
    ] {
        let fake = Fake::new(&[("watch?v=", &format!("echo '{message}' >&2; exit 1"))]);
        let out = tempfile::tempdir().unwrap();
        let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "05").await;
        match result {
            Err(Error::Blocked { reason, .. }) => {
                assert!(blocked, "{message}");
                // The reason says why
                assert!(message.contains(&reason), "{reason}");
            }
            Err(Error::Unavailable(text)) => {
                assert!(!blocked);
                assert!(text.contains("unavailable"));
            }
            other => panic!("{message}: {other:?}"),
        }
        assert_eq!(fake.calls().len(), calls, "{message}");
    }
}

#[tokio::test]
async fn a_single_403_gets_one_fresh_try() {
    let body = format!(
        "if [ \"$n\" -lt 2 ]; then echo 'ERROR: unable to download video data: HTTP Error 403: Forbidden' >&2; exit 1; fi\n{OPUS}"
    );
    let fake = Fake::new(&[("watch?v=", &body)]);
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "08").await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fake.calls().len(), 2);
}

#[tokio::test]
async fn the_reason_has_no_signed_links_or_paths() {
    let message = "ERROR: unable to download https://rr1.googlevideo.com/videoplayback?sig=SECRET&key=1 using /data/cookies.txt: HTTP Error 429: Too Many Requests";
    let fake = Fake::new(&[("watch?v=", &format!("echo '{message}' >&2; exit 1"))]);
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "09").await;
    let Err(Error::Blocked { reason, forbidden }) = result else {
        panic!("{result:?}");
    };
    assert!(!forbidden);
    assert!(
        !reason.contains("SECRET") && !reason.contains("cookies"),
        "{reason}"
    );
    assert!(reason.contains("googlevideo.com/videoplayback"), "{reason}");
}

#[tokio::test]
async fn retries_three_times_in_all() {
    let fake = Fake::new(&[(
        "watch?v=",
        "echo 'ERROR: unable to download: connection reset' >&2; exit 1",
    )]);
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "06").await;
    assert!(
        matches!(result, Err(Error::Failed(ref m)) if m.contains("connection reset")),
        "{result:?}"
    );
    assert_eq!(fake.calls().len(), 3);

    // The third attempt works.
    let body = format!(
        "if [ \"$n\" -lt 3 ]; then echo 'ERROR: reset' >&2; echo partial > \"${{stem}}opus.part\"; exit 1; fi\n{}",
        OPUS
    );
    let fake = Fake::new(&[("watch?v=", &body)]);
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "07").await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fake.calls().len(), 3);
    assert!(!out.path().join("07.opus.part").exists());
}

#[tokio::test]
async fn only_youtube_links_and_plain_names_are_accepted() {
    let fake = Fake::new(&[("watch?v=", OPUS)]);
    let out = tempfile::tempdir().unwrap();
    let fallback = fake.fallback();
    for url in [
        "https://evil.example/watch?v=52fNscjkST4",
        "file:///etc/passwd",
        "--exec=touch x",
        "https://music.youtube.com/watch?v=52fNscjkST4&x=y z;",
        "https://music.youtube.com/watch?v=short",
    ] {
        let mut bad = track("52fNscjkST4");
        bad.url = url.into();
        let (result, _) = get(&fallback, &bad, out.path(), "01").await;
        if url.contains("&x=y") {
            // The id is fine; only the id is used.
            assert!(result.is_ok(), "{url}: {result:?}");
        } else {
            assert!(matches!(result, Err(Error::Failed(_))), "{url}: {result:?}");
        }
    }
    for name in [
        "",
        "../x",
        "a/b",
        ".hidden",
        "%(title)s",
        "a\nb",
        &"x".repeat(101),
    ] {
        let (result, _) = get(&fallback, &track("52fNscjkST4"), out.path(), name).await;
        assert!(
            matches!(result, Err(Error::Failed(_))),
            "{name:?}: {result:?}"
        );
    }
    // Only the accepted link reached yt-dlp, and only by its id.
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].last().unwrap(),
        "https://music.youtube.com/watch?v=52fNscjkST4"
    );
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn parallel_tracks_report_their_own_progress() {
    let a = "for d in 1000 2000 3000 4000 5000 6000 7000 8000 9000 10000; do \
        echo \"CRATEARR|downloading|$d|10000|NA|1|NA|NA\"; sleep 0.02; done; cp {fixtures}/silence.opus \"$dest\"";
    let b = "for d in 50 100 200; do \
        echo \"CRATEARR|downloading|$d|200|NA|1|NA|NA\"; sleep 0.03; done; cp {fixtures}/silence.opus \"$dest\"";
    let fake = Fake::new(&[("watch?v=aaaaaaaaaaa", a), ("watch?v=bbbbbbbbbbb", b)]);
    let out = tempfile::tempdir().unwrap();
    let fallback = fake.fallback();
    let (ta, tb) = (track("aaaaaaaaaaa"), track("bbbbbbbbbbb"));
    let ((ra, seen_a), (rb, seen_b)) = tokio::join!(
        get(&fallback, &ta, out.path(), "01"),
        get(&fallback, &tb, out.path(), "02"),
    );
    assert_eq!(ra.unwrap().path, out.path().join("01.opus"));
    assert_eq!(rb.unwrap().path, out.path().join("02.opus"));
    let tenths = |f: &f32| ((f * 10.0).round() - f * 10.0).abs() < 1e-4;
    assert!(seen_a.iter().all(tenths), "{seen_a:?}");
    assert!(seen_a.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(seen_a.iter().filter(|f| **f > 0.0 && **f < 1.0).count(), 9);
    assert_eq!(&seen_b[..4], &[0.0, 0.25, 0.5, 1.0]);
}

#[tokio::test]
async fn cancel_kills_yt_dlp_and_its_children_and_leaves_no_zombie() {
    let fake = Fake::new(&[(
        "watch?v=",
        "echo 'CRATEARR|downloading|1|10|NA|1|NA|NA'; sleep 300 & echo $! > \"$DIR/ffmpeg\"; echo $$ > \"$DIR/ytdlp\"; wait",
    )]);
    let out = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let fallback = fake.fallback();
    let t = track("52fNscjkST4");
    let task = tokio::spawn({
        let cancel = cancel.clone();
        let dir = out.path().to_path_buf();
        async move { fallback.download(&t, &dir, "01", |_| {}, cancel).await }
    });
    let ytdlp = read_pid(&fake.dir.path().join("ytdlp")).await;
    let ffmpeg = read_pid(&fake.dir.path().join("ffmpeg")).await;
    let start = Instant::now();
    cancel.cancel();
    let result = task.await.unwrap();
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(gone(&ytdlp).await, "yt-dlp {ytdlp} still there");
    assert!(gone(&ffmpeg).await, "child {ffmpeg} still there");
    assert_eq!(fake.calls().len(), 1, "no retry after a cancel");
}

#[tokio::test]
async fn dropping_the_future_kills_the_group_too() {
    let fake = Fake::new(&[(
        "watch?v=",
        "sleep 300 & echo $! > \"$DIR/ffmpeg\"; echo $$ > \"$DIR/ytdlp\"; wait",
    )]);
    let out = tempfile::tempdir().unwrap();
    let fallback = fake.fallback();
    let t = track("52fNscjkST4");
    let dir = out.path().to_path_buf();
    let task = tokio::spawn(async move {
        fallback
            .download(&t, &dir, "01", |_| {}, CancellationToken::new())
            .await
    });
    let ytdlp = read_pid(&fake.dir.path().join("ytdlp")).await;
    let ffmpeg = read_pid(&fake.dir.path().join("ffmpeg")).await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(gone(&ytdlp).await);
    assert!(gone(&ffmpeg).await);
}

#[tokio::test]
async fn total_time_and_silence_both_end_a_download() {
    let hang = "sleep 300 & echo $! > \"$DIR/ffmpeg\"; echo $$ > \"$DIR/ytdlp\"; wait";
    let out = tempfile::tempdir().unwrap();

    let fake = Fake::new(&[("watch?v=", hang)]);
    let mut options = fake.options();
    options.timing.download = Duration::from_millis(1500);
    let (result, _) = get(
        &Fallback::new(options),
        &track("52fNscjkST4"),
        out.path(),
        "01",
    )
    .await;
    assert!(
        matches!(result, Err(Error::Failed(_) | Error::TimedOut)),
        "{result:?}"
    );
    for file in ["ytdlp", "ffmpeg"] {
        assert!(gone(&read_pid(&fake.dir.path().join(file)).await).await);
    }

    let fake = Fake::new(&[("watch?v=", hang)]);
    let mut options = fake.options();
    options.timing.stall = Duration::from_millis(1500);
    let (result, _) = get(
        &Fallback::new(options),
        &track("52fNscjkST4"),
        out.path(),
        "01",
    )
    .await;
    assert!(
        matches!(result, Err(Error::Failed(_) | Error::TimedOut)),
        "{result:?}"
    );
    for file in ["ytdlp", "ffmpeg"] {
        assert!(gone(&read_pid(&fake.dir.path().join(file)).await).await);
    }
}

#[tokio::test]
async fn a_program_that_keeps_talking_is_not_stalled() {
    let chatty = format!(
        "for i in 1 2 3 4 5 6 7 8; do echo \"CRATEARR|downloading|$i|8|NA|1|NA|NA\"; sleep 0.2; done; {}",
        "cp {fixtures}/silence.opus \"$dest\""
    );
    let fake = Fake::new(&[("watch?v=", &chatty)]);
    let mut options = fake.options();
    options.timing.stall = Duration::from_millis(1000);
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(
        &Fallback::new(options),
        &track("52fNscjkST4"),
        out.path(),
        "01",
    )
    .await;
    assert!(result.is_ok(), "{result:?}");
}

#[tokio::test]
async fn a_child_that_outlives_yt_dlp_does_not_hang_us() {
    // yt-dlp exits, but a background process keeps stdout open.
    let body = format!("sleep 300 & echo $! > \"$DIR/child\"\n{OPUS}");
    let fake = Fake::new(&[("watch?v=", &body)]);
    let out = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let (result, _) = get(&fake.fallback(), &track("52fNscjkST4"), out.path(), "01").await;
    assert!(result.is_ok(), "{result:?}");
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(gone(&read_pid(&fake.dir.path().join("child")).await).await);
}

#[tokio::test]
async fn rate_limit_and_cookies_are_passed() {
    let fake = Fake::new(&[("watch?v=", OPUS)]);
    let cookies = fake.dir.path().join("cookies.txt");
    fs::write(&cookies, "# Netscape HTTP Cookie File\n").unwrap();
    let mut options = fake.options();
    options.rate_limit_kbps = Some(500);
    options.cookies = Some(cookies.clone());
    let out = tempfile::tempdir().unwrap();
    let (result, _) = get(
        &Fallback::new(options),
        &track("52fNscjkST4"),
        out.path(),
        "01",
    )
    .await;
    result.unwrap();
    let call = &fake.calls()[0];
    let at = call.iter().position(|a| a == "--limit-rate").unwrap();
    assert_eq!(call[at + 1], "500K");
    let at = call.iter().position(|a| a == "--cookies").unwrap();
    assert_eq!(call[at + 1], cookies.display().to_string());

    // A cookie file that does not exist is left out.
    let mut options = fake.options();
    options.cookies = Some(fake.dir.path().join("missing.txt"));
    let (result, _) = get(
        &Fallback::new(options),
        &track("52fNscjkST4"),
        out.path(),
        "02",
    )
    .await;
    result.unwrap();
    assert!(!fake.calls()[1].iter().any(|a| a == "--cookies"));
}
