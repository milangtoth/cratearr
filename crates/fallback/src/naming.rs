//! File and folder names, cleaned like Lidarr's `CleanFileName`
//! (`NzbDrone.Core/Organizer/FileNameBuilder.cs`, "smart" colon handling).

use std::path::{Component, Path, PathBuf};

use crate::Error;

/// Longest single path part in bytes. Most file systems allow 255; keep room
/// for the extension and for `.partial` renames.
const MAX_PART: usize = 200;

/// Cleans one path part. Never returns an empty string or one with a separator.
pub fn clean_file_name(name: &str) -> String {
    let mut text = name.replace(": ", " - ").replace(':', "-");
    text = text
        .chars()
        .filter(|c| !c.is_control())
        .filter_map(|c| match c {
            '\\' | '/' => Some('+'),
            '<' | '>' | '"' => None,
            '?' => Some('!'),
            '*' => Some('-'),
            '|' => None,
            c => Some(c),
        })
        .collect();
    let text = text
        .trim_start_matches([' ', '.'])
        .trim_end_matches([' ', '.']);
    let text = truncate(text, MAX_PART);
    if text.is_empty() { "_".into() } else { text }
}

/// Cuts at a character boundary and trims what Lidarr would trim.
fn truncate(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].trim_end_matches([' ', '.']).to_string()
}

/// `{Album Artist}/{Album} ({Year})/{track:00} - {Title}.{ext}`; with more than
/// one disc `{disc}-{track:00} - {Title}.{ext}`. Relative, every part cleaned.
#[allow(clippy::too_many_arguments)]
pub fn track_path(
    album_artist: &str,
    album: &str,
    year: Option<&str>,
    discs: u32,
    disc: u32,
    track: u32,
    title: &str,
    ext: &str,
) -> PathBuf {
    let album_dir = match year.map(str::trim).filter(|y| !y.is_empty()) {
        // Keep room for " (YYYY)".
        Some(year) => format!(
            "{} ({})",
            clean_file_name(&truncate(album, MAX_PART - 20)),
            clean_file_name(&truncate(year, 10))
        ),
        None => clean_file_name(album),
    };
    let number = if discs > 1 {
        format!("{disc}-{track:02}")
    } else {
        format!("{track:02}")
    };
    // The extension is ours (opus, m4a), but clean it anyway.
    let ext: String = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    let ext = if ext.is_empty() { "bin".into() } else { ext };
    let stem = format!("{number} - {}", clean_file_name(title));
    let stem = truncate(&stem, MAX_PART - 9);
    PathBuf::from(clean_file_name(album_artist))
        .join(album_dir)
        .join(format!("{stem}.{ext}"))
}

/// Joins a relative path to `base` and checks that the result cannot leave it:
/// only plain names, no `..`, no root, no empty path.
pub fn join_inside(base: &Path, relative: &Path) -> Result<PathBuf, Error> {
    let mut joined = base.to_path_buf();
    let mut any = false;
    for part in relative.components() {
        match part {
            Component::Normal(name) => {
                joined.push(name);
                any = true;
            }
            _ => return Err(Error::Failed("path leaves the target folder".into())),
        }
    }
    if !any {
        return Err(Error::Failed("empty path".into()));
    }
    Ok(joined)
}
