//! The app's texts in the user's language.
//!
//! Texts are written in English where they're used, inside one of these macros, and the
//! translations are in `po/*.po`. `build.rs` compiles them, and patois, which wx-utils uses for its own
//! texts too, finds them:
//!
//! - `tr!("Artists")`, or `tr!("Loading {title}…", title)` with values. Whole sentences, since
//!   the order of the words changes.
//! - `trn!(count, "{n} item", "{n} items")` for one or many.
//! - `menu!("&Play\tF8")` for a menu item with its key, which isn't translated.
//! - `mark!("Artists")` for a text in a constant, which `.text()` then translates where it's shown.
//!
//! The tests below find texts without a translation.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::OnceLock;

use parking_lot::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    PortuguesePortugal,
    PortugueseBrazil,
}

impl Language {
    pub const ALL: [Self; 3] = [
        Self::English,
        Self::PortuguesePortugal,
        Self::PortugueseBrazil,
    ];

    /// The name in the settings, and in web pages.
    pub const fn id(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::PortuguesePortugal => "pt-PT",
            Self::PortugueseBrazil => "pt-BR",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }

    /// Its own name for itself, so that whoever needs it can read it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::PortuguesePortugal => "Português (Portugal)",
            Self::PortugueseBrazil => "Português (Brasil)",
        }
    }

    /// The closest to a system's language, such as "pt-AO". Portuguese is European everywhere
    /// but in Brazil.
    fn closest(locale: &str) -> Self {
        let locale = locale.to_lowercase().replace('_', "-");
        let mut parts = locale.split('-');
        if parts.next() != Some("pt") {
            Self::English
        } else if parts.any(|part| part == "br") {
            Self::PortugueseBrazil
        } else {
            Self::PortuguesePortugal
        }
    }

    /// The compiled translation, which English has none of.
    pub const fn catalog(self) -> Option<&'static [u8]> {
        match self {
            Self::English => None,
            Self::PortuguesePortugal => Some(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/locale/pt_pt/LC_MESSAGES/",
                env!("CARGO_PKG_NAME"),
                ".mo"
            ))),
            Self::PortugueseBrazil => Some(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/locale/pt_br/LC_MESSAGES/",
                env!("CARGO_PKG_NAME"),
                ".mo"
            ))),
        }
    }
}

patois::embed_domain!();

/// The translations' name, which is this crate's: patois embeds them under it.
pub const DOMAIN: &str = env!("CARGO_PKG_NAME");

static LANGUAGE: OnceLock<Language> = OnceLock::new();

/// Chooses the language until the app ends: the one with the ID `chosen`, or else the system's.
/// Until then, texts are in English.
pub fn start(chosen: Option<&str>) {
    let system = || Language::closest(&patois::system_locale());
    let language = chosen.and_then(Language::from_id).unwrap_or_else(system);
    patois::set_default_domain(DOMAIN);
    patois::set_locale(language.id());
    let _ = LANGUAGE.set(language);
}

pub fn language() -> Language {
    LANGUAGE.get().copied().unwrap_or(Language::English)
}

/// A text marked with `mark!`, of its own type so that it can't be shown untranslated.
#[derive(Debug, Clone, Copy)]
pub struct Marked(pub &'static str);

impl Marked {
    pub fn text(self) -> &'static str {
        text(self.0)
    }
}

pub fn text(english: &'static str) -> &'static str {
    /// Each text is kept for good the first time it's used, so that constants and translations
    /// are the same to those who use them.
    static KEPT: Mutex<BTreeMap<&'static str, &'static str>> = Mutex::new(BTreeMap::new());
    if language() == Language::English {
        return english;
    }
    KEPT.lock()
        .entry(english)
        .or_insert_with(|| patois::t(english).leak())
}

/// The form of a text for `n` things.
pub fn plural(n: usize, one: &str, many: &str) -> String {
    patois::nt(one, many, n as u64)
}

/// The translation of a menu item's label, with its key after it.
pub fn menu(english: &'static str) -> String {
    let (label, key) = english.split_once('\t').unwrap_or((english, ""));
    format!("{}\t{key}", text(label))
}

/// `text` with the values in the place of their names in braces.
pub fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        filled.push_str(before);
        let found = after.split_once('}').and_then(|(name, after)| {
            let (_, value) = values.iter().find(|(n, _)| *n == name)?;
            Some((value, after))
        });
        if let Some((value, after)) = found {
            filled.push_str(&value.to_string());
            rest = after;
        } else {
            filled.push('{');
            rest = after;
        }
    }
    filled + rest
}

#[macro_export]
macro_rules! mark {
    ($english:literal) => {
        $crate::i18n::Marked($english)
    };
}

#[macro_export]
macro_rules! menu {
    ($english:literal) => {
        $crate::i18n::menu($english)
    };
}

#[macro_export]
macro_rules! tr {
    ($english:literal $(,)?) => {
        $crate::i18n::text($english)
    };
    ($english:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        $crate::i18n::fill(
            $crate::i18n::text($english),
            &[$((stringify!($name), $crate::value!($name $(= $value)?))),+],
        )
    };
}

#[macro_export]
macro_rules! trn {
    ($n:expr, $one:literal, $many:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {{
        let n: usize = $n;
        $crate::i18n::fill(
            &$crate::i18n::plural(n, $one, $many),
            &[("n", &n) $(, (stringify!($name), $crate::value!($name $(= $value)?)))*],
        )
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! value {
    ($name:ident) => {
        &$name
    };
    ($name:ident = $value:expr) => {
        &$value
    };
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::path::Path;

    use polib::message::MessageView;

    use super::*;

    /// A translation as it is in its file: the forms of each text.
    struct Texts(HashMap<String, Vec<String>>);

    impl Texts {
        fn new(language: Language) -> Self {
            let file = format!(
                "{}/../po/{}.po",
                env!("CARGO_MANIFEST_DIR"),
                language.id().replace('-', "_")
            );
            let mut options = polib::po_file::POParseOptions::new();
            options.message_body_only = true;
            let catalog = polib::po_file::parse_with_option(file.as_ref(), &options).unwrap();
            let forms = |m: &dyn MessageView| match m.msgstr_plural() {
                Ok(forms) => forms.clone(),
                Err(_) => vec![m.msgstr().unwrap().to_owned()],
            };
            Self(
                catalog
                    .messages()
                    .filter(|m| m.is_translated())
                    .map(|m| (m.msgid().to_owned(), forms(m)))
                    .collect(),
            )
        }
    }

    const TRANSLATED: [Language; 2] = [Language::PortuguesePortugal, Language::PortugueseBrazil];

    /// Reads the string at the start of `code`, and returns it with what follows it.
    fn string(code: &str) -> Option<(String, &str)> {
        let code = code.trim_start().strip_prefix('"')?;
        let mut text = String::new();
        let mut chars = code.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => return Some((text, &code[i + 1..])),
                '\\' => match chars.next()?.1 {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    '\n' => while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {},
                    other => text.push(other),
                },
                _ => text.push(c),
            }
        }
        None
    }

    /// The texts given to the macros in `code`, without a menu item's key. One with a plural
    /// gives both forms.
    fn texts(code: &str) -> Vec<(String, Option<String>)> {
        let mut found = Vec::new();
        for (at, _) in code.match_indices("!(") {
            let (before, after) = (&code[..at], &code[at + 2..]);
            let is = |name| before.ends_with(name);
            if is("trn") {
                let after = &after[after.find('"').unwrap()..];
                let (one, after) = string(after).unwrap();
                let (many, _) = string(after.trim_start().strip_prefix(',').unwrap()).unwrap();
                found.push((one, Some(many)));
            } else if ["tr", "menu", "mark"].into_iter().any(is)
                && let Some((text, _)) = string(after)
            {
                let label = text.split('\t').next().unwrap();
                found.push((label.to_owned(), None));
            }
        }
        found
    }

    /// The source files of the app and of this crate, for every system, up to their tests.
    fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if !path.ends_with("i18n.rs") {
                let code = std::fs::read_to_string(&path).unwrap();
                let code = code.replace("\r\n", "\n");
                let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
                found.push((path.display().to_string(), code.to_owned()));
            }
        }
    }

    fn all_sources() -> Vec<(String, String)> {
        let mut found = Vec::new();
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        sources(&here.join("src"), &mut found);
        sources(&here.join("../src"), &mut found);
        found
    }

    /// The names in braces.
    fn places(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
            .collect()
    }

    fn access_key(label: &str) -> Option<char> {
        let label = label.replace("&&", "");
        let (_, after) = label.split_once('&')?;
        after.chars().next()?.to_lowercase().next()
    }

    #[test]
    fn every_text_is_translated_with_the_same_places() {
        let wanted: Vec<_> = all_sources().iter().flat_map(|(_, c)| texts(c)).collect();
        assert!(wanted.len() > 400, "only {} texts found", wanted.len());
        let mut wrong = BTreeSet::new();
        for language in TRANSLATED {
            let translations = Texts::new(language);
            for (english, many) in &wanted {
                let Some(forms) = translations.0.get(english) else {
                    wrong.insert(format!("{}: missing {english:?}", language.id()));
                    continue;
                };
                if forms.len() != 1 + usize::from(many.is_some())
                    || forms.iter().any(|f| places(f) != places(english))
                    || access_key(english).is_some() != access_key(&forms[0]).is_some()
                {
                    wrong.insert(format!("{}: {english:?} is {forms:?}", language.id()));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Two items may only share a key where the English ones do, such as "Add to &favorites"
    /// and "Remove from &favorites", of which just one is there at a time.
    #[test]
    fn no_menu_or_dialog_repeats_an_access_key() {
        let mut wrong = BTreeSet::new();
        for (file, code) in all_sources() {
            let mut starts: Vec<usize> = [
                "Menu::builder()",
                "MenuBar::builder()",
                "Dialog::builder(",
                "= tab(",
                "fn ",
            ]
            .iter()
            .flat_map(|start| code.match_indices(start).map(|(at, _)| at))
            .chain([0, code.len()])
            .collect();
            starts.sort_unstable();
            for part in starts.windows(2) {
                let labels: HashSet<_> = texts(&code[part[0]..part[1]])
                    .into_iter()
                    .map(|(label, _)| label)
                    .filter(|label| access_key(label).is_some())
                    .collect();
                for language in TRANSLATED {
                    let translations = Texts::new(language);
                    let key = |label: &String| access_key(&translations.0.get(label)?[0]);
                    for a in &labels {
                        for b in labels.iter().filter(|b| *b > a) {
                            if key(a) == key(b) && access_key(a) != access_key(b) {
                                wrong.insert(format!("{file}, {}: {a:?} {b:?}", language.id()));
                            }
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The server's field names and those of the settings are never translated: `"muted": true`,
    /// not `tr!("muted"): true`, which only works in English.
    #[test]
    fn no_field_name_is_translated() {
        let mut wrong = Vec::new();
        for (file, code) in all_sources() {
            for (at, start) in code.match_indices("tr!(") {
                let Some((text, after)) = string(&code[at + start.len()..]) else {
                    continue;
                };
                let after = after.trim_start().strip_prefix(')').map(str::trim_start);
                let is_key = after.is_some_and(|a| a.starts_with(':'));
                if is_key || code[..at].trim_end().ends_with("get(") {
                    wrong.push(format!("{file}: {text:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn the_closest_language_is_used() {
        let closest = |locale| Language::closest(locale).id();
        assert_eq!(closest("pt-BR"), "pt-BR");
        assert_eq!(closest("pt_BR.UTF-8".split('.').next().unwrap()), "pt-BR");
        assert_eq!(closest("pt-PT"), "pt-PT");
        assert_eq!(closest("pt-AO"), "pt-PT");
        assert_eq!(closest("en-US"), "en");
        assert_eq!(closest("fr"), "en");
        assert_eq!(closest(""), "en");
    }

    #[test]
    fn values_with_braces_stay_as_they_are() {
        assert_eq!(
            fill("{a} e {b}, {c}", &[("a", &"{b}"), ("b", &2)]),
            "{b} e 2, {c}"
        );
        assert_eq!(menu("&Play\tF8"), "&Play\tF8");
    }
}
