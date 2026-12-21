//! A fake `yt-dlp` (and friends): a shell script that logs every call and
//! answers from rules, so tests need no network and no real programs.
#![allow(dead_code)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use cratearr_fallback::{Fallback, Options, Programs, Timing, WantedAlbum, WantedTrack};
use tempfile::TempDir;

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn fixture(name: &str) -> String {
    fixtures().join(name).display().to_string()
}

pub struct Fake {
    pub dir: TempDir,
    pub yt_dlp: PathBuf,
}

/// Writes an executable script.
pub fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl Fake {
    /// `rules` are (pattern, shell commands). The first pattern found in the
    /// arguments wins. Shell variables: `$dest` is the `-o` path with `opus`
    /// as extension, `$stem` the same without extension, `$DIR` the test folder.
    /// `{fixtures}` becomes the fixtures folder.
    pub fn new(rules: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().display().to_string();
        let mut body = format!(
            "DIR='{root}'\nprintf '%s\\037' \"$@\" >> \"$DIR/calls.log\"; printf '\\n' >> \"$DIR/calls.log\"\n\
             out=''; prev=''\nfor a in \"$@\"; do [ \"$prev\" = '-o' ] && out=\"$a\"; prev=\"$a\"; done\n\
             stem=$(printf '%s' \"$out\" | sed 's/%(ext)s$//')\ndest=\"${{stem}}opus\"\n\
             count_file=\"$DIR/count\"; n=$(cat \"$count_file\" 2>/dev/null || echo 0); n=$((n+1)); echo $n > \"$count_file\"\n\
             case \"$*\" in\n"
        );
        for (pattern, commands) in rules {
            let commands = commands.replace("{fixtures}", &fixtures().display().to_string());
            body.push_str(&format!("*{pattern}*)\n{commands}\nexit 0 ;;\n"));
        }
        body.push_str("esac\necho 'ERROR: no rule for this call' >&2\nexit 9\n");
        let yt_dlp = dir.path().join("yt-dlp");
        script(&yt_dlp, &body);
        Self { dir, yt_dlp }
    }

    /// Every call as its list of arguments.
    pub fn calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.dir.path().join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| {
                line.split('\u{1f}')
                    .filter(|a| !a.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .collect()
    }

    pub fn options(&self) -> Options {
        let mut options = Options::new(self.dir.path().join("cache"));
        options.programs = Programs {
            yt_dlp: self.yt_dlp.clone(),
            deno: self.dir.path().join("no-deno"),
            ffmpeg: self.dir.path().join("no-ffmpeg"),
        };
        options.timing = Timing {
            pace: Duration::ZERO,
            stall: Duration::from_secs(20),
            lookup: Duration::from_secs(20),
            download: Duration::from_secs(60),
            retry: Duration::from_millis(5),
            stale_link: Duration::from_millis(5),
        };
        options
    }

    pub fn fallback(&self) -> Fallback {
        Fallback::new(self.options())
    }
}

pub fn discovery_wanted() -> WantedAlbum {
    let tracks = [
        ("One More Time", 320),
        ("Aerodynamic", 213),
        ("Digital Love", 301),
        ("Harder, Better, Faster, Stronger", 224),
        ("Crescendolls", 211),
        ("Nightvision", 104),
        ("Superheroes", 237),
        ("High Life", 201),
        ("Something About Us", 232),
        ("Voyager", 227),
        ("Veridis Quo", 345),
        ("Short Circuit", 206),
        ("Face to Face", 240),
        ("Too Long", 600),
    ];
    WantedAlbum {
        artist: "Daft Punk".into(),
        title: "Discovery".into(),
        release_date: Some("2001-03-12".into()),
        album_type: "Album".into(),
        tracks: tracks
            .iter()
            .enumerate()
            .map(|(i, (title, secs))| WantedTrack {
                disc: 1,
                position: i as u32 + 1,
                title: (*title).into(),
                duration_s: Some(*secs),
                isrc: None,
            })
            .collect(),
    }
}

/// Waits until the process is gone (not even a zombie). `kill -0` still
/// succeeds for a zombie, so this also shows that we reaped it.
pub async fn gone(pid: &str) -> bool {
    for _ in 0..60 {
        let alive = std::process::Command::new("kill")
            .args(["-0", pid])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !alive {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

pub async fn read_pid(path: &Path) -> String {
    for _ in 0..100 {
        if let Ok(text) = fs::read_to_string(path)
            && !text.trim().is_empty()
        {
            return text.trim().to_string();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no pid in {}", path.display());
}
