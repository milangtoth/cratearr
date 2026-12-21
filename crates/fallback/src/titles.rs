//! Title comparison: ignores "(feat. …)", "Remastered 2011" and punctuation,
//! but keeps live, remix, cover and similar versions apart.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Words that do not change which recording a title means. A bracket or a
/// " - " part made only of these is dropped.
const NOISE: &[&str] = &[
    "remaster",
    "remastered",
    "remasterd",
    "digital",
    "digitally",
    "version",
    "deluxe",
    "edition",
    "expanded",
    "bonus",
    "track",
    "explicit",
    "anniversary",
    "special",
    "super",
    "collectors",
    "collector",
    "mono",
    "stereo",
    "original",
    "album",
    "clean",
    "reissue",
    "the",
    "th",
    "and",
];
const FEAT: &[&str] = &["feat", "ft", "featuring", "with", "prod"];

/// Words that mean another recording of the same song. The same word on both
/// sides is fine ("Live and Let Die").
const VARIANT_WORDS: &[&str] = &[
    "live",
    "remix",
    "rmx",
    "remixed",
    "cover",
    "karaoke",
    "instrumental",
    "acoustic",
    "nightcore",
    "slowed",
    "reverb",
    "demo",
    "8d",
    "unplugged",
    "tribute",
    "lofi",
    "extended",
    "bootleg",
    "mashup",
    "rework",
    "medley",
    "orchestral",
];
const VARIANT_PHRASES: &[&str] = &[
    "sped up",
    "speed up",
    "backing track",
    "made famous by",
    "originally performed",
    "in the style of",
    "radio edit",
    "single edit",
    "lullaby version",
    "piano version",
];

/// Lower case, accents folded for Latin letters, `&` as "and".
fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // Full-width forms and similar.
        let c = std::iter::once(c).nfkc().next().unwrap_or(c);
        let mut decomposed = std::iter::once(c).nfd();
        let first = decomposed.next().unwrap_or(c);
        // Only fold marks on ASCII letters; marks in kana or hangul matter.
        let kept = if first.is_ascii_alphabetic() && decomposed.all(is_combining_mark) {
            first
        } else {
            c
        };
        match kept {
            '&' => out.push_str(" and "),
            '’' | '‘' | '\'' | '`' | '´' => {}
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

fn all_noise(content: &str) -> bool {
    let words = words(content);
    if words.is_empty() {
        return false;
    }
    if FEAT.contains(&words[0]) {
        return true;
    }
    words
        .iter()
        .all(|w| NOISE.contains(w) || year_or_ordinal(w))
}

/// `2011`, `10th`, `1st`.
fn year_or_ordinal(word: &str) -> bool {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &word[digits.len()..];
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && ((suffix.is_empty() && digits.len() == 4) || matches!(suffix, "st" | "nd" | "rd" | "th"))
}

/// Removes noise brackets, noise " - " parts and a trailing "feat. …".
fn strip_noise(folded: &str) -> String {
    let mut out = String::new();
    let mut rest = folded;
    while let Some(open) = rest.find(['(', '[']) {
        let closer = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[open + 1..].find(closer) else {
            break;
        };
        let content = &rest[open + 1..open + 1 + len];
        out.push_str(&rest[..open]);
        out.push(' ');
        if !all_noise(content) {
            out.push_str(content);
            out.push(' ');
        }
        rest = &rest[open + 2 + len..];
    }
    out.push_str(rest);

    // " - Remastered 2011", " - feat. X": drop parts made of noise.
    let parts = split_dashes(&out);
    let mut kept = vec![parts[0]];
    kept.extend(parts[1..].iter().filter(|part| !all_noise(part)));
    let out = kept.join(" ");

    // A bare "feat. X" at the end.
    let tokens: Vec<&str> = out.split_whitespace().collect();
    let cut = tokens
        .iter()
        .skip(1)
        .position(|t| matches!(*t, "feat" | "feat." | "ft" | "ft." | "featuring"));
    match cut {
        Some(at) => tokens[..=at].join(" "),
        None => out,
    }
}

/// Splits at " - ", " – " and " — ".
fn split_dashes(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if matches!(c, '-' | '\u{2013}' | '\u{2014}')
            && text[..i].ends_with(' ')
            && text[i + c.len_utf8()..].starts_with(' ')
        {
            parts.push(&text[start..i]);
            start = i + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

/// The comparable form of a title: letters and digits of any script, single spaces.
pub fn normalize(title: &str) -> String {
    let folded = fold(title);
    let stripped = strip_noise(&folded);
    let result = words(&stripped).join(" ");
    if result.is_empty() {
        // Nothing but symbols or emoji: compare those.
        return folded.chars().filter(|c| !c.is_whitespace()).collect();
    }
    result
}

/// Each variant word or phrase in a title, sorted.
pub fn variants(title: &str) -> Vec<&'static str> {
    let folded = fold(title);
    let text = words(&folded).join(" ");
    let padded = format!(" {text} ");
    let mut found: Vec<&'static str> = VARIANT_PHRASES
        .iter()
        .filter(|phrase| padded.contains(&format!(" {phrase} ")))
        .copied()
        .collect();
    for word in words(&text) {
        if let Some(known) = VARIANT_WORDS.iter().find(|v| **v == word) {
            found.push(known);
        }
    }
    found.sort_unstable();
    found
}

/// Variant words that one title has and the other lacks (or has a different
/// number of). Empty means the same version.
pub fn variant_diff(wanted: &str, found: &str) -> Vec<&'static str> {
    let (mut a, b) = (variants(wanted), variants(found));
    let mut diff = Vec::new();
    for word in b {
        if let Some(i) = a.iter().position(|w| *w == word) {
            a.remove(i);
        } else {
            diff.push(word);
        }
    }
    diff.extend(a);
    diff.sort_unstable();
    diff.dedup();
    diff
}

/// 0.0 to 1.0, Levenshtein on normalized titles.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (normalize(a), normalize(b));
    let plain = ratio(&a, &b);
    // "AC/DC" and "ACDC", "Hip Hop" and "Hiphop".
    let packed = ratio(&a.replace(' ', ""), &b.replace(' ', ""));
    plain.max(packed)
}

fn ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.0;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current.push(
                (previous[j] + cost)
                    .min(previous[j + 1] + 1)
                    .min(current[j] + 1),
            );
        }
        previous = current;
    }
    1.0 - previous[b.len()] as f64 / longest as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_features_remasters_and_punctuation() {
        for (a, b) in [
            ("Get Lucky (feat. Pharrell Williams)", "Get Lucky"),
            ("Get Lucky feat. Pharrell Williams", "Get Lucky"),
            ("Get Lucky [ft. Nile Rodgers]", "get lucky"),
            ("Hey Jude (Remastered 2015)", "Hey Jude"),
            ("Hey Jude - 2015 Remaster", "Hey Jude"),
            ("Hey Jude - Remastered 2011", "Hey Jude"),
            ("Hey Jude (Remastered)", "Hey Jude"),
            ("Don't Stop Believin'", "Dont Stop Believin"),
            (
                "Harder, Better, Faster, Stronger",
                "Harder Better Faster Stronger",
            ),
            ("Rock & Roll", "Rock and Roll"),
            ("Aéro Dynamik", "Aero Dynamik"),
            ("Discovery (Deluxe Edition)", "Discovery"),
            ("Song (Album Version)", "Song"),
            ("Discovery (10th Anniversary Edition)", "Discovery"),
            ("Discovery (25th Anniversary Deluxe)", "Discovery"),
        ] {
            assert!(similarity(a, b) > 0.97, "{a} vs {b}: {}", similarity(a, b));
        }
    }

    #[test]
    fn keeps_other_versions_apart() {
        for (a, b) in [
            ("Hey Jude", "Hey Jude (Live)"),
            ("Hey Jude", "Hey Jude (Live at Wembley)"),
            ("Hey Jude", "Hey Jude - Remix"),
            ("Hey Jude", "Hey Jude (Cover)"),
            ("Hey Jude", "Hey Jude (Karaoke Version)"),
            ("Hey Jude", "Hey Jude (Sped Up)"),
            ("Hey Jude", "Hey Jude (Instrumental)"),
            ("Hey Jude", "Hey Jude (Acoustic)"),
        ] {
            assert!(!variant_diff(a, b).is_empty(), "{a} vs {b}");
            assert!(!variant_diff(b, a).is_empty(), "{b} vs {a}");
        }
        assert!(variant_diff("Live and Let Die", "Live and Let Die").is_empty());
        assert!(variant_diff("Hey Jude (Live)", "Hey Jude - Live").is_empty());
        assert!(variant_diff("Hey Jude (Remastered 2015)", "Hey Jude").is_empty());
        assert!(similarity("Hey Jude", "Hey Jude (Live)") < 0.85);
    }

    #[test]
    fn works_without_latin_letters() {
        assert_eq!(normalize("夜に駆ける"), "夜に駆ける");
        assert!(similarity("夜に駆ける", "夜に駆ける (feat. Ayase)") > 0.97);
        assert!(similarity("Привет, мир!", "привет мир") > 0.97);
        assert!(similarity("夜に駆ける", "群青") < 0.5);
        // Dakuten matter.
        assert!(similarity("が", "か") < 0.5);
    }

    #[test]
    fn symbols_and_emoji_only_titles() {
        assert!(similarity("🎵🎶", "🎵🎶") > 0.99);
        assert!(similarity("🎵🎶", "🔥") < 0.5);
        assert_eq!(similarity("", ""), 1.0);
        assert!(similarity("!!!", "???") < 0.5);
    }
}
