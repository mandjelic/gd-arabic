// SPDX-License-Identifier: GPL-3.0-or-later

//! Which word of the sentence the reader has clicked, and what the page says about it.
//!
//! After a click GoldenDict looks the target of the link up and starts the program again. The sentence
//! is still in the search bar, but nothing says which of its words was clicked. So this is concluded
//! from the looked-up word alone. The program remembers nothing between two lookups.

use unicode_normalization::UnicodeNormalization;

use crate::headwords::Headwords;
use crate::morph::Morph;
use crate::readings::analyze_in_text;
use crate::resolve::Word;
use crate::text::{self, Token, TokenKind};

/// How many words of a sentence a lookup analyses. A longer text is in the search bar by mistake, and the
/// page must not take long. The words behind them get no link and are never the clicked one.
pub const MAX_WORDS: usize = 400;

/// A piece of the sentence: a word, or what stands between two words.
#[derive(Debug)]
pub struct Piece<'a> {
    pub token: Token<'a>,
    /// `None` for what is no word, and for the words behind the limit.
    pub word: Option<Word<'a>>,
}

/// A sentence whose words are analysed.
pub struct Sentence<'a> {
    morph: &'a Morph,
    headwords: &'a Headwords,
    pub pieces: Vec<Piece<'a>>,
}

impl<'a> Sentence<'a> {
    /// Splits a text and analyses its first words, `limit` at most.
    pub fn new(
        morph: &'a Morph,
        headwords: &'a Headwords,
        text: &'a str,
        limit: usize,
    ) -> Sentence<'a> {
        let mut words = 0;
        let tokens = text::tokenize(text);
        let pieces = tokens.iter().copied().enumerate().map(|(i, token)| {
            let is_word = token.kind == TokenKind::Word;
            words += usize::from(is_word);
            let is_analyzed = is_word && words <= limit;
            let word = is_analyzed.then(|| {
                let analyzed = analyze_in_text(morph, token.text, &tokens[i + 1..]);
                Word::from_analysis(analyzed, headwords)
            });
            Piece { token, word }
        });
        Sentence {
            pieces: pieces.collect(),
            morph,
            headwords,
        }
    }

    /// The only word of the sentence, `None` when it has several.
    pub fn only_word(&self) -> Option<&Piece<'a>> {
        let mut words = self
            .pieces
            .iter()
            .filter(|p| p.token.kind == TokenKind::Word);
        words.next().filter(|_| words.next().is_none())
    }
}

/// What the page of a looked-up word is about.
#[derive(Debug, Default)]
pub struct Subject<'s> {
    /// The words of the sentence that are highlighted.
    pub selected: Vec<Selected<'s>>,
    /// The looked-up word itself when it is none of the sentence. It was clicked in an article then.
    pub own: Option<Word<'s>>,
}

/// A highlighted word of the sentence.
#[derive(Debug)]
pub struct Selected<'s> {
    /// The place of the word among the pieces of the sentence.
    pub place: usize,
    pub word: &'s Word<'s>,
    /// The place of the reading that was looked up. `None` when the word has no reading.
    pub active: Option<usize>,
}

impl Subject<'_> {
    /// Whether the word at this place of the sentence is highlighted.
    pub fn selects(&self, place: usize) -> bool {
        self.selected.iter().any(|word| word.place == place)
    }

    /// The word to describe under the sentence, and the place of the reading that it is described by.
    pub fn described(&self) -> Option<(&Word<'_>, usize)> {
        let (word, reading) = match self.selected.first() {
            Some(first) => (first.word, first.active),
            None => {
                let own = self.own.as_ref()?;
                (own, own.chosen)
            }
        };
        Some((word, reading?))
    }
}

/// The text whose words are on the page: that of the search bar, or the looked-up word when nothing in the
/// search bar is Arabic.
pub fn text_to_show<'a>(search_bar: &'a str, word: &'a str) -> &'a str {
    if text::has_arabic(search_bar) {
        search_bar
    } else {
        word
    }
}

/// Finds out what the page is about when `word` was looked up while this sentence was in the search bar.
/// The line under the sentence, the links in it and the Anki card all ask here, so that they agree.
///
/// A `word` that is no single Arabic word is the sentence itself, or a phrase out of an article, or it is
/// in another language. Then the page is about nothing.
pub fn describe<'s>(sentence: &'s Sentence<'s>, word: &'s str) -> Subject<'s> {
    let Some(word) = text::only_word(word) else {
        return Subject::default();
    };
    let selected = selected(sentence, word);
    let own = selected
        .is_empty()
        .then(|| Word::new(sentence.morph, sentence.headwords, word));
    Subject { selected, own }
}

/// The words of the sentence that a looked-up word can stand for. The rules are tried in turn, and the
/// first one that fits any word decides for all.
fn selected<'s>(sentence: &'s Sentence<'s>, looked_up: &str) -> Vec<Selected<'s>> {
    let words = || {
        let pieces = sentence.pieces.iter().enumerate();
        pieces.filter_map(|(place, piece)| Some((place, piece.word.as_ref()?)))
    };
    // The words that a rule fits, understood by their chosen reading.
    let by_word = |fits: &dyn Fn(&Word) -> bool| -> Vec<Selected<'s>> {
        let found = words().filter(|(_, word)| fits(word));
        let selected = found.map(|(place, word)| Selected {
            place,
            word,
            active: word.chosen,
        });
        selected.collect()
    };
    // The words with a reading that a rule fits, understood by the first such reading.
    let by_reading = |fits: &dyn Fn(&Word, usize) -> bool| -> Vec<Selected<'s>> {
        let found = words().filter_map(|(place, word)| {
            let active = word.shown().find(|&reading| fits(word, reading));
            active.map(|_| Selected {
                place,
                word,
                active,
            })
        });
        found.collect()
    };

    let spelling = nfc(looked_up);
    // One single word was typed or double-clicked, no link was. The rules for links would often take a
    // rarer reading that is spelled like the word itself: for `كنت` "I was" the name `كِنْت` "Kent".
    if let Some(only) = sentence.only_word() {
        if nfc(only.token.text) == spelling {
            return by_word(&|_| true);
        }
    }

    let key = text::skeleton(looked_up);
    let has_marks = looked_up.chars().any(text::is_mark);
    let twin_key = text::twin_key(&key);
    let rules: [&dyn Fn() -> Vec<Selected<'s>>; 6] = [
        // A link to another reading looks its dictionary form up with the vowel marks.
        &|| by_reading(&|word, at| has_marks && nfc(&word.analyzed.readings[at].lemma) == spelling),
        // The link of a word in the sentence.
        &|| by_word(&|word| word.target.as_deref() == Some(&*key)),
        // A link to a root. It stands before the dictionary forms, because a word can have both a root
        // and another reading that are spelled alike, and a click on the root must not change the reading:
        // `يمكن` has the root `مكن`, and a verb `مكن` is another reading of it.
        &|| by_reading(&|word, at| word.roots[at].iter().flatten().any(|root| *root == key)),
        // A link to another reading whose dictionary form has no vowel marks in the database.
        &|| {
            by_reading(&|word, at| {
                let reading = &word.analyzed.readings[at];
                reading.key == key && !reading.respelled
            })
        },
        // The word was typed or clicked in an article as it stands in the sentence, or nearly so.
        &|| by_word(&|word| text::lookup_key(word.analyzed.token) == key),
        &|| by_word(&|word| text::twin_key(&text::lookup_key(word.analyzed.token)) == twin_key),
    ];
    let mut found = rules.iter().map(|rule| rule());
    found.find(|words| !words.is_empty()).unwrap_or_default()
}

/// Two spellings with the same marks in another order are one spelling.
fn nfc(s: &str) -> String {
    s.nfc().collect()
}
