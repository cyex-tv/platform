//! Hints for the review queue (ADR 0046): the country an emote was uploaded from (Cloudflare's
//! `CF-IPCountry`, never the IP), the region that country is in, and the main writing system of
//! the emote's name and tags. Staff only; nothing here is shown to anyone else.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A country code as stored: Cloudflare's `CF-IPCountry` value when it is two ASCII letters
/// (upper-cased). `XX` (unknown), `T1` (Tor), empty and anything else malformed give `None`.
pub fn parse_country(raw: &str) -> Option<String> {
    let code = raw.trim();
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let code = code.to_ascii_uppercase();
    (code != "XX").then_some(code)
}

/// Where in the world an upload came from, by its country. `Unknown` when no country was
/// recorded (uploads from before this was stored, imports, or Cloudflare didn't say).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UploadRegion {
    Europe,
    /// Russia, Belarus, Ukraine, Kazakhstan and the other former Soviet states outside the EU.
    Cis,
    MiddleEastNorthAfrica,
    SubSaharanAfrica,
    NorthAmerica,
    /// Mexico, Central and South America and the Caribbean.
    LatinAmerica,
    SouthAsia,
    EastAsia,
    SoutheastAsia,
    Oceania,
    /// A country in none of the others (Antarctica and the like).
    Other,
    Unknown,
}

impl UploadRegion {
    /// Every region, in the order the queue lists them.
    pub const ALL: [Self; 12] = [
        Self::Europe,
        Self::Cis,
        Self::MiddleEastNorthAfrica,
        Self::SubSaharanAfrica,
        Self::NorthAmerica,
        Self::LatinAmerica,
        Self::SouthAsia,
        Self::EastAsia,
        Self::SoutheastAsia,
        Self::Oceania,
        Self::Other,
        Self::Unknown,
    ];

    /// The name GraphQL gives it, as facet keys spell it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Europe => "EUROPE",
            Self::Cis => "CIS",
            Self::MiddleEastNorthAfrica => "MIDDLE_EAST_NORTH_AFRICA",
            Self::SubSaharanAfrica => "SUB_SAHARAN_AFRICA",
            Self::NorthAmerica => "NORTH_AMERICA",
            Self::LatinAmerica => "LATIN_AMERICA",
            Self::SouthAsia => "SOUTH_ASIA",
            Self::EastAsia => "EAST_ASIA",
            Self::SoutheastAsia => "SOUTHEAST_ASIA",
            Self::Oceania => "OCEANIA",
            Self::Other => "OTHER",
            Self::Unknown => "UNKNOWN",
        }
    }

    /// The region of a stored country code (`None`: [`UploadRegion::Unknown`]).
    pub fn of(country: Option<&str>) -> Self {
        let Some(code) = country else {
            return Self::Unknown;
        };
        REGIONS
            .iter()
            .find(|(_, codes)| codes.contains(&code))
            .map_or(Self::Other, |(region, _)| *region)
    }

    /// The country codes in this region (empty for `Other` and `Unknown`, which are "none of
    /// these" and "no country").
    pub fn countries(self) -> &'static [&'static str] {
        REGIONS
            .iter()
            .find(|(r, _)| *r == self)
            .map_or(&[], |(_, codes)| codes)
    }
}

/// The fixed region table (ISO 3166-1 alpha-2). A code in none of them is `Other`.
const REGIONS: &[(UploadRegion, &[&str])] = &[
    (
        UploadRegion::Europe,
        &[
            "AD", "AL", "AT", "AX", "BA", "BE", "BG", "CH", "CY", "CZ", "DE", "DK", "EE", "ES",
            "FI", "FO", "FR", "GB", "GG", "GI", "GR", "HR", "HU", "IE", "IM", "IS", "IT", "JE",
            "LI", "LT", "LU", "LV", "MC", "ME", "MK", "MT", "NL", "NO", "PL", "PT", "RO", "RS",
            "SE", "SI", "SJ", "SK", "SM", "VA", "XK",
        ],
    ),
    (
        UploadRegion::Cis,
        &[
            "AM", "AZ", "BY", "GE", "KG", "KZ", "MD", "RU", "TJ", "TM", "UA", "UZ",
        ],
    ),
    (
        UploadRegion::MiddleEastNorthAfrica,
        &[
            "AE", "BH", "DZ", "EG", "EH", "IL", "IQ", "IR", "JO", "KW", "LB", "LY", "MA", "OM",
            "PS", "QA", "SA", "SD", "SY", "TN", "TR", "YE",
        ],
    ),
    (
        UploadRegion::SubSaharanAfrica,
        &[
            "AO", "BF", "BI", "BJ", "BW", "CD", "CF", "CG", "CI", "CM", "CV", "DJ", "ER", "ET",
            "GA", "GH", "GM", "GN", "GQ", "GW", "KE", "KM", "LR", "LS", "MG", "ML", "MR", "MU",
            "MW", "MZ", "NA", "NE", "NG", "RE", "RW", "SC", "SH", "SL", "SN", "SO", "SS", "ST",
            "SZ", "TD", "TG", "TZ", "UG", "YT", "ZA", "ZM", "ZW",
        ],
    ),
    (
        UploadRegion::NorthAmerica,
        &["BM", "CA", "GL", "PM", "UM", "US"],
    ),
    (
        UploadRegion::LatinAmerica,
        &[
            "AG", "AI", "AR", "AW", "BB", "BL", "BO", "BQ", "BR", "BS", "BZ", "CL", "CO", "CR",
            "CU", "CW", "DM", "DO", "EC", "FK", "GD", "GF", "GP", "GT", "GY", "HN", "HT", "JM",
            "KN", "KY", "LC", "MF", "MQ", "MS", "MX", "NI", "PA", "PE", "PR", "PY", "SR", "SV",
            "SX", "TC", "TT", "UY", "VC", "VE", "VG", "VI",
        ],
    ),
    (
        UploadRegion::SouthAsia,
        &["AF", "BD", "BT", "IN", "LK", "MV", "NP", "PK"],
    ),
    (
        UploadRegion::EastAsia,
        &["CN", "HK", "JP", "KP", "KR", "MN", "MO", "TW"],
    ),
    (
        UploadRegion::SoutheastAsia,
        &[
            "BN", "ID", "KH", "LA", "MM", "MY", "PH", "SG", "TH", "TL", "VN",
        ],
    ),
    (
        UploadRegion::Oceania,
        &[
            "AS", "AU", "CC", "CK", "CX", "FJ", "FM", "GU", "KI", "MH", "MP", "NC", "NF", "NR",
            "NU", "NZ", "PF", "PG", "PN", "PW", "SB", "TK", "TO", "TV", "VU", "WF", "WS",
        ],
    ),
];

/// The main writing system of an emote's name and tags. `Latin` also stands for "no letters at
/// all" (digits and symbols only).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NameScript {
    #[default]
    Latin,
    Cyrillic,
    Arabic,
    Hebrew,
    Greek,
    /// Han characters with no kana or hangul next to them.
    Chinese,
    /// Any kana (with or without Han characters).
    Japanese,
    /// Any hangul (with or without Han characters).
    Korean,
    Thai,
    Devanagari,
    /// Letters of any other script.
    Other,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown name script: {0}")]
pub struct UnknownNameScript(pub String);

impl NameScript {
    /// Every script, in the order the queue lists them.
    pub const ALL: [Self; 11] = [
        Self::Latin,
        Self::Cyrillic,
        Self::Arabic,
        Self::Hebrew,
        Self::Greek,
        Self::Chinese,
        Self::Japanese,
        Self::Korean,
        Self::Thai,
        Self::Devanagari,
        Self::Other,
    ];

    /// As stored (`emotes.name_script`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Latin => "latin",
            Self::Cyrillic => "cyrillic",
            Self::Arabic => "arabic",
            Self::Hebrew => "hebrew",
            Self::Greek => "greek",
            Self::Chinese => "chinese",
            Self::Japanese => "japanese",
            Self::Korean => "korean",
            Self::Thai => "thai",
            Self::Devanagari => "devanagari",
            Self::Other => "other",
        }
    }

    /// The name GraphQL gives it, as facet keys spell it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Latin => "LATIN",
            Self::Cyrillic => "CYRILLIC",
            Self::Arabic => "ARABIC",
            Self::Hebrew => "HEBREW",
            Self::Greek => "GREEK",
            Self::Chinese => "CHINESE",
            Self::Japanese => "JAPANESE",
            Self::Korean => "KOREAN",
            Self::Thai => "THAI",
            Self::Devanagari => "DEVANAGARI",
            Self::Other => "OTHER",
        }
    }

    /// The main script of `name` and `tags` together: the non-Latin script with the most letters
    /// when there is any (so a Cyrillic tag on a Latin name counts), else `Latin`. Digits, `_`,
    /// `-`, marks and symbols don't count. Ties go to the earlier script in [`NameScript::ALL`].
    pub fn of<S: AsRef<str>>(name: &str, tags: &[S]) -> Self {
        let mut n = Counts::default();
        for text in std::iter::once(name).chain(tags.iter().map(AsRef::as_ref)) {
            for c in text.chars() {
                n.add(c);
            }
        }
        let han_japanese = n.kana > 0;
        let han_korean = !han_japanese && n.hangul > 0;
        let candidates = [
            (Self::Cyrillic, n.cyrillic),
            (Self::Arabic, n.arabic),
            (Self::Hebrew, n.hebrew),
            (Self::Greek, n.greek),
            (
                Self::Chinese,
                if han_japanese || han_korean { 0 } else { n.han },
            ),
            (
                Self::Japanese,
                n.kana + if han_japanese { n.han } else { 0 },
            ),
            (Self::Korean, n.hangul + if han_korean { n.han } else { 0 }),
            (Self::Thai, n.thai),
            (Self::Devanagari, n.devanagari),
            (Self::Other, n.other),
        ];
        let mut best = (Self::Latin, 0usize);
        for (script, count) in candidates {
            if count > best.1 {
                best = (script, count);
            }
        }
        best.0
    }
}

impl FromStr for NameScript {
    type Err = UnknownNameScript;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|v| v.as_str() == s)
            .ok_or_else(|| UnknownNameScript(s.to_owned()))
    }
}

/// Letters per script.
#[derive(Default)]
struct Counts {
    cyrillic: usize,
    arabic: usize,
    hebrew: usize,
    greek: usize,
    han: usize,
    kana: usize,
    hangul: usize,
    thai: usize,
    devanagari: usize,
    other: usize,
}

impl Counts {
    fn add(&mut self, c: char) {
        let slot = match u32::from(c) {
            // Latin (Basic, Latin-1, Extended A/B, IPA, Extended Additional and the rest).
            0x0041..=0x005A
            | 0x0061..=0x007A
            | 0x00C0..=0x024F
            | 0x0250..=0x02AF
            | 0x1E00..=0x1EFF
            | 0x2C60..=0x2C7F
            | 0xA720..=0xA7FF
            | 0xAB30..=0xAB6F
            | 0xFF21..=0xFF3A
            | 0xFF41..=0xFF5A => return,
            0x0370..=0x03FF | 0x1F00..=0x1FFF => &mut self.greek,
            0x0400..=0x052F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => {
                &mut self.cyrillic
            }
            0x0590..=0x05FF | 0xFB1D..=0xFB4F => &mut self.hebrew,
            0x0600..=0x06FF
            | 0x0750..=0x077F
            | 0x08A0..=0x08FF
            | 0xFB50..=0xFDFF
            | 0xFE70..=0xFEFF => &mut self.arabic,
            0x0900..=0x097F | 0xA8E0..=0xA8FF => &mut self.devanagari,
            0x0E00..=0x0E7F => &mut self.thai,
            0x1100..=0x11FF
            | 0x3130..=0x318F
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xFFA0..=0xFFDC => &mut self.hangul,
            0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F | 0x1B000..=0x1B16F => {
                &mut self.kana
            }
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3134F => {
                &mut self.han
            }
            _ if c.is_alphabetic() => &mut self.other,
            _ => return,
        };
        // Only letters count: marks, digits and punctuation inside a script's block don't.
        if c.is_alphabetic() {
            *slot += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [&str; 0] = [];

    #[test]
    fn countries_are_two_letters_and_known() {
        assert_eq!(parse_country("de"), Some("DE".into()));
        assert_eq!(parse_country(" RU "), Some("RU".into()));
        assert_eq!(parse_country("XX"), None);
        assert_eq!(parse_country("xx"), None);
        assert_eq!(parse_country("T1"), None);
        assert_eq!(parse_country(""), None);
        assert_eq!(parse_country("DEU"), None);
        assert_eq!(parse_country("D"), None);
        assert_eq!(parse_country("Dé"), None);
        assert_eq!(parse_country("1A"), None);
    }

    #[test]
    fn regions_come_from_the_table() {
        assert_eq!(UploadRegion::of(Some("DE")), UploadRegion::Europe);
        assert_eq!(UploadRegion::of(Some("RU")), UploadRegion::Cis);
        assert_eq!(UploadRegion::of(Some("UA")), UploadRegion::Cis);
        assert_eq!(UploadRegion::of(Some("KZ")), UploadRegion::Cis);
        assert_eq!(
            UploadRegion::of(Some("SA")),
            UploadRegion::MiddleEastNorthAfrica
        );
        assert_eq!(UploadRegion::of(Some("NG")), UploadRegion::SubSaharanAfrica);
        assert_eq!(UploadRegion::of(Some("US")), UploadRegion::NorthAmerica);
        assert_eq!(UploadRegion::of(Some("BR")), UploadRegion::LatinAmerica);
        assert_eq!(UploadRegion::of(Some("IN")), UploadRegion::SouthAsia);
        assert_eq!(UploadRegion::of(Some("JP")), UploadRegion::EastAsia);
        assert_eq!(UploadRegion::of(Some("PH")), UploadRegion::SoutheastAsia);
        assert_eq!(UploadRegion::of(Some("AU")), UploadRegion::Oceania);
        assert_eq!(UploadRegion::of(Some("AQ")), UploadRegion::Other);
        assert_eq!(UploadRegion::of(None), UploadRegion::Unknown);
        assert!(UploadRegion::Other.countries().is_empty());
        assert!(UploadRegion::Cis.countries().contains(&"BY"));
    }

    #[test]
    fn no_country_is_in_two_regions() {
        let mut seen = std::collections::HashSet::new();
        for (_, codes) in REGIONS {
            for code in *codes {
                assert!(seen.insert(*code), "{code} twice");
                assert!(parse_country(code).as_deref() == Some(*code), "{code}");
            }
        }
    }

    #[test]
    fn scripts_are_detected() {
        assert_eq!(NameScript::of("KEKW", &NONE), NameScript::Latin);
        assert_eq!(NameScript::of("123", &NONE), NameScript::Latin);
        assert_eq!(NameScript::of("héllo", &NONE), NameScript::Latin);
        assert_eq!(NameScript::of("Кек", &NONE), NameScript::Cyrillic);
        assert_eq!(NameScript::of("pepe", &["смех"]), NameScript::Cyrillic);
        assert_eq!(NameScript::of("ضحك", &NONE), NameScript::Arabic);
        assert_eq!(NameScript::of("שלום", &NONE), NameScript::Hebrew);
        assert_eq!(NameScript::of("γεια", &NONE), NameScript::Greek);
        assert_eq!(NameScript::of("笑", &NONE), NameScript::Chinese);
        assert_eq!(NameScript::of("笑う", &NONE), NameScript::Japanese);
        assert_eq!(NameScript::of("ｳｹﾙ", &NONE), NameScript::Japanese);
        assert_eq!(NameScript::of("웃겨", &NONE), NameScript::Korean);
        assert_eq!(NameScript::of("ㅋㅋ", &NONE), NameScript::Korean);
        assert_eq!(NameScript::of("ขำ", &NONE), NameScript::Thai);
        assert_eq!(NameScript::of("हँसी", &NONE), NameScript::Devanagari);
        assert_eq!(NameScript::of("ሰላም", &NONE), NameScript::Other);
        // The script with the most letters wins among the non-Latin ones.
        assert_eq!(NameScript::of("ab", &["я", "γεια"]), NameScript::Greek);
        // Emoji and digits are not letters.
        assert_eq!(NameScript::of("x", &["😀", "٣"]), NameScript::Latin);
    }

    #[test]
    fn scripts_round_trip() {
        for s in NameScript::ALL {
            assert_eq!(s.as_str().parse::<NameScript>(), Ok(s));
        }
        assert!("klingon".parse::<NameScript>().is_err());
    }
}
