//! Languages, and how typed words become verbs, directions and names.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::game::{Direction, Object};

/// Languages that come with the engine. A game can add others in `config/languages/`.
const BUILT_IN: &[(&str, &str)] = &[
    ("en", include_str!("../locales/en.json")),
    ("es", include_str!("../locales/es.json")),
];

pub(crate) fn built_in_language(code: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, source)| *source)
}

/// Verbs about the program rather than the story. They take no objects.
pub(crate) const PROGRAM_VERBS: &[&str] = &[
    "help",
    "save",
    "load",
    "mode",
    "text_mode",
    "picture_mode",
    "restart",
    "quit",
];

/// Verbs that the engine carries out by itself.
const STORY_VERBS: &[&str] = &["look", "examine", "take", "drop", "inventory", "go", "use"];

/// A language file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LanguageSource {
    noun: Noun,
    yes: Vec<String>,
    no: Vec<String>,
    connectors: Vec<String>,
    ignored: Vec<String>,
    #[serde(default)]
    ignored_endings: Vec<String>,
    /// The first word of each direction is the one shown to the player.
    directions: BTreeMap<Direction, Vec<String>>,
    /// The first phrase of each verb is the one shown to the player.
    verbs: BTreeMap<String, Vec<String>>,
    pub messages: Map<String, Value>,
}

impl LanguageSource {
    /// Directions and verbs that the engine needs and the file lacks.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for direction in Direction::ALL {
            if self.directions.get(&direction).is_none_or(Vec::is_empty) {
                let name = format!("{direction:?}").to_lowercase();
                problems.push(format!("the direction `{name}` has no words"));
            }
        }
        for verb in STORY_VERBS.iter().chain(PROGRAM_VERBS) {
            if self.verbs.get(*verb).is_none_or(Vec::is_empty) {
                problems.push(format!("the verb `{verb}` has no words"));
            }
        }
        problems
    }
}

/// Which word of a name is its noun: "llave oxidada" or "rusty key".
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Noun {
    First,
    Last,
}

/// `config/vocabulary.json`: verbs that are added to those of the language.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VocabularySource {
    #[serde(default)]
    pub verbs: BTreeMap<String, Vec<String>>,
}

/// A typed word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Word {
    /// Without accents or capital letters, to compare it.
    pub key: String,
    /// As typed, to show it.
    pub typed: String,
}

#[derive(Debug, Clone)]
struct Phrase<T> {
    keys: Vec<String>,
    shown: String,
    meaning: T,
}

impl<T> Phrase<T> {
    fn new(shown: &str, meaning: T) -> Self {
        Phrase {
            keys: keys(shown),
            shown: shown.to_owned(),
            meaning,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Vocabulary {
    noun: Noun,
    yes: Vec<Vec<String>>,
    no: Vec<Vec<String>>,
    connectors: Vec<String>,
    ignored: Vec<String>,
    ignored_endings: Vec<String>,
    directions: Vec<Phrase<Direction>>,
    /// Longest phrases first.
    verbs: Vec<Phrase<String>>,
    /// The verbs to list in the help.
    listed_verbs: Vec<String>,
}

impl Vocabulary {
    pub fn new(language: &LanguageSource, custom: &VocabularySource) -> Self {
        // The author's phrases come first so that they win over built-in ones.
        let mut verbs: Vec<Phrase<String>> = [&custom.verbs, &language.verbs]
            .into_iter()
            .flatten()
            .flat_map(|(verb, phrases)| phrases.iter().map(|p| Phrase::new(p, verb.clone())))
            .filter(|phrase| !phrase.keys.is_empty())
            .collect();
        verbs.sort_by_key(|phrase| std::cmp::Reverse(phrase.keys.len()));
        let mut listed_verbs: Vec<String> = language
            .verbs
            .iter()
            .filter(|(verb, _)| {
                let verb = verb.as_str();
                !PROGRAM_VERBS.contains(&verb) && !matches!(verb, "look" | "inventory" | "go")
            })
            .filter_map(|(_, phrases)| phrases.first().cloned())
            .collect();
        listed_verbs.sort();
        let phrases = |words: &[String]| words.iter().map(|word| keys(word)).collect();
        let singles = |words: &[String]| words.iter().map(|word| fold(word)).collect();
        Vocabulary {
            noun: language.noun,
            yes: phrases(&language.yes),
            no: phrases(&language.no),
            connectors: singles(&language.connectors),
            ignored: singles(&language.ignored),
            ignored_endings: singles(&language.ignored_endings),
            directions: language
                .directions
                .iter()
                .flat_map(|(direction, names)| names.iter().map(|n| Phrase::new(n, *direction)))
                .collect(),
            verbs,
            listed_verbs,
        }
    }

    pub fn knows_verb(&self, verb: &str) -> bool {
        self.verbs.iter().any(|phrase| phrase.meaning == verb)
    }

    /// The verbs that only do something if an object has an action for them, each with the
    /// word to show, in the order of those words.
    pub fn verbs_for_objects(&self) -> Vec<(&str, &str)> {
        let mut verbs: BTreeMap<&str, &str> = BTreeMap::new();
        for phrase in &self.verbs {
            let verb = phrase.meaning.as_str();
            let is_built_in = STORY_VERBS.contains(&verb) && verb != "use";
            if is_built_in || PROGRAM_VERBS.contains(&verb) {
                continue;
            }
            // A single word reads better than a longer way to say the same. The longest
            // phrases come first, and the main one before others of its length.
            let shown = verbs.entry(verb).or_insert(&phrase.shown);
            if phrase.keys.len() < keys(shown).len() {
                *shown = &phrase.shown;
            }
        }
        let mut verbs: Vec<(&str, &str)> = verbs.into_iter().collect();
        verbs.sort_by_key(|(_, shown)| fold(shown));
        verbs
    }

    pub fn listed_verbs(&self) -> String {
        self.listed_verbs.join(", ")
    }

    /// The verb at the start of `keys`, and how many words it takes.
    pub fn verb<'a>(&'a self, keys: &[String]) -> Option<(&'a str, usize)> {
        self.verbs
            .iter()
            .find(|phrase| keys.starts_with(&phrase.keys))
            .map(|phrase| (phrase.meaning.as_str(), phrase.keys.len()))
    }

    /// The direction that `keys` name, with nothing else in them.
    pub fn direction(&self, keys: &[String]) -> Option<Direction> {
        let find = |keys: &[String]| {
            self.directions
                .iter()
                .find(|phrase| phrase.keys == keys)
                .map(|phrase| phrase.meaning)
        };
        find(keys).or_else(|| find(&self.significant(keys)))
    }

    /// The direction in the first word, as in "bajar la escalera".
    pub fn leading_direction(&self, keys: &[String]) -> Option<Direction> {
        // One or two letters are too likely to be something else.
        let first = keys.first().filter(|key| key.chars().count() > 2)?;
        self.direction(std::slice::from_ref(first))
    }

    pub fn direction_name(&self, direction: Direction) -> &str {
        self.directions
            .iter()
            .find(|phrase| phrase.meaning == direction)
            .map_or("", |phrase| phrase.shown.as_str())
    }

    pub fn is_yes(&self, keys: &[String]) -> bool {
        self.yes.iter().any(|yes| yes == keys)
    }

    pub fn is_no(&self, keys: &[String]) -> bool {
        self.no.iter().any(|no| no == keys)
    }

    pub fn is_connector(&self, key: &str) -> bool {
        self.connectors.iter().any(|connector| connector == key)
    }

    /// Whether a word is an article, a preposition or an adverb.
    pub fn is_ignored(&self, key: &str) -> bool {
        self.ignored.iter().any(|ignored| ignored == key)
            || self
                .ignored_endings
                .iter()
                .any(|ending| key.len() > ending.len() && key.ends_with(ending))
    }

    pub fn significant(&self, keys: &[String]) -> Vec<String> {
        let kept = keys.iter().filter(|key| !self.is_ignored(key));
        kept.cloned().collect()
    }

    /// How many of the first `typed` keys name something, and whether they are a name its
    /// author wrote rather than just the noun of one. The first of `names` is the main one.
    pub fn match_name<'a>(
        &self,
        names: impl IntoIterator<Item = &'a String>,
        typed: &[String],
    ) -> (usize, bool) {
        let mut best = (0, false);
        for (index, name) in names.into_iter().enumerate() {
            let name = self.name_keys(name);
            if typed.starts_with(&name) {
                best = best.max((name.len(), true));
            }
            // Only the main name lends its noun; aliases are used as they are.
            let noun = match self.noun {
                Noun::First => name.first(),
                Noun::Last => name.last(),
            };
            if index == 0 && noun.is_some() && noun == typed.first() {
                best = best.max((1, false));
            }
        }
        best
    }

    /// The objects that the first of the `typed` keys name best, and how many keys that takes.
    pub fn match_objects<'a>(
        &self,
        candidates: impl Iterator<Item = (&'a str, &'a Object)>,
        typed: &[String],
    ) -> (usize, Vec<&'a str>) {
        // Longer names win, and names written by the author win over bare nouns.
        let mut best = (0, false);
        let mut objects = Vec::new();
        for (id, object) in candidates {
            let score = self.match_name(object.names(), typed);
            if score > best {
                best = score;
                objects.clear();
            }
            if score == best && score.0 > 0 && !objects.contains(&id) {
                objects.push(id);
            }
        }
        (best.0, objects)
    }

    fn name_keys(&self, name: &str) -> Vec<String> {
        let all = keys(name);
        let significant = self.significant(&all);
        if significant.is_empty() {
            all
        } else {
            significant
        }
    }
}

/// Splits text into words, leaving out punctuation.
pub(crate) fn words(text: &str) -> Vec<Word> {
    text.split(|c: char| !c.is_alphanumeric() && !is_accent(c))
        .map(|word| Word {
            key: fold(word),
            typed: word.to_owned(),
        })
        .filter(|word| !word.key.is_empty())
        .collect()
}

pub(crate) fn keys(text: &str) -> Vec<String> {
    words(text).into_iter().map(|word| word.key).collect()
}

/// Accents typed as separate characters, as some systems do.
fn is_accent(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

fn fold(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !is_accent(*c))
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::Messages;

    fn language(code: &str) -> LanguageSource {
        serde_json::from_str(built_in_language(code).unwrap()).unwrap()
    }

    fn vocabulary(code: &str) -> Vocabulary {
        Vocabulary::new(&language(code), &VocabularySource::default())
    }

    #[test]
    fn built_in_languages_are_complete() {
        let verbs = |code| language(code).verbs.into_keys().collect::<Vec<_>>();
        for (code, _) in BUILT_IN {
            let language = language(code);
            assert_eq!(language.problems(), [] as [String; 0], "{code}");
            serde_json::from_value::<Messages>(Value::Object(language.messages)).unwrap();
            assert_eq!(verbs(code), verbs("en"), "{code}");
        }
    }

    #[test]
    fn folds_case_accents_and_punctuation() {
        assert_eq!(keys("¡Coge el LLAVÍN, ñu!"), ["coge", "el", "llavin", "nu"]);
        assert_eq!(keys("llavi\u{301}n"), ["llavin"]);
    }

    #[test]
    fn prefers_the_longest_verb() {
        let spanish = vocabulary("es");
        let verb = |text| spanish.verb(&keys(text));
        assert_eq!(verb("tira de la palanca"), Some(("pull", 2)));
        assert_eq!(verb("tira la piedra"), Some(("drop", 1)));
        assert_eq!(verb("modo texto"), Some(("text_mode", 2)));
        let english = vocabulary("en");
        let verb = |text| english.verb(&keys(text));
        assert_eq!(verb("look at the door"), Some(("examine", 2)));
        assert_eq!(verb("pick up the hat"), Some(("take", 2)));
    }

    #[test]
    fn every_direction_can_be_typed_by_its_names() {
        for (code, _) in BUILT_IN {
            let vocabulary = vocabulary(code);
            for (direction, names) in language(code).directions {
                assert_eq!(names[0], vocabulary.direction_name(direction));
                for name in names {
                    assert_eq!(vocabulary.direction(&keys(&name)), Some(direction));
                }
            }
        }
        let spanish = vocabulary("es");
        assert_eq!(spanish.direction(&keys("al este")), Some(Direction::East));
    }
}
