mod common;

use common::script;
use cratearr_fallback::{Fallback, Options, Programs};

fn programs(dir: &std::path::Path, yt: &str, deno: &str, ffmpeg: &str) -> Fallback {
    let mut options = Options::new(dir.join("cache"));
    for (name, body) in [("yt-dlp", yt), ("deno", deno), ("ffmpeg", ffmpeg)] {
        if !body.is_empty() {
            script(&dir.join(name), body);
        }
    }
    options.programs = Programs {
        yt_dlp: dir.join("yt-dlp"),
        deno: dir.join("deno"),
        ffmpeg: dir.join("ffmpeg"),
    };
    Fallback::new(options)
}

#[tokio::test]
async fn reports_versions() {
    let dir = tempfile::tempdir().unwrap();
    let fallback = programs(
        dir.path(),
        "echo 2026.12.06",
        "echo 'deno 2.9.9 (long term support, release, aarch64-apple-darwin)'; echo 'v8 14.0'",
        "echo 'ffmpeg version 9.1 Copyright (c) 2000-2026 the FFmpeg developers'",
    );
    let health = fallback.health().await;
    let names: Vec<_> = health.iter().map(|h| h.name).collect();
    assert_eq!(names, ["yt-dlp", "deno", "ffmpeg"]);
    let versions: Vec<_> = health.iter().map(|h| h.version.as_deref()).collect();
    assert_eq!(versions, [Some("2026.12.06"), Some("2.9.9"), Some("9.1")]);
    assert!(health.iter().all(|h| h.error.is_none()));
}

#[tokio::test]
async fn a_missing_deno_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let fallback = programs(
        dir.path(),
        "echo 2026.12.06",
        "",
        "echo 'ffmpeg version 9.1'",
    );
    let health = fallback.health().await;
    assert_eq!(health[1].name, "deno");
    assert_eq!(health[1].error.as_deref(), Some("not found"));
    assert_eq!(health[1].version, None);
    assert!(health[0].error.is_none() && health[2].error.is_none());
}

#[tokio::test]
async fn broken_and_old_programs() {
    let dir = tempfile::tempdir().unwrap();
    let fallback = programs(dir.path(), "exit 3", "echo 'deno 2.1.0 (x)'", "echo hello");
    let health = fallback.health().await;
    assert!(health[0].error.is_some());
    assert!(health[1].error.as_deref().unwrap().contains("2.3"));
    assert_eq!(health[1].version.as_deref(), Some("2.1.0"));
    assert!(health[2].error.is_some());
}

#[tokio::test]
async fn programs_on_the_path_by_name_are_found_or_not() {
    // With nothing on PATH under these names, every program is reported missing.
    let mut options = Options::new("/nonexistent");
    options.programs = Programs {
        yt_dlp: "cratearr-no-such-yt-dlp".into(),
        deno: "cratearr-no-such-deno".into(),
        ffmpeg: "cratearr-no-such-ffmpeg".into(),
    };
    let health = Fallback::new(options).health().await;
    assert!(
        health
            .iter()
            .all(|h| h.error.as_deref() == Some("not found")),
        "{health:?}"
    );
}
