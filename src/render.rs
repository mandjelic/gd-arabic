// SPDX-License-Identifier: GPL-3.0-or-later

//! The page that GoldenDict shows for a lookup: the sentence with a link on each word, and a line about
//! the looked-up word. The Anki step asks here as well, for the text that the reader sees on this page.

use unicode_normalization::UnicodeNormalization;

use crate::resolve::Word;
use crate::select::{describe, Sentence, Subject};
use crate::text::{html_escape, lookup_href, skeleton, TokenKind};

/// Two invisible separators in front of the first word. They mark the text as that of this program:
/// GoldenDict can send the text of the block to Anki as the definition, and the card must not repeat
/// itself there. They have no width, and inside the line of the sentence they take no room.
pub const MARKER: &str = "\u{2063}\u{2063}";

/// All colours are made of the colour of the text and of transparent ones, so the page is readable on a
/// light and on a dark background. Vowel marks need high lines, and Arabic letters have to be larger than
/// Latin ones to be read as well.
const STYLE: &str = r#"<style>
.gd-arabic { font-family: "Noto Naskh Arabic", "Scheherazade New", "Amiri", serif; }
.gd-arabic a { color: inherit; text-decoration: none; border-bottom: 1px dotted currentColor; }
.gd-arabic [dir="ltr"] { font-family: sans-serif; }
.gda-sentence { font-size: 1.6em; line-height: 2; }
.gda-sel { background: rgba(255, 180, 0, 0.35); border-radius: 0.2em; }
.gda-info { font-size: 1.25em; line-height: 1.8; }
.gda-info [dir="ltr"] { font-size: 0.8em; }
.gda-seg { unicode-bidi: isolate; margin-inline-end: 0.4em; }
.gda-lemma { font-size: 1.2em; }
.gda-root { margin-inline-start: 0.4em; white-space: nowrap; }
.gda-root a + a { font-size: 0.8em; }
.gda-alt { font-size: 0.9em; }
.gda-none { text-align: right; }
.gdarticlebody > details.gda-other { margin-block: 0.6em; }
.gdarticlebody > .gda-other > summary {
  display: list-item; cursor: pointer; direction: ltr; text-align: left;
  font: 0.9em/1.7 sans-serif; color: inherit; opacity: 0.8;
}
.gda-seg, .gda-alt, .gda-none { opacity: 0.75; }
</style>"#;

/// A piece of the page. `page` and `block_text` are both made of the nodes of `block`, so they cannot
/// say different things.
#[derive(Clone)]
enum Node {
    /// HTML, which the reader does not see.
    Tag(String),
    /// What the reader sees.
    Text(String),
}

/// The page for a word that was looked up while this sentence was in the search bar.
pub fn page(sentence: &Sentence, word: &str) -> String {
    let subject = describe(sentence, word);
    let nodes = block(sentence, &subject).into_iter().flatten();
    let html = nodes.map(|node| match node {
        Node::Tag(tag) => tag,
        Node::Text(text) => {
            let text = html_escape(&text).replace("\r\n", "\n");
            text.replace(['\n', '\r'], "<br>")
        }
    });
    let mut page = html.collect::<String>() + STYLE + "\n";
    if let Some(tag) = dictionary_filter(sentence, &subject, word) {
        page.push_str(&tag);
    }
    page
}

/// Only a click on a sentence's dictionary form can narrow the dictionary entries. Direct lookups,
/// explicit root links and unrecognised words stay complete. The script is constant. No input text
/// becomes JavaScript, even when it contains tags or quotes.
fn dictionary_filter(sentence: &Sentence, subject: &Subject, lookup: &str) -> Option<String> {
    if sentence.only_word().is_some() || subject.selected.is_empty() {
        return None;
    }
    let (word, active) = subject.described()?;
    let reading = &word.analyzed.readings[active];
    if reading.key != skeleton(lookup) || !word.content[active] {
        return None;
    }
    let role = match reading.pos.as_str() {
        "verb" => "verb",
        "noun_prop" => "name",
        "noun" | "adj" | "noun_quant" => "nominal",
        _ => return None,
    };
    let lexeme = word
        .analyzed
        .lexemes
        .iter()
        .find(|l| l.pos == reading.pos && reading.lexemes.iter().any(|name| name == l.lexfull));
    let number = if lexeme.is_some_and(|l| l.number == "p") {
        "plural"
    } else {
        ""
    };
    let roots = word.root_spellings(active);
    let root = match roots.as_slice() {
        [one] => html_escape(one),
        _ => String::new(),
    };
    let script = include_str!("../assets/goldendict/entries.js");
    Some(format!("<script data-role=\"{role}\" data-number=\"{number}\" data-root=\"{root}\">{script}</script>\n"))
}

/// What the reader sees of this page, but without the line breaks between its lines. The second string
/// is the line with the other readings, which is the last one. It is empty when the word has no other.
pub fn block_text(sentence: &Sentence, word: &str) -> [String; 2] {
    block(sentence, &describe(sentence, word)).map(|nodes| {
        let texts = nodes.into_iter().filter_map(|node| match node {
            Node::Tag(_) => None,
            Node::Text(text) => Some(text),
        });
        texts.collect()
    })
}

/// The page without its style. The second part begins with the line of the other readings, and there is
/// no text behind this line.
fn block(sentence: &Sentence, subject: &Subject) -> [Vec<Node>; 2] {
    let mut marked = text(MARKER);
    marked.extend(words(sentence, subject));
    // No line break stands between these two tags. GoldenDict sends a collapsed block with every line break
    // of its HTML (`innerText` in GoldenDict-ng 26.11.3, src/ui/articleview.cc), and this text has to begin
    // with the marker too.
    let mut first = vec![[
        tag("<div class=\"gd-arabic\" dir=\"rtl\" lang=\"ar\">"),
        element("div class=\"gda-sentence\"", marked),
    ]
    .concat()];
    let mut second = Vec::new();
    // GoldenDict takes this block for a result, so for a word without an entry it neither says "No
    // translation" nor offers similar words. This line is about the word in the search bar. The
    // looked-up word can be another one, which has entries, so the line about that one comes below.
    let only_word = sentence.only_word().and_then(|only| only.word.as_ref());
    if only_word.is_some_and(|only| only.target.is_none()) {
        let message = text("no entry found");
        first.push(element("div class=\"gda-none\" dir=\"ltr\"", message));
    }
    if let Some((word, active)) = subject.described() {
        let target = lemma_target(sentence, subject, word, active);
        first.push(tag("<div class=\"gda-info\">"));
        first.push(main_reading(word, active, target));
        second.extend(other_readings(sentence, subject, word, active, target));
        second.push(tag("</div>"));
    }
    second.push(tag("</div>"));
    [first, second].map(|lines| {
        let lines = lines.into_iter().flat_map(|line| [line, tag("\n")]);
        lines.flatten().collect()
    })
}

/// The sentence as it was written, with a link on each word that has a target.
fn words(sentence: &Sentence, subject: &Subject) -> Vec<Node> {
    let pieces = sentence.pieces.iter().enumerate();
    let nodes = pieces.flat_map(|(place, piece)| {
        let written = piece.token.text;
        if piece.token.kind == TokenKind::Other {
            return text(written);
        }
        let is_selected = subject.selects(place);
        let selected = if is_selected { " gda-sel" } else { "" };
        let target = piece.word.as_ref().and_then(|word| word.target.as_deref());
        match target {
            Some(target) => link(&format!("gda-w{selected}"), target, written),
            None => element(&format!("span class=\"gda-u{selected}\""), text(written)),
        }
    });
    nodes.collect()
}

/// How the word is put together, its dictionary form and its roots. The dictionaries give the meanings.
fn main_reading(word: &Word, active: usize, target: Option<&str>) -> Vec<Node> {
    let reading = &word.analyzed.readings[active];
    let mut parts = Vec::new();
    if reading.parts > 1 {
        parts.push(element("span class=\"gda-seg\"", text(&reading.seg)));
    }
    parts.push(match target {
        Some(target) => link("gda-lemma", target, &reading.lemma),
        None => element("span class=\"gda-lemma\"", text(&reading.lemma)),
    });
    let roots = word.root_spellings(active);
    if !roots.is_empty() {
        let links = roots.iter().map(|root| link("", root, root));
        let links = joined(links.collect(), " ");
        // The sign is a mirrored character: in text from right to left it would be drawn the other
        // way round.
        let sign = element("span dir=\"ltr\"", text("√"));
        let roots = [sign, text(" "), links].concat();
        parts.push(element("span class=\"gda-root\"", roots));
    }
    element("div class=\"gda-main\"", joined(parts, " "))
}

/// The line with the other readings of the word, `None` when it has no other. The first of them are
/// those before the chosen one, which no dictionary has. They are more probable, so the reader should
/// know of them.
fn other_readings(
    sentence: &Sentence,
    subject: &Subject,
    word: &Word,
    active: usize,
    active_target: Option<&str>,
) -> Option<Vec<Node>> {
    let before = (0..word.chosen.unwrap_or(0)).take(3);
    let others = before.chain(word.shown()).filter(|&at| at != active);
    // Readings with different word classes or roots can have the same spelling, even with vowel
    // marks. Keep the first place and prefer a link over plain text. Two different links must
    // stay separate: a target with marks can highlight other words than the one without them.
    let same = |a: &str, b: &str| a.nfc().eq(b.nfc());
    let mut forms: Vec<(&str, Option<&str>)> = Vec::new();
    for at in others {
        let lemma = word.analyzed.readings[at].lemma.as_str();
        let target = lemma_target(sentence, subject, word, at);
        if same(lemma, &word.analyzed.readings[active].lemma)
            && (target.is_none() || target == active_target)
        {
            continue;
        }
        if let Some(saved) = forms.iter_mut().find(|(form, saved)| {
            same(form, lemma) && (saved.is_none() || target.is_none() || *saved == target)
        }) {
            if saved.1.is_none() && target.is_some() {
                // The linked reading can have the same marks in a different order.
                *saved = (lemma, target);
            }
        } else {
            forms.push((lemma, target));
        }
    }
    let others: Vec<_> = forms
        .into_iter()
        .map(|(lemma, target)| match target {
            Some(target) => link("", target, lemma),
            None => text(lemma),
        })
        .collect();
    let has_others = !others.is_empty();
    has_others.then(|| element("div class=\"gda-alt\"", joined(others, " · ")))
}

/// What a link on the dictionary form of a reading looks up. There is no link when no dictionary has the
/// form, or when the page after the click would describe another reading or lose the word.
fn lemma_target<'w>(
    sentence: &Sentence,
    subject: &Subject,
    word: &'w Word,
    at: usize,
) -> Option<&'w str> {
    if !word.content[at] {
        return None;
    }
    let reading = &word.analyzed.readings[at];
    let clicked = subject.selected.first();
    // The key alone stands for the chosen reading of a word in the sentence. Every other reading has to
    // be told apart by its vowel marks.
    let target = match clicked {
        Some(_) if word.chosen == Some(at) => &reading.key,
        _ => &reading.lemma,
    };
    // From a word that was clicked in an article, this is the only way to its entries. So it is a link
    // even if the next page describes another reading.
    if clicked.is_none() && word.chosen == Some(at) {
        return Some(target);
    }
    let next = describe(sentence, target);
    let (next_word, next_at) = next.described()?;
    let next_reading = &next_word.analyzed.readings[next_at];
    let is_same = next_reading.lemma == reading.lemma
        && next_reading.pos == reading.pos
        && next_reading.rootinfo == reading.rootinfo;
    let stays = clicked.is_none_or(|word| next.selects(word.place));
    (is_same && stays).then_some(target)
}

/// A link that makes GoldenDict look `target` up. `class` is empty for a link without one.
fn link(class: &str, target: &str, shown: &str) -> Vec<Node> {
    let class = match class {
        "" => String::new(),
        _ => format!(" class=\"{class}\""),
    };
    let href = lookup_href(target);
    element(&format!("a{class} href=\"{href}\""), text(shown))
}

/// An element with its contents. `tag` is its name with the attributes.
fn element(tag: &str, contents: Vec<Node>) -> Vec<Node> {
    let name = tag.split(' ').next().unwrap_or(tag);
    let mut nodes = vec![Node::Tag(format!("<{tag}>"))];
    nodes.extend(contents);
    nodes.push(Node::Tag(format!("</{name}>")));
    nodes
}

fn tag(html: &str) -> Vec<Node> {
    vec![Node::Tag(html.to_string())]
}

fn text(shown: &str) -> Vec<Node> {
    vec![Node::Text(shown.to_string())]
}

fn joined(parts: Vec<Vec<Node>>, separator: &str) -> Vec<Node> {
    parts.join(&Node::Text(separator.to_string()))
}
