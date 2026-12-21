//! The countries that have their own chart. Deezer's chart API ignores the
//! country, but the account "Deezer Charts" (user 637006841) keeps a daily
//! playlist of 100 tracks for each of them.

/// Deezer Charts' own account. Every playlist below belongs to it.
pub const CHARTS_USER: u64 = 637_006_841;
/// "Top Worldwide", for visitors without a country and countries without a playlist
pub const WORLDWIDE: u64 = 3_155_776_842;

pub struct Country {
    /// ISO 3166-1 alpha-2, upper case
    pub code: &'static str,
    pub name: &'static str,
    pub playlist: u64,
}

const fn country(code: &'static str, name: &'static str, playlist: u64) -> Country {
    Country {
        code,
        name,
        playlist,
    }
}

/// Sorted by name. Apple has a storefront for each of them.
pub const COUNTRIES: [Country; 68] = [
    country("DZ", "Algeria", 1_362_501_015),
    country("AR", "Argentina", 1_279_119_721),
    country("AU", "Australia", 1_313_616_925),
    country("AT", "Austria", 1_313_615_765),
    country("BE", "Belgium", 1_266_968_331),
    country("BO", "Bolivia", 1_362_495_515),
    country("BR", "Brazil", 1_111_141_961),
    country("BG", "Bulgaria", 1_362_494_565),
    country("CA", "Canada", 1_652_248_171),
    country("CL", "Chile", 1_279_119_121),
    country("CO", "Colombia", 1_116_188_451),
    country("CR", "Costa Rica", 1_313_618_455),
    country("HR", "Croatia", 1_266_971_131),
    country("CZ", "Czech Republic", 1_266_969_571),
    country("DK", "Denmark", 1_313_618_905),
    country("EC", "Ecuador", 1_362_501_235),
    country("EG", "Egypt", 1_362_501_615),
    country("SV", "El Salvador", 1_362_523_615),
    country("EE", "Estonia", 1_221_037_201),
    country("FI", "Finland", 1_221_034_071),
    country("FR", "France", 1_109_890_291),
    country("DE", "Germany", 1_111_143_121),
    country("GT", "Guatemala", 1_279_118_671),
    country("HN", "Honduras", 1_116_190_301),
    country("HU", "Hungary", 1_362_506_695),
    country("ID", "Indonesia", 1_116_188_761),
    country("IE", "Ireland", 1_313_619_455),
    country("IL", "Israel", 1_362_507_345),
    country("IT", "Italy", 1_116_187_241),
    country("CI", "Ivory Coast", 1_362_497_945),
    country("JM", "Jamaica", 1_362_508_575),
    country("JP", "Japan", 1_362_508_955),
    country("JO", "Jordan", 1_362_508_765),
    country("KE", "Kenya", 1_362_509_215),
    country("LV", "Latvia", 1_221_037_511),
    country("LB", "Lebanon", 1_362_511_155),
    country("LT", "Lithuania", 1_221_037_371),
    country("MY", "Malaysia", 1_362_515_675),
    country("MX", "Mexico", 1_111_142_361),
    country("MA", "Morocco", 1_362_512_715),
    country("NL", "Netherlands", 1_266_971_851),
    country("NG", "Nigeria", 1_362_516_565),
    country("NO", "Norway", 1_313_619_885),
    country("PY", "Paraguay", 1_362_520_135),
    country("PE", "Peru", 1_362_518_525),
    country("PH", "Philippines", 1_362_518_895),
    country("PL", "Poland", 1_266_972_311),
    country("PT", "Portugal", 1_362_519_755),
    country("RO", "Romania", 1_279_117_071),
    country("SA", "Saudi Arabia", 1_362_521_285),
    country("SN", "Senegal", 1_362_523_075),
    country("RS", "Serbia", 1_266_972_981),
    country("SG", "Singapore", 1_313_620_765),
    country("SK", "Slovakia", 1_266_973_701),
    country("SI", "Slovenia", 1_362_522_355),
    country("ZA", "South Africa", 1_362_528_775),
    country("KR", "South Korea", 1_362_510_315),
    country("ES", "Spain", 1_116_190_041),
    country("SE", "Sweden", 1_313_620_305),
    country("CH", "Switzerland", 1_313_617_925),
    country("TH", "Thailand", 1_362_524_475),
    country("TN", "Tunisia", 1_362_525_375),
    country("TR", "Turkey", 1_116_189_071),
    country("UA", "Ukraine", 1_362_526_495),
    country("AE", "United Arab Emirates", 1_362_491_345),
    country("GB", "United Kingdom", 1_111_142_221),
    country("US", "United States", 1_313_621_735),
    country("VE", "Venezuela", 1_362_527_605),
];

/// Two ASCII letters, upper case, or `None`. The country may still have no chart.
pub fn code(text: &str) -> Option<String> {
    let valid = text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_alphabetic());
    valid.then(|| text.to_ascii_uppercase())
}

/// What a person may choose in the settings: nothing, or a country with a chart.
pub fn chosen(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some(String::new());
    }
    code(text).filter(|code| find(code).is_some())
}

pub fn find(code: &str) -> Option<&'static Country> {
    COUNTRIES.iter().find(|country| country.code == code)
}

/// The playlist for a country, or the worldwide one.
pub fn playlist(code: &str) -> u64 {
    find(code).map_or(WORLDWIDE, |country| country.playlist)
}

/// Apple's storefront for new releases: the country's, else the United States'.
pub fn storefront(code: &str) -> String {
    find(code)
        .map_or("us", |country| country.code)
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countries_are_sorted_and_unique() {
        let names: Vec<_> = COUNTRIES.iter().map(|country| country.name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
        let mut playlists: Vec<_> = COUNTRIES.iter().map(|country| country.playlist).collect();
        playlists.sort_unstable();
        playlists.dedup();
        assert_eq!(playlists.len(), COUNTRIES.len());
        assert!(
            COUNTRIES
                .iter()
                .all(|c| code(c.code).as_deref() == Some(c.code))
        );
    }

    #[test]
    fn every_playlist_is_one_of_deezer_charts() {
        // Recorded from /user/637006841/playlists on 2026-12-21
        let recorded: serde_json::Value =
            serde_json::from_str(include_str!("../tests/charts_playlists.json")).unwrap();
        let owned = |id: u64| {
            recorded["data"].as_array().unwrap().iter().any(|list| {
                list["id"] == id
                    && list["creator"]["id"] == CHARTS_USER
                    && list["title"].as_str().unwrap().starts_with("Top ")
            })
        };
        assert!(owned(WORLDWIDE));
        for country in &COUNTRIES {
            assert!(owned(country.playlist), "{}", country.name);
        }
    }

    #[test]
    fn unknown_countries_get_the_worldwide_chart() {
        assert_eq!(code("nl").as_deref(), Some("NL"));
        for bad in ["", "n", "nld", "n1", "ñl", "N-"] {
            assert_eq!(code(bad), None, "{bad}");
        }
        assert_eq!(playlist("NL"), 1_266_971_851);
        assert_eq!(playlist("ZZ"), WORLDWIDE);
        assert_eq!(storefront("NL"), "nl");
        assert_eq!(storefront("ZZ"), "us");
    }
}
