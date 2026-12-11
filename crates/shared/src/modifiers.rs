//! Emote modifiers: an emote name followed by one to three short codes, each after a `+`
//! (`KEKW+w`, `catJAM+f+rb`), change how the emote is drawn in chat. The table here is the
//! contract the API serves (`emoteModifiers`) and clients carry as a fallback; how each one looks
//! is up to the client.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Codes one emote takes at most; more and the word stays plain text.
pub const MAX_CODES: usize = 3;
/// Modified emotes one message shows at most; past that they show as normal emotes.
pub const MAX_PER_MESSAGE: usize = 8;

/// One modifier: its code, its name and whether it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
#[cfg_attr(feature = "graphql", graphql(name = "EmoteModifier"))]
pub struct Modifier {
    /// Lowercase, case-sensitive: `w`, `f`, `rb`.
    pub code: &'static str,
    /// What people see: "Wide", "Flip".
    pub name: &'static str,
    /// Whether it animates. Moving ones are left off under reduced motion and when the channel's
    /// `modifiers` setting is `still`.
    pub moving: bool,
}

const fn m(code: &'static str, name: &'static str, moving: bool) -> Modifier {
    Modifier { code, name, moving }
}

/// Every modifier, in the order they are listed to people.
pub const MODIFIERS: [Modifier; 10] = [
    m("w", "Wide", false),
    m("t", "Tall", false),
    m("f", "Flip", false),
    m("fv", "Flip vertically", false),
    m("sm", "Small", false),
    m("g", "Ghost", false),
    m("o", "Over", false),
    m("s", "Spin", true),
    m("sh", "Shake", true),
    m("rb", "Rainbow", true),
];

/// The modifier with this code (exact, case-sensitive).
pub fn find(code: &str) -> Option<&'static Modifier> {
    MODIFIERS.iter().find(|m| m.code == code)
}

/// Splits a chat word into its base name and modifiers: `KEKW+w+f` is `("KEKW", [Wide, Flip])`.
/// `None` (plain text) when there is no `+`, the base or any code is empty (`+w`, `KEKW+`,
/// `a++w`), a code is unknown, the word has whitespace, or more than [`MAX_CODES`] different codes
/// remain. A repeated code counts once. Whether the base is an emote in that chat is the
/// client's check.
pub fn parse_token(token: &str) -> Option<(&str, Vec<&'static Modifier>)> {
    if token.chars().any(char::is_whitespace) {
        return None;
    }
    let (base, rest) = token.split_once('+')?;
    if base.is_empty() {
        return None;
    }
    let mut found: Vec<&'static Modifier> = Vec::with_capacity(MAX_CODES);
    for code in rest.split('+') {
        let modifier = find(code)?;
        if !found.iter().any(|f| f.code == modifier.code) {
            found.push(modifier);
        }
    }
    (found.len() <= MAX_CODES).then_some((base, found))
}

/// A channel's choice of which modifiers its chat shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum EmoteModifierMode {
    /// Every modifier.
    #[default]
    All,
    /// Only the ones that don't move.
    Still,
    /// None: `KEKW+w` stays plain text.
    Off,
}

impl EmoteModifierMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Still => "still",
            Self::Off => "off",
        }
    }

    /// Whether a chat with this setting shows `modifier`.
    pub fn allows(self, modifier: &Modifier) -> bool {
        match self {
            Self::All => true,
            Self::Still => !modifier.moving,
            Self::Off => false,
        }
    }
}

impl fmt::Display for EmoteModifierMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown emote modifier mode: {0}")]
pub struct UnknownEmoteModifierMode(pub String);

impl FromStr for EmoteModifierMode {
    type Err = UnknownEmoteModifierMode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "all" => Ok(Self::All),
            "still" => Ok(Self::Still),
            "off" => Ok(Self::Off),
            other => Err(UnknownEmoteModifierMode(other.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(token: &str) -> Option<(&str, Vec<&'static str>)> {
        parse_token(token).map(|(base, mods)| (base, mods.iter().map(|m| m.code).collect()))
    }

    #[test]
    fn table_codes_are_unique_lowercase_and_three_move() {
        for (i, a) in MODIFIERS.iter().enumerate() {
            assert!(a.code.chars().all(|c| c.is_ascii_lowercase()), "{}", a.code);
            assert!(MODIFIERS[i + 1..].iter().all(|b| b.code != a.code));
        }
        let moving: Vec<_> = MODIFIERS
            .iter()
            .filter(|m| m.moving)
            .map(|m| m.code)
            .collect();
        assert_eq!(moving, ["s", "sh", "rb"]);
    }

    #[test]
    fn parses_known_codes_in_order() {
        assert_eq!(codes("KEKW+w"), Some(("KEKW", vec!["w"])));
        assert_eq!(codes("KEKW+w+f"), Some(("KEKW", vec!["w", "f"])));
        assert_eq!(
            codes("catJAM+f+rb+sm"),
            Some(("catJAM", vec!["f", "rb", "sm"]))
        );
        let (_, mods) = parse_token("x+fv").unwrap();
        assert_eq!(mods[0].name, "Flip vertically");
    }

    #[test]
    fn plain_words_are_not_modified() {
        assert_eq!(codes("KEKW"), None);
        assert_eq!(codes(""), None);
        assert_eq!(codes("+"), None);
    }

    #[test]
    fn unknown_or_wrong_case_codes_are_plain_text() {
        assert_eq!(codes("KEKW+x"), None);
        assert_eq!(codes("KEKW+w+zz"), None);
        assert_eq!(codes("KEKW+W"), None);
        assert_eq!(codes("KEKW+Rb"), None);
    }

    #[test]
    fn more_than_three_codes_are_plain_text() {
        assert_eq!(codes("KEKW+w+f+g+s"), None);
        assert_eq!(codes("KEKW+w+f+g"), Some(("KEKW", vec!["w", "f", "g"])));
    }

    #[test]
    fn repeats_count_once() {
        assert_eq!(codes("KEKW+w+w"), Some(("KEKW", vec!["w"])));
        assert_eq!(codes("KEKW+w+f+w+f+g"), Some(("KEKW", vec!["w", "f", "g"])));
        assert_eq!(codes("KEKW+w+f+g+w+s"), None);
    }

    #[test]
    fn empty_parts_are_plain_text() {
        assert_eq!(codes("KEKW+"), None);
        assert_eq!(codes("+w"), None);
        assert_eq!(codes("a++w"), None);
        assert_eq!(codes("a+w+"), None);
        assert_eq!(codes("KEKW +w"), None);
    }

    #[test]
    fn modes_filter_moving_ones() {
        let spin = find("s").unwrap();
        let wide = find("w").unwrap();
        assert!(EmoteModifierMode::All.allows(spin));
        assert!(!EmoteModifierMode::Still.allows(spin));
        assert!(EmoteModifierMode::Still.allows(wide));
        assert!(!EmoteModifierMode::Off.allows(wide));
        assert_eq!(EmoteModifierMode::default(), EmoteModifierMode::All);
        for mode in [
            EmoteModifierMode::All,
            EmoteModifierMode::Still,
            EmoteModifierMode::Off,
        ] {
            assert_eq!(mode.as_str().parse::<EmoteModifierMode>(), Ok(mode));
        }
        assert!("ALL".parse::<EmoteModifierMode>().is_err());
    }
}
