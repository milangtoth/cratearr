use std::path::{Path, PathBuf};

use cratearr_fallback::{clean_file_name, join_inside, track_path};

fn parts(path: &Path) -> Vec<String> {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect()
}

fn path(
    artist: &str,
    album: &str,
    year: Option<&str>,
    discs: u32,
    disc: u32,
    track: u32,
    title: &str,
) -> PathBuf {
    track_path(artist, album, year, discs, disc, track, title, "opus")
}

#[test]
fn like_lidarr() {
    assert_eq!(
        path(
            "Daft Punk",
            "Discovery",
            Some("2001"),
            1,
            1,
            4,
            "Harder, Better, Faster, Stronger"
        ),
        Path::new("Daft Punk/Discovery (2001)/04 - Harder, Better, Faster, Stronger.opus")
    );
    // CleanFileName: colons, slashes, ? * | " < >
    assert_eq!(clean_file_name("Re: Stacks"), "Re - Stacks");
    assert_eq!(clean_file_name("a:b"), "a-b");
    assert_eq!(clean_file_name("AC/DC"), "AC+DC");
    assert_eq!(clean_file_name("Who? What*"), "Who! What-");
    assert_eq!(clean_file_name("a|b\"c<d>e"), "abcde");
    assert_eq!(clean_file_name("back\\slash"), "back+slash");
}

#[test]
fn nothing_can_leave_the_folder() {
    for evil in [
        "..",
        "../..",
        "../../etc/passwd",
        "a/../../b",
        "/etc/passwd",
        "...",
        ". .",
        " ..",
        "..\\x",
        "\0",
        "\n",
    ] {
        let p = path(evil, evil, Some("2001"), 1, 1, 1, evil);
        assert!(p.is_relative(), "{evil:?}: {p:?}");
        for part in parts(&p) {
            assert_ne!(part, "..", "{evil:?}");
            assert_ne!(part, ".", "{evil:?}");
            assert!(
                !part.contains('/') && !part.contains('\0') && !part.contains('\n'),
                "{evil:?}: {part:?}"
            );
            assert!(!part.is_empty());
        }
        let joined = join_inside(Path::new("/music"), &p).unwrap();
        assert!(joined.starts_with("/music"));
        assert!(joined.components().all(|c| c.as_os_str() != ".."));
    }
}

#[test]
fn leading_dots_and_spaces_go() {
    assert_eq!(clean_file_name(".hidden"), "hidden");
    assert_eq!(
        clean_file_name("...And Justice for All"),
        "And Justice for All"
    );
    assert_eq!(clean_file_name("  spaced  "), "spaced");
    assert_eq!(clean_file_name("name."), "name");
    assert_eq!(clean_file_name(".."), "_");
    assert_eq!(clean_file_name(""), "_");
    assert_eq!(clean_file_name("???"), "!!!");
    assert_eq!(clean_file_name("<>"), "_");
    let p = path("A", "B", None, 1, 1, 1, "..");
    assert_eq!(p, Path::new("A/B/01 - _.opus"));
}

#[test]
fn very_long_names_are_cut_at_a_character() {
    for title in [
        "x".repeat(500),
        "夜に駆ける".repeat(100),
        "🎵".repeat(300),
        "é".repeat(400),
    ] {
        let p = path(&title, &title, Some("2001"), 2, 1, 7, &title);
        for part in parts(&p) {
            assert!(part.len() <= 255, "{} bytes", part.len());
            assert!(std::str::from_utf8(part.as_bytes()).is_ok());
            assert!(!part.ends_with(' ') && !part.ends_with('.'));
        }
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("1-07 - "), "{name}");
        assert!(name.ends_with(".opus"), "the extension survives: {name}");
    }
    // The year survives a long album title.
    let p = path("A", &"y".repeat(500), Some("2001"), 1, 1, 1, "t");
    assert!(parts(&p)[1].ends_with(" (2001)"));
}

#[test]
fn other_scripts_and_emoji_stay() {
    let p = path(
        "YOASOBI",
        "THE BOOK 🎵",
        Some("2021"),
        1,
        1,
        1,
        "夜に駆ける",
    );
    assert_eq!(
        p,
        Path::new("YOASOBI/THE BOOK 🎵 (2021)/01 - 夜に駆ける.opus")
    );
    let p = path("Мумий Тролль", "Икра", None, 1, 1, 12, "Владивосток 2000");
    assert_eq!(p, Path::new("Мумий Тролль/Икра/12 - Владивосток 2000.opus"));
}

#[test]
fn discs_and_years() {
    let one = path("A", "B", Some("1999"), 1, 1, 3, "T");
    assert_eq!(one, Path::new("A/B (1999)/03 - T.opus"));
    let two = path("A", "B", Some("1999"), 2, 2, 3, "T");
    assert_eq!(two, Path::new("A/B (1999)/2-03 - T.opus"));
    let none = path("A", "B", None, 1, 1, 3, "T");
    assert_eq!(none, Path::new("A/B/03 - T.opus"));
    let blank = path("A", "B", Some("  "), 1, 1, 3, "T");
    assert_eq!(blank, none);
    assert_eq!(
        path("A", "B", None, 1, 1, 123, "T"),
        Path::new("A/B/123 - T.opus")
    );
    // A weird extension cannot add a separator.
    let p = track_path("A", "B", None, 1, 1, 1, "T", "../x/y");
    assert_eq!(p, Path::new("A/B/01 - T.xy"));
}

#[test]
fn join_inside_refuses_escapes() {
    let base = Path::new("/music");
    assert!(join_inside(base, Path::new("a/b.opus")).is_ok());
    for bad in ["../x", "/abs/x", "a/../../x", "", "."] {
        assert!(join_inside(base, Path::new(bad)).is_err(), "{bad:?}");
    }
}
