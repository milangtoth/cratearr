//! `--version` checks, and finding a program on PATH.

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use tokio_util::sync::CancellationToken;

use crate::{Error, Fallback, ProgramHealth, runner};

const CHECK_TIME: Duration = Duration::from_secs(15);

/// A path with a directory part is used as it is; a bare name is searched on PATH.
pub fn locate(program: &Path) -> Option<PathBuf> {
    let is_exe = |p: &Path| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if program.components().count() > 1 {
        return is_exe(program).then(|| program.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| is_exe(candidate))
}

impl Fallback {
    /// Runs every program with its version flag. Never touches YouTube.
    pub async fn health(&self) -> Vec<ProgramHealth> {
        let p = &self.options.programs;
        let mut result = Vec::new();
        for (name, path, flag) in [
            ("yt-dlp", &p.yt_dlp, "--version"),
            ("deno", &p.deno, "--version"),
            ("ffmpeg", &p.ffmpeg, "-version"),
        ] {
            let spec = runner::Spec {
                name,
                program: path.clone(),
                args: vec![flag.into()],
                envs: self.envs(),
                total: CHECK_TIME,
                stall: CHECK_TIME,
                collect: true,
            };
            let run = runner::run(spec, &CancellationToken::new(), |_| {}).await;
            result.push(match run {
                Ok(out) if out.success => match parse_version(name, &out.stdout) {
                    Some(version) => check_minimum(name, version),
                    None => failed(name, "unexpected version output".into()),
                },
                Ok(_) => failed(name, "does not start".into()),
                Err(Error::Missing(_)) => failed(name, "not found".into()),
                Err(error) => failed(name, error.to_string()),
            });
        }
        result
    }
}

fn failed(name: &'static str, error: String) -> ProgramHealth {
    ProgramHealth {
        name,
        version: None,
        error: Some(error),
    }
}

/// yt-dlp needs Deno 2.3 or newer for YouTube (docs/02 §5.3).
fn check_minimum(name: &'static str, version: String) -> ProgramHealth {
    if name == "deno" {
        let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        if (major, minor) < (2, 3) {
            return ProgramHealth {
                name,
                error: Some(format!("version {version} is too old, need 2.3 or newer")),
                version: Some(version),
            };
        }
    }
    ProgramHealth {
        name,
        version: Some(version),
        error: None,
    }
}

fn parse_version(name: &str, stdout: &str) -> Option<String> {
    let first = stdout.lines().next()?.trim();
    let mut words = first.split_whitespace();
    let version = match name {
        "yt-dlp" => words.next(),
        "deno" => words.nth(1),
        _ => words.nth(2),
    }?;
    (version.len() <= 40 && version.chars().any(|c| c.is_ascii_digit()))
        .then(|| version.to_string())
}

/// Age in days of a yt-dlp version like `2026.12.06`, given the current Unix time.
pub fn ytdlp_age_days(version: &str, now_unix: i64) -> Option<i64> {
    let mut parts = version.split('.').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days since 1970-01-01 (Howard Hinnant's days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(now_unix.div_euclid(86_400) - days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(
            parse_version("yt-dlp", "2026.12.06\n"),
            Some("2026.12.06".into())
        );
        assert_eq!(
            parse_version("deno", "deno 2.9.9 (long term support, release)\nv8 1"),
            Some("2.9.9".into())
        );
        assert_eq!(
            parse_version("ffmpeg", "ffmpeg version 9.1 Copyright (c) 2000"),
            Some("9.1".into())
        );
        assert_eq!(parse_version("ffmpeg", ""), None);
    }

    #[test]
    fn counts_days() {
        // 2026-12-21 00:00 UTC is day 20808.
        let now = 20_808 * 86_400 + 5;
        assert_eq!(ytdlp_age_days("2026.12.06", now), Some(15));
        assert_eq!(ytdlp_age_days("2026.12.21", now), Some(0));
        assert_eq!(ytdlp_age_days("2026.1.1", now), Some(354));
        assert_eq!(ytdlp_age_days("nightly", now), None);
        assert_eq!(ytdlp_age_days("2026.13.01", now), None);
    }

    #[test]
    fn old_deno_is_an_error() {
        assert!(check_minimum("deno", "2.2.9".into()).error.is_some());
        assert!(check_minimum("deno", "2.3.0".into()).error.is_none());
        assert!(check_minimum("deno", "3.0.0".into()).error.is_none());
    }
}
