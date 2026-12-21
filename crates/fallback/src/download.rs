//! Downloading one track with yt-dlp, keeping the native opus or m4a.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use lofty::{
    file::{AudioFile, FileType, TaggedFileExt},
    probe::Probe,
};
use tokio_util::sync::CancellationToken;

use crate::{
    Downloaded, Error, Fallback, Progress, SourceTrack,
    find::classify,
    runner::{self, Spec},
    urls, valid_stem,
};

const ATTEMPTS: u32 = 3;
/// Marks our progress lines (see `--progress-template`).
const PREFIX: &str = "CRATEARR|";
const EXTENSIONS: &[&str] = &["opus", "ogg", "m4a", "mp4", "mp3", "webm", "mka"];

impl Fallback {
    /// Downloads one track to `<dir>/<name>.<ext>`. Retries twice with a
    /// jittered backoff, except for a block, a cancel or an unavailable video.
    /// `name` is a plain file stem (letters, digits, space, `-`, `_`, `.`).
    pub async fn download(
        &self,
        track: &SourceTrack,
        dir: &Path,
        name: &str,
        progress: impl Fn(Progress) + Send,
        cancel: CancellationToken,
    ) -> Result<Downloaded, Error> {
        let id = urls::watch_id(&track.url)
            .ok_or_else(|| Error::Failed("not a YouTube Music track link".into()))?;
        if !valid_stem(name) {
            return Err(Error::Failed("bad file name".into()));
        }
        tokio::fs::create_dir_all(dir).await?;
        // Sync and Send, so the future can move between threads.
        let progress = std::sync::Mutex::new(progress);
        let report = |p: Progress| {
            if let Ok(f) = progress.lock() {
                f(p);
            }
        };

        let mut last = Error::Failed("download failed".into());
        let mut stale_link_tried = false;
        let mut attempt = 0;
        while attempt < ATTEMPTS {
            if attempt > 0 {
                backoff(self.options.timing.retry, attempt, &cancel).await?;
            }
            remove_leftovers(dir, name).await;
            report(Progress {
                fraction: 0.0,
                eta_s: None,
            });
            attempt += 1;
            match self.try_download(&id, dir, name, &report, &cancel).await {
                Ok(done) => return Ok(done),
                // One 403 is often only a stale link: a fresh try after a pause.
                // The attempt does not count. A second 403 is a block.
                Err(Error::Blocked {
                    forbidden: true, ..
                }) if !stale_link_tried => {
                    stale_link_tried = true;
                    attempt -= 1;
                    remove_leftovers(dir, name).await;
                    tokio::select! {
                        () = tokio::time::sleep(self.options.timing.stale_link) => {}
                        () = cancel.cancelled() => return Err(Error::Cancelled),
                    }
                    continue;
                }
                Err(
                    error @ (Error::Blocked { .. }
                    | Error::Cancelled
                    | Error::Unavailable(_)
                    | Error::Missing(_)),
                ) => return Err(error),
                Err(error) => last = error,
            }
        }
        remove_leftovers(dir, name).await;
        Err(last)
    }

    async fn try_download(
        &self,
        id: &str,
        dir: &Path,
        name: &str,
        report: &(impl Fn(Progress) + ?Sized),
        cancel: &CancellationToken,
    ) -> Result<Downloaded, Error> {
        let mut args = self.base_args();
        let template = format!(
            "download:{PREFIX}%(progress.status)s|%(progress.downloaded_bytes)s|\
             %(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.eta)s|\
             %(progress.fragment_index)s|%(progress.fragment_count)s"
        );
        args.extend(
            [
                "--no-playlist",
                "-f",
                "bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio",
                // Keep the codec; only the container may change.
                "-x",
                "--audio-format",
                "best",
                "--no-mtime",
                "--newline",
                "--progress",
                "--retries",
                "3",
                "--fragment-retries",
                "5",
                "--sleep-requests",
                "1",
                "--progress-template",
            ]
            .map(OsString::from),
        );
        args.push(template.into());
        if let Some(kbps) = self.options.rate_limit_kbps.filter(|k| *k > 0) {
            args.extend(["--limit-rate".into(), format!("{kbps}K").into()]);
        }
        let mut output: OsString = dir.as_os_str().to_owned();
        output.push(format!("/{name}.%(ext)s"));
        args.extend(["-o".into(), output]);
        args.extend(["--".into(), urls::watch_url(id).into()]);

        let spec = Spec {
            name: "yt-dlp",
            program: self.options.programs.yt_dlp.clone(),
            args,
            envs: self.envs(),
            total: self.options.timing.download,
            stall: self.options.timing.stall,
            collect: false,
        };
        let result = runner::run(spec, cancel, |line| {
            if let Some(p) = parse_progress(line) {
                report(p);
            }
        })
        .await?;
        if !result.success {
            return Err(classify(&result));
        }

        let produced = find_output(dir, name)
            .await?
            .ok_or_else(|| Error::Failed("yt-dlp wrote no audio file".into()))?;
        let path = self.ensure_container(produced, cancel).await?;
        report(Progress {
            fraction: 1.0,
            eta_s: Some(0),
        });
        let probe = path.clone();
        tokio::task::spawn_blocking(move || describe(&probe))
            .await
            .map_err(|e| Error::Failed(e.to_string()))?
            .map(|(codec, bitrate_kbps)| Downloaded {
                path,
                codec,
                bitrate_kbps,
            })
    }

    /// yt-dlp normally leaves Ogg Opus or m4a. If it left a Matroska/WebM
    /// file, copy the stream into an Ogg file (no re-encoding).
    async fn ensure_container(
        &self,
        path: PathBuf,
        cancel: &CancellationToken,
    ) -> Result<PathBuf, Error> {
        let head = read_head(&path).await?;
        if head.starts_with(b"OggS") || head.get(4..8) == Some(b"ftyp") || is_plain_audio(&head) {
            return Ok(path);
        }
        if !head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            return Err(Error::Failed("the download is not an audio file".into()));
        }
        let target = path.with_extension("opus");
        let spec = Spec {
            name: "ffmpeg",
            program: self.options.programs.ffmpeg.clone(),
            args: ["-nostdin", "-v", "error", "-y", "-i"]
                .map(OsString::from)
                .into_iter()
                .chain([path.clone().into_os_string()])
                .chain(["-vn", "-map", "0:a:0", "-c:a", "copy", "-f", "opus"].map(OsString::from))
                .chain([target.clone().into_os_string()])
                .collect(),
            envs: vec![],
            total: self.options.timing.download,
            stall: self.options.timing.stall,
            collect: false,
        };
        let result = runner::run(spec, cancel, |_| {}).await?;
        if !result.success {
            let _ = tokio::fs::remove_file(&target).await;
            return Err(Error::Failed(
                "ffmpeg could not copy the audio stream".into(),
            ));
        }
        let _ = tokio::fs::remove_file(&path).await;
        Ok(target)
    }
}

fn is_plain_audio(head: &[u8]) -> bool {
    head.starts_with(b"ID3") || head.starts_with(&[0xFF, 0xFB]) || head.starts_with(b"fLaC")
}

async fn read_head(path: &Path) -> Result<[u8; 12], Error> {
    use tokio::io::AsyncReadExt;
    let mut head = [0_u8; 12];
    let mut file = tokio::fs::File::open(path).await?;
    let mut filled = 0;
    while filled < head.len() {
        let n = file.read(&mut head[filled..]).await?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(head)
}

/// Codec name and bitrate in kbit/s, read from the file.
fn describe(path: &Path) -> Result<(String, Option<u32>), Error> {
    let file = Probe::open(path)
        .and_then(Probe::read)
        .map_err(|e| Error::Failed(format!("cannot read the downloaded audio: {e}")))?;
    let codec = match file.file_type() {
        FileType::Opus => "opus",
        FileType::Vorbis => "vorbis",
        FileType::Mp4 => "aac",
        FileType::Mpeg => "mp3",
        FileType::Flac => "flac",
        other => return Err(Error::Failed(format!("unexpected audio type {other:?}"))),
    };
    let bitrate = file.properties().audio_bitrate().filter(|b| *b > 0);
    Ok((codec.to_string(), bitrate))
}

/// The file yt-dlp wrote: `<name>.<known extension>`, no `.part`.
async fn find_output(dir: &Path, name: &str) -> Result<Option<PathBuf>, Error> {
    let mut found = None;
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let stem = path.file_stem().and_then(|s| s.to_str());
        let ext = path.extension().and_then(|e| e.to_str());
        if stem == Some(name) && ext.is_some_and(|e| EXTENSIONS.contains(&e)) {
            // Prefer a finished audio file over a left-over webm.
            if found.is_none() || ext != Some("webm") {
                found = Some(path);
            }
        }
    }
    Ok(found)
}

/// Removes `<name>.*` (partial files of an earlier attempt).
async fn remove_leftovers(dir: &Path, name: &str) {
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    let prefix = format!("{name}.");
    while let Ok(Some(entry)) = entries.next_entry().await {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }
}

/// 5 s, 10 s, … with up to 50 % added, so parallel tracks do not retry together.
async fn backoff(base: Duration, attempt: u32, cancel: &CancellationToken) -> Result<(), Error> {
    let random = getrandom::u32().unwrap_or(u32::MAX);
    let wait = base * 2_u32.pow(attempt - 1);
    let wait = wait + wait.mul_f64(f64::from(random) / f64::from(u32::MAX) * 0.5);
    tokio::select! {
        () = tokio::time::sleep(wait) => Ok(()),
        () = cancel.cancelled() => Err(Error::Cancelled),
    }
}

/// `CRATEARR|downloading|bytes|total|estimate|eta|fragment|fragments`; "NA" for unknown.
fn parse_progress(line: &str) -> Option<Progress> {
    let rest = line.strip_prefix(PREFIX)?;
    let fields: Vec<&str> = rest.split('|').collect();
    let number = |i: usize| -> Option<f64> {
        fields
            .get(i)
            .and_then(|f| f.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
    };
    let total = number(2)
        .filter(|t| *t > 0.0)
        .or_else(|| number(3).filter(|t| *t > 0.0));
    let fraction = match (number(1), total) {
        (Some(done), Some(total)) => done / total,
        _ => match (number(5), number(6)) {
            (Some(index), Some(count)) if count > 0.0 => index / count,
            _ => return None,
        },
    };
    Some(Progress {
        fraction: fraction.clamp(0.0, 1.0) as f32,
        eta_s: number(4).map(|e| e as u32),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_lines() {
        let p = parse_progress("CRATEARR|downloading|1024|4096|NA|7|NA|NA").unwrap();
        assert_eq!((p.fraction, p.eta_s), (0.25, Some(7)));
        let p = parse_progress("CRATEARR|downloading|512|NA|2048|NA|NA|NA").unwrap();
        assert_eq!((p.fraction, p.eta_s), (0.25, None));
        let p = parse_progress("CRATEARR|downloading|NA|NA|NA|NA|3|12").unwrap();
        assert_eq!(p.fraction, 0.25);
        // Bigger than the estimate stays at 1.
        assert_eq!(
            parse_progress("CRATEARR|downloading|5000|NA|4096|0|NA|NA")
                .unwrap()
                .fraction,
            1.0
        );
        assert!(parse_progress("CRATEARR|downloading|NA|NA|NA|NA|NA|NA").is_none());
        assert!(parse_progress("[download] 12%").is_none());
        assert!(parse_progress("CRATEARR|downloading|10|0|NA|NA|NA|NA").is_none());
    }
}
