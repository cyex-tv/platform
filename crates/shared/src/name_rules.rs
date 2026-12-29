//! What emote names may be made of (ADR 0071): letters of any script, digits of any script and a
//! short list of symbols. Applies to new names only: uploads, renames, names in a set (aliases)
//! and imports. Staff can switch single scripts off at runtime; a name with a letter of a switched
//! off script is refused, names already stored stay.
//!
//! - A **letter** is a character of general category L that belongs to a script. Letters of the
//!   Common script (modifier letters that look like quotes or accents) are refused, unless their
//!   script extensions name real scripts (the Japanese long vowel mark `ー` counts as Hiragana and
//!   Katakana).
//! - A **digit** is a decimal digit (`Nd`) of any script.
//! - A **combining mark** (`M`) is allowed only right after a letter, or after a mark that
//!   follows one (`में`: a vowel sign, then a nasal sign).
//! - The **symbols** are exactly [`SYMBOLS`].
//! - A name that reads as a Twitch cheer code ([`is_cheer_code`]) is refused: typed in chat it
//!   spends Bits.
//!
//! Everything else is refused: spaces, emoji and other pictographs, other punctuation and
//! symbols, control and hidden characters. The website mirrors this in `rules.ts` (`nameProblem`)
//! with `\p{Script_Extensions=…}` classes.

use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};
use unicode_script::{Script, UnicodeScript};

/// The symbols a name may use, besides letters and digits.
pub const SYMBOLS: &str = "_-.:;!?'()<>=+*&#^~";

/// Twitch's own cheer words, in lower case: one of them followed by a number (`Cheer500`) sends
/// that many Bits.
pub const CHEER_PREFIXES: &[&str] = &[
    "4head",
    "anon",
    "bday",
    "biblethump",
    "bitboss",
    "charity",
    "cheer",
    "cheerwhal",
    "corgo",
    "dansgame",
    "doodlecheer",
    "elegiggle",
    "failfish",
    "frankerz",
    "goal",
    "heyguys",
    "holidaycheer",
    "kappa",
    "kreygasm",
    "mrdestructoid",
    "muxy",
    "notlikethis",
    "party",
    "pjsalt",
    "pride",
    "ripcheer",
    "scoops",
    "seemsgood",
    "shamrock",
    "showlove",
    "streamlabs",
    "swiftrage",
    "trihard",
    "uni",
    "vohiyo",
];

/// Whether Twitch reads `name` as a cheer, in any case: a number after one of [`CHEER_PREFIXES`],
/// or after any word that ends in `cheer`. A channel's own cheers are called that, its prefix
/// before it (`bobrossCheer5000`).
pub fn is_cheer_code(name: &str) -> bool {
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let ends_in_cheer = word
        .len()
        .checked_sub("cheer".len())
        .and_then(|at| word.get(at..))
        .is_some_and(|end| end.eq_ignore_ascii_case("cheer"));
    word.len() < name.len()
        && (ends_in_cheer || CHEER_PREFIXES.iter().any(|p| p.eq_ignore_ascii_case(word)))
}

/// A script staff can switch on and off, with a stable `id` (stored and sent over the API), the
/// name shown, and a few letters to show what it looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameScript {
    pub id: &'static str,
    pub name: &'static str,
    pub sample: &'static str,
    /// The Unicode scripts it covers; empty for [`OTHER`], every script not listed elsewhere.
    pub(crate) scripts: &'static [Script],
}

/// The id of the entry covering every script without its own entry.
pub const OTHER: &str = "other";

const fn s(
    id: &'static str,
    name: &'static str,
    sample: &'static str,
    scripts: &'static [Script],
) -> NameScript {
    NameScript {
        id,
        name,
        sample,
        scripts,
    }
}

/// Every script that can be switched, in the order the admin page lists them. Ids never change
/// meaning; new ones are only added.
pub const SCRIPTS: &[NameScript] = &[
    s("latin", "Latin", "Aa Ñ ß", &[Script::Latin]),
    s("cyrillic", "Cyrillic", "Жж Яя", &[Script::Cyrillic]),
    s("greek", "Greek", "Ωω λ", &[Script::Greek]),
    s("armenian", "Armenian", "Աա Ֆ", &[Script::Armenian]),
    s("georgian", "Georgian", "ა ბ გ", &[Script::Georgian]),
    s("hebrew", "Hebrew", "א ב ג", &[Script::Hebrew]),
    s("arabic", "Arabic", "ا ب ج", &[Script::Arabic]),
    s("syriac", "Syriac", "ܐ ܒ ܓ", &[Script::Syriac]),
    s("thaana", "Thaana", "ހ ށ ނ", &[Script::Thaana]),
    s("devanagari", "Devanagari", "क ख ग", &[Script::Devanagari]),
    s("bengali", "Bengali", "ক খ গ", &[Script::Bengali]),
    s("gurmukhi", "Gurmukhi", "ਕ ਖ ਗ", &[Script::Gurmukhi]),
    s("gujarati", "Gujarati", "ક ખ ગ", &[Script::Gujarati]),
    s("oriya", "Odia", "କ ଖ ଗ", &[Script::Oriya]),
    s("tamil", "Tamil", "க ங ச", &[Script::Tamil]),
    s("telugu", "Telugu", "క ఖ గ", &[Script::Telugu]),
    s("kannada", "Kannada", "ಕ ಖ ಗ", &[Script::Kannada]),
    s("malayalam", "Malayalam", "ക ഖ ഗ", &[Script::Malayalam]),
    s("sinhala", "Sinhala", "ක ඛ ග", &[Script::Sinhala]),
    s("thai", "Thai", "ก ข ค", &[Script::Thai]),
    s("lao", "Lao", "ກ ຂ ຄ", &[Script::Lao]),
    s("tibetan", "Tibetan", "ཀ ཁ ག", &[Script::Tibetan]),
    s("myanmar", "Myanmar", "က ခ ဂ", &[Script::Myanmar]),
    s("khmer", "Khmer", "ក ខ គ", &[Script::Khmer]),
    s("ethiopic", "Ethiopic", "ሀ ለ ሐ", &[Script::Ethiopic]),
    s("mongolian", "Mongolian", "ᠠ ᠡ ᠢ", &[Script::Mongolian]),
    s("han", "Han (Chinese)", "汉 字 漢", &[Script::Han]),
    s("hiragana", "Hiragana", "あ い う", &[Script::Hiragana]),
    s("katakana", "Katakana", "ア イ ウ", &[Script::Katakana]),
    s("bopomofo", "Bopomofo", "ㄅ ㄆ ㄇ", &[Script::Bopomofo]),
    s("hangul", "Hangul (Korean)", "한 글 가", &[Script::Hangul]),
    s(OTHER, "Other scripts", "ᏣᎳᎩ ᐃᓄ", &[]),
];

/// The entry for a script id.
pub fn script(id: &str) -> Option<&'static NameScript> {
    SCRIPTS.iter().find(|s| s.id == id)
}

/// Why a name is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Empty or over 100 characters.
    Length,
    /// A character outside the rule.
    Character(char),
    /// A combining mark with no letter before it.
    LoneMark,
    /// A Twitch cheer code ([`is_cheer_code`]).
    CheerCode,
    /// A letter (or digit or mark) of a script that is switched off; holds its entry.
    ScriptOff(&'static NameScript),
}

impl Problem {
    /// The message people see.
    pub fn message(&self) -> String {
        match self {
            Self::Length => "Emote names must be 1 to 100 characters.".to_owned(),
            Self::Character(_) | Self::LoneMark => {
                format!("Names can use letters, digits and {}.", symbols_listed())
            }
            Self::CheerCode => {
                "Names like Cheer500 send Bits when they are typed in chat. Pick another one."
                    .to_owned()
            }
            Self::ScriptOff(script) => {
                format!("Names in {} are switched off for now.", script.name)
            }
        }
    }
}

/// `_ - . : ; ! ? ' ( ) < > = + * & # ^ ~`.
pub fn symbols_listed() -> String {
    let mut out = String::new();
    for (i, c) in SYMBOLS.chars().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// The script entries a character counts for. `None` for characters without a script of their
/// own (Common or Inherited, with no script extensions that name a real script).
fn entries_of(c: char) -> Option<Vec<&'static NameScript>> {
    let own = c.script();
    let scripts: Vec<Script> =
        if matches!(own, Script::Common | Script::Inherited | Script::Unknown) {
            let ext = c.script_extension();
            if ext.is_common() || ext.is_inherited() || ext.is_empty() {
                return None;
            }
            ext.iter().collect()
        } else {
            vec![own]
        };
    let mut out: Vec<&'static NameScript> = Vec::new();
    for sc in scripts {
        let entry = SCRIPTS
            .iter()
            .find(|e| e.scripts.contains(&sc))
            .or_else(|| script(OTHER))?;
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    Some(out)
}

/// The first entry of `entries` that is switched off, when all of them are (a character shared by
/// two scripts is refused only when both are off).
fn off_entry(
    entries: &[&'static NameScript],
    blocked: &[impl AsRef<str>],
) -> Option<&'static NameScript> {
    let off = |e: &&NameScript| blocked.iter().any(|b| b.as_ref() == e.id);
    if !entries.is_empty() && entries.iter().all(off) {
        entries.first().copied()
    } else {
        None
    }
}

/// Checks `name` against the rule with the scripts in `blocked` (ids) switched off. The first
/// problem found, in order: length, characters, a cheer code, then switched off scripts (so a name
/// with an emoji and a switched-off script is told about the emoji).
pub fn check(name: &str, blocked: &[impl AsRef<str>]) -> Result<(), Problem> {
    let len = name.chars().count();
    if len == 0 || len > 100 {
        return Err(Problem::Length);
    }
    let mut off: Option<&'static NameScript> = None;
    // Whether the previous character was a letter, or a mark that follows one.
    let mut after_letter = false;
    for c in name.chars() {
        let group = c.general_category_group();
        let entries = match group {
            GeneralCategoryGroup::Letter => {
                let Some(entries) = entries_of(c) else {
                    return Err(Problem::Character(c));
                };
                after_letter = true;
                Some(entries)
            }
            GeneralCategoryGroup::Mark => {
                if !after_letter {
                    return Err(Problem::LoneMark);
                }
                entries_of(c)
            }
            GeneralCategoryGroup::Number
                if c.general_category() == unicode_properties::GeneralCategory::DecimalNumber =>
            {
                after_letter = false;
                entries_of(c)
            }
            _ if SYMBOLS.contains(c) => {
                after_letter = false;
                None
            }
            _ => return Err(Problem::Character(c)),
        };
        if off.is_none()
            && let Some(entries) = entries
        {
            off = off_entry(&entries, blocked);
        }
    }
    if is_cheer_code(name) {
        return Err(Problem::CheerCode);
    }
    match off {
        Some(script) => Err(Problem::ScriptOff(script)),
        None => Ok(()),
    }
}

/// True if switching off `blocked` leaves at least one script on, and every id is known.
pub fn valid_blocked(blocked: &[impl AsRef<str>]) -> bool {
    blocked.iter().all(|b| script(b.as_ref()).is_some())
        && SCRIPTS
            .iter()
            .any(|s| !blocked.iter().any(|b| b.as_ref() == s.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [&str; 0] = [];

    fn ok(name: &str) {
        assert_eq!(check(name, &NONE), Ok(()), "{name}");
    }

    fn refused(name: &str) -> Problem {
        check(name, &NONE).expect_err(name)
    }

    #[test]
    fn letters_of_every_listed_script_pass() {
        for name in [
            "PogChamp",
            "Pepe123",
            "Ñandú",
            "Привет",
            "Ελλάδα",
            "Բարեւ",
            "გამარჯობა",
            "שלום",
            "مرحبا",
            "ܫܠܡܐ",
            "ދިވެހި",
            "नमस्ते",
            "में",
            "বাংলা",
            "ਪੰਜਾਬੀ",
            "ગુજરાતી",
            "ଓଡ଼ିଆ",
            "தமிழ்",
            "తెలుగు",
            "ಕನ್ನಡ",
            "മലയാളം",
            "සිංහල",
            "สวัสดี",
            "ລາວ",
            "བོད",
            "မြန်မာ",
            "ខ្មែរ",
            "ሰላም",
            "ᠮᠣᠩᠭᠣᠯ",
            "汉字",
            "ひらがな",
            "カタカナ",
            "ラーメン",
            "ㄅㄆㄇ",
            "한글",
            "ᏣᎳᎩ",
        ] {
            ok(name);
        }
    }

    #[test]
    fn mixed_scripts_digits_and_symbols_pass() {
        ok("Kappa_Привет-汉字");
        ok("٣٤٥abc");
        ok("१२३");
        ok("_-.:;!?'()<>=+*&#^~");
        ok("x".repeat(100).as_str());
    }

    #[test]
    fn cheer_codes_are_refused() {
        for name in [
            "Cheer500",
            "cheer1",
            "KAPPA100",
            "4Head25",
            "Uni1000000",
            // A channel's own.
            "xCheer500",
            "bobrossCheer5000",
            "BOBROSSCHEER1",
            "42cheer7",
            "Приветcheer1",
        ] {
            assert_eq!(refused(name), Problem::CheerCode, "{name}");
        }
        for name in [
            "Cheer",
            "Kappa",
            "bobrossCheer",
            "cheerleader",
            "cheerful2",
            "Cheer500x",
            "Cheer_500",
            "xKappa100",
            "Привет1",
            "500",
            "4Head",
        ] {
            ok(name);
        }
        for (i, prefix) in CHEER_PREFIXES.iter().enumerate() {
            assert_eq!(*prefix, prefix.to_ascii_lowercase());
            assert!(
                CHEER_PREFIXES[i + 1..].iter().all(|p| p > prefix),
                "{prefix}"
            );
        }
    }

    #[test]
    fn length_is_checked_first() {
        assert_eq!(refused(""), Problem::Length);
        assert_eq!(refused(&"x".repeat(101)), Problem::Length);
    }

    #[test]
    fn emoji_symbols_spaces_and_hidden_characters_are_refused() {
        for (name, bad) in [
            ("Kappa😀", '😀'),
            ("a b", ' '),
            ("a/b", '/'),
            ("a@b", '@'),
            ("a$b", '$'),
            ("a%b", '%'),
            ("a\"b", '"'),
            ("a,b", ','),
            ("a\u{200B}b", '\u{200B}'),
            ("a\u{202E}b", '\u{202E}'),
            ("a\tb", '\t'),
            ("a™", '™'),
            ("a★", '★'),
            ("a½", '½'),
            ("a²", '²'),
            ("aʹ", 'ʹ'),
            ("a’b", '’'),
            ("a。b", '。'),
        ] {
            assert_eq!(refused(name), Problem::Character(bad), "{name}");
        }
    }

    #[test]
    fn combining_marks_only_follow_a_letter() {
        ok("e\u{301}");
        ok("e\u{301}\u{302}");
        assert_eq!(refused("\u{301}a"), Problem::LoneMark);
        assert_eq!(refused("1\u{301}"), Problem::LoneMark);
        assert_eq!(refused("_\u{301}"), Problem::LoneMark);
    }

    #[test]
    fn a_switched_off_script_is_named() {
        let blocked = ["arabic"];
        let err = check("Kappaمرحبا", &blocked).unwrap_err();
        assert_eq!(err.message(), "Names in Arabic are switched off for now.");
        assert_eq!(check("Kappa", &blocked), Ok(()));
        // Arabic-Indic digits belong to Arabic.
        assert!(matches!(
            check("٣", &blocked),
            Err(Problem::ScriptOff(s)) if s.id == "arabic"
        ));
        // A character problem wins over a switched off script.
        assert_eq!(check("مرحبا😀", &blocked), Err(Problem::Character('😀')));
    }

    #[test]
    fn a_shared_character_is_off_only_when_all_its_scripts_are() {
        assert_eq!(check("ー", &["hiragana"]), Ok(()));
        assert!(check("ー", &["hiragana", "katakana"]).is_err());
        assert!(matches!(
            check("ᏣᎳᎩ", &[OTHER]),
            Err(Problem::ScriptOff(s)) if s.id == OTHER
        ));
    }

    #[test]
    fn the_message_lists_the_symbols() {
        assert_eq!(
            Problem::Character('😀').message(),
            "Names can use letters, digits and _ - . : ; ! ? ' ( ) < > = + * & # ^ ~."
        );
    }

    #[test]
    fn at_least_one_script_stays_on() {
        assert!(valid_blocked(&["latin", "arabic"]));
        assert!(valid_blocked(&NONE));
        assert!(!valid_blocked(&["klingon"]));
        let all: Vec<&str> = SCRIPTS.iter().map(|s| s.id).collect();
        assert!(!valid_blocked(&all));
        assert!(valid_blocked(&all[1..]));
    }

    #[test]
    fn ids_are_unique_and_samples_pass_their_own_script() {
        for (i, a) in SCRIPTS.iter().enumerate() {
            assert!(SCRIPTS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
            for word in a.sample.split(' ') {
                ok(word);
                assert!(
                    matches!(check(word, &[a.id]), Err(Problem::ScriptOff(s)) if s.id == a.id),
                    "{} {word}",
                    a.id
                );
            }
        }
    }
}
