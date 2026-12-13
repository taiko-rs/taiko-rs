//! Finding a setting by what it's called, in any of the game's languages whichever one is on, by
//! what people call it instead, by what it says it does, or by the key it's on.

use std::sync::OnceLock;

use crate::lang::{self, Lang};
use crate::settings::{ITEMS, Item, Kind, SECTIONS, section_name};

struct Entry {
    label: String,
    words: String,
    section: String,
    help: String,
}

fn lower(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect()
}

fn entries() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        ITEMS
            .iter()
            .map(|&(section, item)| {
                let s = SECTIONS
                    .iter()
                    .position(|(name, _)| *name == section)
                    .unwrap_or(0);
                let all =
                    |text: &dyn Fn() -> String| Lang::ALL.map(|l| lang::with(l, text)).join("\n");
                Entry {
                    label: lower(&all(&|| item.label().to_string())),
                    words: lower(item.search_words()),
                    section: lower(&all(&|| section_name(s).to_string())),
                    help: lower(&all(&|| item.help().to_string())),
                }
            })
            .collect()
    })
}

/// How well `word` is found in `text`: from its start 0, from a word's start 1, inside a word 2.
fn found(text: &str, word: &str) -> Option<u32> {
    let mut best = None;
    for (at, _) in text.match_indices(word) {
        let tier = match text[..at].chars().next_back() {
            None | Some('\n') => 0,
            Some(c) if !c.is_alphanumeric() => 1,
            _ => 2,
        };
        best = Some(best.map_or(tier, |b: u32| b.min(tier)));
    }
    best
}

/// How far down the list a setting goes for `word`; None if it doesn't have it.
fn rank(entry: &Entry, key: &str, word: &str) -> Option<u32> {
    found(&entry.label, word)
        .or_else(|| {
            (!key.is_empty() && (key == word || key.split('+').any(|part| part == word)))
                .then_some(2)
        })
        .or_else(|| found(&entry.words, word).map(|tier| 3 + tier.min(1)))
        .or_else(|| found(&entry.section, word).map(|_| 5))
        .or_else(|| found(&entry.help, word).map(|_| 6))
}

/// The same keys pressed on the other keyboard layout (`pderr` for `звук`).
fn other_layout(text: &str) -> String {
    const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`";
    const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбюе";
    text.chars()
        .map(|c| {
            let swap = |from: &str, to: &str| {
                from.chars()
                    .position(|f| f == c)
                    .and_then(|i| to.chars().nth(i))
            };
            swap(EN, RU).or_else(|| swap(RU, EN)).unwrap_or(c)
        })
        .collect()
}

/// The rows of `ITEMS` matching `query`, best first. `key` gives a key setting's key as shown and
/// `shown` whether a row is in the list at all.
pub fn find(query: &str, key: &dyn Fn(Item) -> String, shown: &dyn Fn(Item) -> bool) -> Vec<usize> {
    let run = |query: &str| {
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut hits: Vec<(u32, usize)> = entries()
            .iter()
            .enumerate()
            .filter(|(i, _)| shown(ITEMS[*i].1))
            .filter_map(|(i, entry)| {
                let item = ITEMS[i].1;
                let key = if item.kind() == Kind::Key {
                    lower(&key(item))
                } else {
                    String::new()
                };
                let total = words
                    .iter()
                    .try_fold(0, |sum, word| rank(entry, &key, word).map(|r| sum + r))?;
                Some((total, i))
            })
            .collect();
        // A tie goes to the setting itself over a hotkey for it.
        hits.sort_by_key(|&(rank, i)| (rank, ITEMS[i].1.kind() == Kind::Key));
        hits.into_iter().map(|(_, i)| i).collect::<Vec<usize>>()
    };
    let query = lower(query);
    let hits = run(&query);
    if hits.is_empty() {
        run(&other_layout(&query))
    } else {
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(query: &str) -> Option<Item> {
        find(
            query,
            &|item| {
                if item == Item::Hotkey(8) {
                    "F2".into()
                } else {
                    "Ctrl+Q".into()
                }
            },
            &|_| true,
        )
        .first()
        .map(|&i| ITEMS[i].1)
    }

    #[test]
    fn settings_search_finds_a_complete_key_chord() {
        let matches = find(
            "ctrl+q",
            &|item| {
                if item == Item::Hotkey(0) {
                    "Ctrl+Q".into()
                } else {
                    String::new()
                }
            },
            &|_| true,
        );
        assert_eq!(
            matches.iter().map(|&i| ITEMS[i].1).collect::<Vec<_>>(),
            [Item::Hotkey(0)]
        );
    }

    #[test]
    fn a_setting_is_found_by_its_name_in_any_language_whichever_is_on() {
        for query in ["music volume", "громкость музыки", "音楽の音量", "MUSIC"]
        {
            assert_eq!(first(query), Some(Item::MusicVolume), "{query}");
        }
    }

    #[test]
    fn the_start_of_a_name_beats_the_inside_of_one_and_those_beat_the_help() {
        assert_eq!(first("fps"), Some(Item::FpsCap));
        assert_eq!(first("songs"), Some(Item::SongsFolder));
    }

    #[test]
    fn other_words_for_a_setting_find_it_and_every_word_has_to_match() {
        assert_eq!(first("мат"), Some(Item::ChatFilter));
        assert_eq!(first("volume nonsense"), None);
        assert_eq!(first("ёлка"), None);
    }

    #[test]
    fn audio_settings_are_found_by_mute_in_japanese_and_chinese() {
        for query in ["ミュート", "静音"] {
            let matches = find(query, &|_| String::new(), &|_| true);
            for item in [Item::MasterVolume, Item::MusicVolume, Item::FxVolume] {
                assert!(
                    matches.iter().any(|&i| ITEMS[i].1 == item),
                    "{query}: {item:?}"
                );
            }
        }
    }

    #[test]
    fn a_key_finds_what_it_is_bound_to() {
        assert_eq!(first("f2"), Some(Item::Hotkey(8)));
    }

    #[test]
    fn the_wrong_keyboard_layout_still_finds_it() {
        assert_eq!(other_layout("pderr"), "звукк");
        assert!(
            first("uhjvrjcnm").is_some(),
            "громкость typed on the English layout"
        );
    }

    #[test]
    fn every_setting_is_found_by_its_name_in_every_language_and_by_its_other_words() {
        let all = |query: &str| find(query, &|_| String::new(), &|_| true);
        for (i, &(_, item)) in ITEMS.iter().enumerate() {
            for l in Lang::ALL {
                let name = lang::with(l, || item.label().to_string());
                assert!(all(&name).contains(&i), "{item:?} by its name {name:?}");
            }
            for word in item.search_words().split_whitespace() {
                assert!(all(word).contains(&i), "{item:?} by {word:?}");
            }
        }
    }

    #[test]
    fn a_row_not_in_the_list_is_not_found() {
        let hits = find("krokodil", &|_| String::new(), &|item| {
            item != Item::KrokodilKoban
        });
        assert!(hits.is_empty());
    }
}
