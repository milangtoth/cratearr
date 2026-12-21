//! Tags with lofty: Vorbis comments in Opus/Ogg, MP4 atoms in m4a, ID3v2 in mp3.

use std::path::Path;

use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    tag::{Accessor, ItemKey, Tag},
};

use crate::Error;

#[derive(Debug, Clone, Default)]
pub struct Tags {
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub title: String,
    pub track: u32,
    pub track_total: u32,
    pub disc: u32,
    pub disc_total: u32,
    /// `2001`, `2001-03-12`.
    pub date: Option<String>,
    pub genre: Option<String>,
    pub isrc: Option<String>,
    pub label: Option<String>,
    pub artist_mbid: Option<String>,
    pub release_group_mbid: Option<String>,
    pub release_mbid: Option<String>,
    /// JPEG or PNG bytes.
    pub cover: Option<Vec<u8>>,
}

fn mime(data: &[u8]) -> Option<MimeType> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(MimeType::Jpeg)
    } else if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(MimeType::Png)
    } else {
        None
    }
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Failed(format!("tagging failed: {error}"))
}

/// Replaces the tags of the file. Blocking: call it from `spawn_blocking`.
pub fn tag(path: &Path, tags: &Tags) -> Result<(), Error> {
    let cover = match &tags.cover {
        Some(data) => {
            let mime = mime(data).ok_or_else(|| failed("the cover is not a JPEG or PNG"))?;
            Some(
                Picture::unchecked(data.clone())
                    .pic_type(PictureType::CoverFront)
                    .mime_type(mime)
                    .build(),
            )
        }
        None => None,
    };

    let mut file = lofty::read_from_path(path).map_err(failed)?;
    let tag_type = file.primary_tag_type();
    // Start clean: nothing from the source stays.
    file.clear();
    let mut tag = Tag::new(tag_type);

    tag.set_artist(tags.artist.clone());
    tag.set_album(tags.album.clone());
    tag.set_title(tags.title.clone());
    tag.insert_text(ItemKey::AlbumArtist, tags.album_artist.clone());
    if tags.track > 0 {
        tag.set_track(tags.track);
    }
    if tags.track_total > 0 {
        tag.set_track_total(tags.track_total);
    }
    if tags.disc > 0 {
        tag.set_disk(tags.disc);
    }
    if tags.disc_total > 0 {
        tag.set_disk_total(tags.disc_total);
    }
    let text = [
        (ItemKey::RecordingDate, &tags.date),
        (ItemKey::Genre, &tags.genre),
        (ItemKey::Isrc, &tags.isrc),
        (ItemKey::Label, &tags.label),
        (ItemKey::MusicBrainzArtistId, &tags.artist_mbid),
        (ItemKey::MusicBrainzReleaseGroupId, &tags.release_group_mbid),
        (ItemKey::MusicBrainzReleaseId, &tags.release_mbid),
    ];
    for (key, value) in text {
        if let Some(value) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            tag.insert_text(key, value.to_string());
        }
    }
    if let Some(cover) = cover {
        tag.push_picture(cover);
    }

    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default())
        .map_err(failed)
}
