mod common;

use std::{fs, path::Path};

use common::fixtures;
use cratearr_fallback::{Error, Tags, tag};
use lofty::{
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, PictureType},
    tag::{Accessor, ItemKey},
};
use tempfile::TempDir;

fn copy(name: &str) -> (TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    fs::copy(fixtures().join(name), &path).unwrap();
    (dir, path)
}

fn tags() -> Tags {
    Tags {
        artist: "Daft Punk".into(),
        album_artist: "Daft Punk".into(),
        album: "Discovery".into(),
        title: "Harder, Better, Faster, Stronger".into(),
        track: 4,
        track_total: 14,
        disc: 1,
        disc_total: 2,
        date: Some("2001-03-12".into()),
        genre: Some("Electronic".into()),
        isrc: Some("GBDUW0000059".into()),
        label: Some("Virgin".into()),
        artist_mbid: Some("056e4f3e-d505-4dad-8ec1-d04f521cbb56".into()),
        release_group_mbid: Some("48117b82-5362-3b6d-a4a4-1e4a6c4b2b0e".into()),
        release_mbid: Some("2a1e0b2a-3a2e-4a8e-9b0b-0f4e5d8d9c11".into()),
        cover: Some(fs::read(fixtures().join("cover.jpg")).unwrap()),
    }
}

fn check(path: &Path, expect: &Tags) {
    let file = lofty::read_from_path(path).unwrap();
    let tag = file.primary_tag().expect("a tag");
    assert_eq!(tag.artist().as_deref(), Some(expect.artist.as_str()));
    assert_eq!(tag.album().as_deref(), Some(expect.album.as_str()));
    assert_eq!(tag.title().as_deref(), Some(expect.title.as_str()));
    assert_eq!(
        tag.get_string(ItemKey::AlbumArtist),
        Some(expect.album_artist.as_str())
    );
    assert_eq!(tag.track(), Some(expect.track));
    assert_eq!(tag.track_total(), Some(expect.track_total));
    assert_eq!(tag.disk(), Some(expect.disc));
    assert_eq!(tag.disk_total(), Some(expect.disc_total));
    let text = |key| tag.get_string(key).map(str::to_string);
    assert!(text(ItemKey::RecordingDate).unwrap().starts_with("2001"));
    assert_eq!(text(ItemKey::Genre), expect.genre);
    assert_eq!(text(ItemKey::Isrc), expect.isrc);
    assert_eq!(text(ItemKey::Label), expect.label);
    assert_eq!(text(ItemKey::MusicBrainzArtistId), expect.artist_mbid);
    assert_eq!(
        text(ItemKey::MusicBrainzReleaseGroupId),
        expect.release_group_mbid
    );
    assert_eq!(text(ItemKey::MusicBrainzReleaseId), expect.release_mbid);
}

#[test]
fn opus_in_ogg_gets_tags_and_a_cover() {
    let (_dir, path) = copy("silence.opus");
    tag(&path, &tags()).unwrap();
    check(&path, &tags());
    let file = lofty::read_from_path(&path).unwrap();
    let pictures = file.primary_tag().unwrap().pictures();
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].pic_type(), PictureType::CoverFront);
    assert_eq!(pictures[0].mime_type(), Some(&MimeType::Jpeg));
    assert_eq!(
        pictures[0].data(),
        fs::read(fixtures().join("cover.jpg")).unwrap()
    );
    // Still an Ogg file that plays: the header is intact and the length is kept.
    assert!(fs::read(&path).unwrap().starts_with(b"OggS"));
    assert!(file.properties().duration().as_millis() >= 900);
}

#[test]
fn m4a_gets_tags_and_a_cover() {
    let (_dir, path) = copy("silence.m4a");
    tag(&path, &tags()).unwrap();
    check(&path, &tags());
    let file = lofty::read_from_path(&path).unwrap();
    let pictures = file.primary_tag().unwrap().pictures();
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].mime_type(), Some(&MimeType::Jpeg));
    assert!(fs::read(&path).unwrap()[4..8] == *b"ftyp");
    assert!(file.properties().duration().as_millis() >= 900);
}

#[test]
fn png_covers_work_and_tagging_twice_replaces() {
    for name in ["silence.opus", "silence.m4a"] {
        let (_dir, path) = copy(name);
        let mut t = tags();
        t.cover = Some(fs::read(fixtures().join("cover.png")).unwrap());
        tag(&path, &t).unwrap();
        t.title = "Second".into();
        tag(&path, &t).unwrap();
        let file = lofty::read_from_path(&path).unwrap();
        let tag = file.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("Second"), "{name}");
        assert_eq!(tag.pictures().len(), 1, "{name}");
        assert_eq!(tag.pictures()[0].mime_type(), Some(&MimeType::Png));
    }
}

#[test]
fn optional_fields_and_unusual_text() {
    for name in ["silence.opus", "silence.m4a"] {
        let (_dir, path) = copy(name);
        let t = Tags {
            artist: "YOASOBI".into(),
            album_artist: "YOASOBI".into(),
            album: "THE BOOK 🎵".into(),
            title: "夜に駆ける / Привет — 🎶".into(),
            track: 1,
            track_total: 0,
            disc: 0,
            disc_total: 0,
            ..Tags::default()
        };
        tag(&path, &t).unwrap();
        let file = lofty::read_from_path(&path).unwrap();
        let tag = file.primary_tag().unwrap();
        assert_eq!(
            tag.title().as_deref(),
            Some("夜に駆ける / Привет — 🎶"),
            "{name}"
        );
        assert_eq!(tag.album().as_deref(), Some("THE BOOK 🎵"));
        assert_eq!(tag.track(), Some(1));
        assert_eq!(tag.pictures().len(), 0);
        assert_eq!(tag.get_string(ItemKey::Isrc), None);
    }
}

#[test]
fn bad_input_is_an_error() {
    let (_dir, path) = copy("silence.opus");
    let mut t = tags();
    t.cover = Some(b"GIF89a not supported".to_vec());
    assert!(matches!(tag(&path, &t), Err(Error::Failed(_))));
    // The file was not touched by the failed attempt.
    assert_eq!(
        fs::read(&path).unwrap(),
        fs::read(fixtures().join("silence.opus")).unwrap()
    );

    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("a.opus");
    fs::write(&text, "this is not audio").unwrap();
    assert!(tag(&text, &tags()).is_err());
    assert!(tag(&dir.path().join("missing.opus"), &tags()).is_err());
}
