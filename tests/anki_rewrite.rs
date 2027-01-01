// SPDX-License-Identifier: GPL-3.0-or-later

//! The Anki step: what becomes of the request with which GoldenDict adds a note.

mod common;

use std::fs;

use assert_cmd::assert::Assert;
use common::{
    damage_last_list, files_below, gd_arabic, home_with_data, index_lists, mini_db_with, Page,
    GD_CONFIG,
};
use gd_arabic::render::MARKER;
use gd_arabic::text::html_escape;
use serde_json::{json, Value};
use tempfile::TempDir;

const NO_WORD_CHOSEN: &str =
    "no word chosen: click a word of the sentence first, then send the card\n";
const NOTHING_KNOWN: &str =
    "nothing is known about this word: send a dictionary entry or a selection\n";

/// What the dictionaries have. The small database does not know `قلم`.
const DICTIONARIES: &[&[&str]] = &[
    &[
        "كتاب",
        "كتب",
        "مكتبة",
        "طالب",
        "باع",
        "جاء",
        "هذا",
        "قلم",
        "علم",
    ],
    &["طلب", "قول", "قيل", "امر", "مرر"],
];

/// A name that is spelled like `شمس` "sun" and has the same meaning, a meaning with characters that are
/// special in HTML, and a word that is spelled like `أمر` "matter" and has another root.
const STEMS: &str = "\
شمس\tname\tdiac:شَمْس lex:شَمْس_2 root:NTWS pattern:شَمْس gloss:sun pos_lex_logprob:-5.0
ملح\tnoun\tdiac:مِلْح lex:مِلْح_1 root:م.ل.ح pattern:1ِ2ْ3 gloss:salt_&_<pepper> pos_lex_logprob:-4.0
امر\tnoun\tdiac:أَمَرّ lex:أَمَرّ_1 root:م.ر.ر pattern:أَ1َ2ّ gloss:more_bitter pos_lex_logprob:-9.0
";

/// The folders of a person who has these dictionaries, and GoldenDict with the settings `GD_CONFIG`.
fn home() -> TempDir {
    let home = home_with_data(&mini_db_with(STEMS));
    index_lists(&home, DICTIONARIES);
    write(&home, "config/goldendict/config", GD_CONFIG);
    home
}

/// Writes a file and the folder that it is in.
fn write(home: &TempDir, path: &str, text: &str) {
    let file = home.path().join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// GoldenDict's request for a note with the looked-up word, the text of an article and the text of the
/// search bar. The fields have the names that `GD_CONFIG` gives them.
fn request([word, text, sentence]: [&str; 3]) -> Value {
    json!({
        "action": "addNote",
        "version": 6,
        "params": {
            "note": {
                "deckName": "Sentences",
                "modelName": "Basic",
                "fields": {"Expression": word, "Definition": text, "Context": sentence},
                "audio": [],
                "options": {"allowDuplicate": true},
                "tags": []
            }
        }
    })
}

fn rewrite(home: &TempDir, input: impl Into<Vec<u8>>) -> Assert {
    let mut command = assert_cmd::Command::from_std(gd_arabic(home));
    command.arg("anki-rewrite").write_stdin(input).assert()
}

/// The note in the request that comes out.
#[track_caller]
fn note(home: &TempDir, request: &Value) -> Value {
    let command = rewrite(home, request.to_string()).code(0).stderr("");
    let mut rewritten: Value = serde_json::from_slice(&command.get_output().stdout).unwrap();
    rewritten["params"]["note"].take()
}

/// Checks the fields of the card, in the order `Word`, `Sentence`, `Gloss`, `Definition`, `Root`, `Info`.
#[track_caller]
fn assert_card(home: &TempDir, sent: [&str; 3], expected: [&str; 6]) {
    let [word, sentence, gloss, definition, root, info] = expected;
    let expected = json!({
        "Word": word,
        "Sentence": sentence,
        "Gloss": gloss,
        "Definition": definition,
        "Root": root,
        "Info": info
    });
    assert_eq!(note(home, &request(sent))["fields"], expected, "{sent:?}");
}

/// Checks that there is no card but this message.
#[track_caller]
fn assert_refused(home: &TempDir, sent: [&str; 3], message: &str) {
    let command = rewrite(home, request(sent).to_string());
    command.code(1).stdout("").stderr(message.to_string());
}

/// Checks that the program does not say anything about this input and leaves it to others.
#[track_caller]
fn assert_not_arabic(home: &TempDir, input: impl Into<Vec<u8>>) {
    rewrite(home, input).code(3).stdout("").stderr("");
}

/// What a person sees on the page of a lookup. GoldenDict sends it so when the `(+)` of the block is clicked:
/// a `<br>` stands between the lines, and nothing is escaped.
fn page_text(home: &TempDir, word: &str, sentence: &str) -> String {
    let page = Page::new(home, word, sentence).texts("gd-arabic").concat();
    let lines: Vec<&str> = page.lines().filter(|line| !line.is_empty()).collect();
    lines.join("<br>")
}

/// The same when the block is collapsed. A browser gives the text as it stands between the tags then: with
/// every line break of the page, and with the text of the style at the end.
fn collapsed_text(home: &TempDir, word: &str, sentence: &str) -> String {
    let page = Page::new(home, word, sentence);
    let (_, style) = page.0.split_once("</div>\n<style>").unwrap();
    let style = style.replace("</style>", "");
    let text = format!("{}\n{style}", page.texts("gd-arabic").concat());
    text.replace('\n', "<br>")
}

/// The nine requests that a GoldenDict 26.11.3 has sent, with the words of the small database. The seventh
/// stands here twice, first without its middle verb. GoldenDict marks the looked-up string wherever it finds
/// it, also inside another word. It finds nothing when the word has other vowel marks in the sentence.
#[test]
fn the_requests_of_goldendict() {
    let home = home();
    let book = ["كِتاب", "book", "كتب", "noun"];
    let write = ["كَتَب", "write", "كتب", "verb"];
    for (word, sent, sentence, [lemma, gloss, root, info]) in [
        (
            "كِتَاب",
            "جاء الطالب إلى المكتبة وباع كتابا",
            "جاء الطالب إلى المكتبة وباع <b>كتابا</b>",
            book,
        ),
        (
            "كتاب",
            "هذا <b>كتاب</b> الطالب",
            "هذا <b>كتاب</b> الطالب",
            book,
        ),
        (
            "كتاب",
            "جاء الطالب إلى المكتبة وباع <b>كتاب</b>ا",
            "جاء الطالب إلى المكتبة وباع <b>كتابا</b>",
            book,
        ),
        (
            "كتب",
            "الطلاب ي<b>كتب</b>ون الأمر",
            "الطلاب <b>يكتبون</b> الأمر",
            write,
        ),
        // This word is not in the sentence.
        ("كتب", "باع الطالب التلفاز", "", book),
        (
            "كِتَاب",
            "باعَ الطَّالِبُ <b>كِتَاب</b>ًا",
            "باعَ الطَّالِبُ <b>كِتَابًا</b>",
            book,
        ),
        (
            "كتب",
            "<b>كتب</b> الطالب ثم <b>كتب</b>",
            "<b>كتب</b> الطالب ثم <b>كتب</b>",
            book,
        ),
        // GoldenDict has marked the word only where it stands alone, but the verb is a form of it too.
        (
            "كتب",
            "<b>كتب</b> الطالب ما كتبها ثم <b>كتب</b>",
            "<b>كتب</b> الطالب ما <b>كتبها</b> ثم <b>كتب</b>",
            book,
        ),
        (
            "كتاب",
            r"جاء الطالب إلى المكتبة وباع <b>كتاب</b>ا\? \[أمر\] \*",
            "جاء الطالب إلى المكتبة وباع <b>كتابا</b>? [أمر] *",
            book,
        ),
        ("كِتَاب", "هذا <b>كِتَاب</b>ٌ.", "هذا <b>كِتَابٌ</b>.", book),
    ] {
        let entry = "كتاب<br>an entry";
        assert_card(
            &home,
            [word, entry, sent],
            [lemma, sentence, gloss, entry, root, info],
        );
    }
}

#[test]
fn the_whole_request() {
    let home = home();
    // The key and the two other additions are not from GoldenDict. They have to survive all the same.
    let mut request = request(["طالب", "test", "ذهب الطلاب إلى المكتبة"]);
    request["key"] = json!("secret");
    request["params"]["note"]["options"]["duplicateScope"] = json!("deck");
    request["params"]["note"]["picture"] = json!([{"url": "x", "fields": ["Front"]}]);
    let command = rewrite(&home, request.to_string()).code(0).stderr("");
    let rewritten: Value = serde_json::from_slice(&command.get_output().stdout).unwrap();
    let expected = json!({
        "action": "addNote",
        "version": 6,
        "key": "secret",
        "params": {
            "note": {
                "deckName": "Arabic Mining",
                "modelName": "Arabic Sentence",
                "fields": {
                    "Word": "طالِب",
                    "Sentence": "ذهب <b>الطلاب</b> إلى المكتبة",
                    "Gloss": "student",
                    "Definition": "test",
                    "Root": "طلب",
                    "Info": "noun · ال + طلاب"
                },
                "audio": [],
                "picture": [{"url": "x", "fields": ["Front"]}],
                "options": {"allowDuplicate": true, "duplicateScope": "deck"},
                "tags": ["gd-arabic"]
            }
        }
    });
    assert_eq!(rewritten, expected);
}

#[test]
fn one_word_in_the_search_bar_is_no_sentence() {
    let home = home();
    let card = ["طالِب", "", "student", "test", "طلب", "noun · ال + طلاب"];
    for (word, sentence) in [
        ("الطلاب", "<b>الطلاب</b>"),
        ("طالب", "الطلاب"),
        ("طالب", "«الطلاب»؟"),
    ] {
        assert_card(&home, [word, "test", sentence], card);
    }
}

#[test]
fn a_single_arabic_word_keeps_its_non_arabic_context() {
    let home = home();
    for (sentence, marked) in [
        ("1. الطلاب (book)", "1. <b>الطلاب</b> (book)"),
        ("I saw الطلاب today", "I saw <b>الطلاب</b> today"),
        ("الطلاب & 学生", "<b>الطلاب</b> &amp; 学生"),
        ("٣ الطلاب", "٣ <b>الطلاب</b>"),
    ] {
        let fields = note(&home, &request(["طالب", "test", sentence]))["fields"].take();
        assert_eq!(fields["Sentence"], marked);
        assert_eq!(fields["Word"], "طالِب");
    }
}

/// The word was clicked in an article. The card has no sentence then, and it does not take the word apart.
#[test]
fn a_word_that_is_not_in_the_sentence() {
    let home = home();
    let sentence = "جاء الطلاب إلى المكتبة";
    let card = ["كِتاب", "", "book", "test", "كتب", "noun"];
    assert_card(&home, ["كتاب", "test", sentence], card);
    assert_card(&home, [" «بالكتاب»، ", "test", sentence], card);
    // The search bar is empty, or nothing in it is Arabic.
    for sentence in ["", " <b></b> ", "the cat"] {
        assert_card(&home, ["بالكتاب", "test", sentence], card);
    }
}

#[test]
fn only_the_preferred_entries_are_exported_unless_a_passage_is_selected() {
    let home = home();
    let mark = "\u{2063}\u{2062}\u{2063}Other meanings";
    let sentence = "ذهب الطلاب إلى المكتبة";
    for suffix in ["", "<br>other text"] {
        let full = format!("student<br>{mark}{suffix}");
        let fields = &note(&home, &request(["طالب", &full, sentence]))["fields"];
        assert_eq!(fields["Definition"], "student");
        assert_eq!(fields["Root"], "طلب");
        assert_eq!(fields["Sentence"], "ذهب <b>الطلاب</b> إلى المكتبة");
    }
    for selected in ["other text", "Other meanings", "student"] {
        let fields = &note(&home, &request(["طالب", selected, sentence]))["fields"];
        assert_eq!(fields["Definition"], selected);
    }
}

#[test]
fn bismi_uses_the_entry_for_ism_and_preserves_the_original_sentence() {
    let stems = "\
بسم\tnoun\tdiac:بِسْمِ lex:بِسْمِ_1 root:ب.س.م pattern:1ِ2ْ3ِ gloss:in;by_+_(the)_Name_of pos_lex_logprob:-9.5
بسم\tperfect\tdiac:بَسَمَ lex:بَسَم-a_1 root:ب.س.م pattern:1َ2َ3َ gloss:smiled pos_lex_logprob:-4.0
اسم\tnoun\tdiac:ٱِسْم lex:ٱِسْم_1 root:س.م.# pattern:ٱِ1ْ2 gloss:name pos_lex_logprob:-4.0
";
    let home = home_with_data(&mini_db_with(stems));
    index_lists(&home, &[&["اسم", "سمو", "بسم", "الله"]]);
    write(&home, "config/goldendict/config", GD_CONFIG);
    for (sentence, highlighted) in [
        ("بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ", "<b>بِسْمِ</b> اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ"),
        ("بسم الله", "<b>بسم</b> الله"),
        ("بسم ٱللَّهِ", "<b>بسم</b> ٱللَّهِ"),
    ] {
        let page = Page::new(&home, sentence, sentence);
        assert_eq!(page.links("gda-sentence")[0][1], "اسم");
        assert_card(
            &home,
            ["اسم", "name; noun", sentence],
            [
                "اِسْم",
                highlighted,
                "name",
                "name; noun",
                "سمو",
                "noun · ب + اسم",
            ],
        );
    }
    for other in ["بسم الطفل", "بسم، الله", "بَسَمَ الله"] {
        let page = Page::new(&home, other, other);
        assert_eq!(page.links("gda-sentence")[0][1], "بسم", "{other}");
    }
}

#[test]
fn a_word_with_two_roots() {
    let home = home();
    let card = [
        "قال",
        "<b>قال</b> الطالب",
        "say",
        "test",
        "قول / قيل",
        "verb",
    ];
    assert_card(&home, ["قال", "test", "قال الطالب"], card);
}

#[test]
fn a_word_of_the_sentence_with_a_reading_that_is_not_the_chosen_one() {
    let home = home();
    let sentence = "هذا علم الطالب";
    let marked = "هذا <b>علم</b> الطالب";
    for (word, lemma, gloss, info) in [
        ("علم", "عِلْم", "science", "noun"),
        // Links to the other readings look the dictionary form up with its vowel marks.
        ("عَلَم", "عَلَم", "flag", "noun"),
        ("عَلِم", "عَلِم", "knew", "verb"),
    ] {
        let card = [lemma, marked, gloss, "test", "علم", info];
        assert_card(&home, [word, "test", sentence], card);
    }

    // The readings of this word have different roots.
    let sentence = "هذا أمر الطالب";
    let marked = "هذا <b>أمر</b> الطالب";
    for (word, lemma, gloss, root) in [
        ("أمر", "أَمْر", "matter · order", "امر"),
        ("أَمَرّ", "أَمَرّ", "more bitter", "مرر"),
    ] {
        let card = [lemma, marked, gloss, "test", root, "noun"];
        assert_card(&home, [word, "test", sentence], card);
    }
}

/// Before a word is clicked, the looked-up text is the whole sentence. There is nothing to make a card of
/// then. A phrase that was clicked in an article has an entry, so it gets a card when the entry is sent.
#[test]
fn a_text_of_several_words() {
    let home = home();
    let sentence = "جاء الطلاب إلى المكتبة";
    let marked = format!("<b>{sentence}</b>");
    let page = page_text(&home, sentence, sentence);
    let collapsed = collapsed_text(&home, sentence, sentence);
    let unmarked = page.replace(MARKER, "");
    for text in ["", "<br> ", &page, &collapsed, &unmarked, "الطلاب إلى"] {
        assert_refused(&home, [sentence, text, &marked], NO_WORD_CHOSEN);
        // The settings of GoldenDict need not have a field for the sentence.
        assert_refused(&home, [sentence, text, ""], NO_WORD_CHOSEN);
    }
    let entry = "a seeker of <knowledge>";
    let card = ["طالب علم", "", "", "a seeker of &lt;knowledge&gt;", "", ""];
    assert_card(&home, [" طالب علم\n", entry, sentence], card);
    assert_refused(&home, ["طالب علم", "", sentence], NO_WORD_CHOSEN);
}

/// Only GoldenDict's line breaks are already HTML.
#[test]
fn escapes_plain_text_once_and_preserves_line_breaks() {
    let home = home();
    let sentence = "باع <الطالب> \"ملحا\" & 'قلما'";
    let marked = "باع &lt;الطالب&gt; &quot;<b>ملحا</b>&quot; &amp; &#39;قلما&#39;";
    let entry = "salt & \"pepper\" <i>'x'</i>  &amp;<br><br>\u{A0} ملح\u{200F}\t.";
    let escaped = "salt &amp; &quot;pepper&quot; &lt;i&gt;&#39;x&#39;&lt;/i&gt;  &amp;amp;<br><br>\u{A0} ملح\u{200F}\t.";
    let gloss = "salt &amp; &lt;pepper&gt;";
    assert_card(
        &home,
        ["ملح", entry, sentence],
        ["مِلْح", marked, gloss, escaped, "", "noun"],
    );
    // The looked-up word of a card without a reading.
    assert_card(
        &home,
        ["قلم & <كتاب>", entry, ""],
        ["قلم &amp; &lt;كتاب&gt;", "", "", escaped, "", ""],
    );
}

#[test]
fn white_space_and_the_backslashes_of_the_search_bar() {
    let home = home();
    assert_card(
        &home,
        [
            "\t طالب\n",
            "test",
            " \\*جاء\n\n الطلاب\\?\t \u{A0}إلى \\ المكتبة\r\n",
        ],
        [
            "طالِب",
            "*جاء <b>الطلاب</b>? إلى \\ المكتبة",
            "student",
            "test",
            "طلب",
            "noun · ال + طلاب",
        ],
    );
}

/// Whatever is sent of the block of this program is on the card anyway, so it is no definition.
#[test]
fn the_text_of_the_page_is_no_definition() {
    let home = home();
    let sentence = "ذهب الطلاب إلى المكتبة";
    let page = page_text(&home, "طالب", sentence);
    let collapsed = collapsed_text(&home, "طالب", sentence);
    for whole_block in [&page, &collapsed] {
        assert!(whole_block.starts_with(MARKER), "{whole_block}");
    }
    // The marker is enough, whatever comes after it. The lines have run together here.
    let run_together = page.replace("<br>", "") + ".gd-arabic{}";
    let unmarked = page.replace(MARKER, "").replace("<br>", "  ");
    let texts = [
        "",
        &page,
        &collapsed,
        &run_together,
        &unmarked,
        "الطلاب إلى",
        "ال + طلاب",
        "طالِب",
        // Across the end of a line.
        "المكتبة<br>ال + طلاب",
    ];
    let marked = "ذهب <b>الطلاب</b> إلى المكتبة";
    let card = ["طالِب", marked, "student", "", "طلب", "noun · ال + طلاب"];
    for text in texts {
        assert_card(&home, ["طالب", text, sentence], card);
    }
    // The same for a word out of an article. When nothing Arabic is in the search bar, the page is that
    // of the word alone.
    for sentence in [sentence, "the cat"] {
        let page = page_text(&home, "بالكتاب", sentence).replace(MARKER, "");
        let card = ["كِتاب", "", "book", "", "كتب", "noun"];
        assert_card(&home, ["بالكتاب", &page, sentence], card);
    }

    // The page says this of a word that no dictionary has.
    let card = ["داوُود", "", "David", "", "", "proper noun"];
    assert_card(&home, ["داوود", "no entry found", "داوود"], card);

    // A text that was copied into the search bar can have invisible characters itself.
    let sentence = "هذا \u{FFFC}كتاب \u{2063}الطالب";
    let marked = "هذا \u{FFFC}<b>كتاب</b> \u{2063}الطالب";
    let page = page_text(&home, "كتاب", sentence).replace(MARKER, "");
    let card = ["كِتاب", marked, "book", "", "كتب", "noun"];
    assert_card(&home, ["كتاب", &page, sentence], card);

    // The same spelling occurs twice, once as a common noun and once as a name.
    let sentence = "هذا كتاب شمس";
    let page = Page::new(&home, "شمس", sentence);
    assert_eq!(page.texts("gda-alt"), [""; 0]);
    let marked = "هذا كتاب <b>شمس</b>";
    let card = ["شَمْس", marked, "sun", "sun", "", "noun"];
    assert_card(&home, ["شمس", "sun", sentence], card);

    // A note type without a field for the meaning gets it as the definition.
    write(
        &home,
        "config/gd-arabic/config.toml",
        "[anki]\ngloss = \"\"\n",
    );
    let sentence = "ذهب الطلاب إلى المكتبة";
    for text in texts {
        let fields = note(&home, &request(["طالب", text, sentence]))["fields"].take();
        assert_eq!(fields["Definition"], "student", "{text}");
        assert_eq!(fields.get("Gloss"), None);
    }
    let fields = note(&home, &request(["ملح", "", "هذا الملح"]))["fields"].take();
    assert_eq!(fields["Definition"], "salt &amp; &lt;pepper&gt;");
    let fields = note(&home, &request(["طالب", "test", sentence]))["fields"].take();
    assert_eq!(fields["Definition"], "test");
}

/// Other forms are not on the card. A selection of one of them in a dictionary still counts.
#[test]
fn a_selection_only_in_the_other_readings_is_a_definition() {
    let home = home();
    let sentence = "هذا علم الطالب";
    let page = Page::new(&home, "علم", sentence);
    assert_eq!(page.texts("gda-main"), ["عِلْم √ علم"]);
    let others = "عَلِم · عَلَم";
    assert_eq!(page.texts("gda-alt"), [others]);
    let marked = "هذا <b>علم</b> الطالب";
    let card = |definition| ["عِلْم", marked, "science", definition, "علم", "noun"];
    for text in ["flag", "knew", "عَلِم", "عَلَم", others] {
        assert_card(&home, ["علم", text, sentence], card(text));
    }
    // This selection begins in the line above.
    let across = format!("√ علم<br>{others}");
    assert_card(&home, ["علم", &across, sentence], card(""));
    // In both the sentence and another form, this counts as part of the sentence.
    assert_card(&home, ["علم", "ع", sentence], card(""));
}

#[test]
fn a_card_that_would_have_nothing_on_its_back() {
    let home = home();
    // The database does not know this word. It is in the first sentence and not in the second one.
    for (sentence, marked) in [
        ("هذا القلم للطالب", "هذا <b>القلم</b> للطالب"),
        ("هذا كتاب الطالب", ""),
    ] {
        let page = page_text(&home, "قلم", sentence);
        let collapsed = collapsed_text(&home, "قلم", sentence);
        for text in ["", &page, &collapsed, &page.replace(MARKER, "")] {
            assert_refused(&home, ["قلم", text, sentence], NOTHING_KNOWN);
        }
        let card = ["قلم", marked, "", "a pen", "", ""];
        assert_card(&home, ["قلم", "a pen", sentence], card);
    }
    assert_refused(&home, ["قلم", "", "القلم"], NOTHING_KNOWN);
    assert_card(
        &home,
        ["قلم؟", "a pen", ""],
        ["قلم", "", "", "a pen", "", ""],
    );
}

#[test]
fn a_selection_as_the_definition() {
    let home = home();
    let sentence = "ذهب الطلاب إلى المكتبة";
    let page = page_text(&home, "طالب", sentence);
    let all = format!("\u{FFFC}{page}<br>a dictionary<br>\u{FFFC}student,<br> pupil");
    let kept = format!(
        "{}<br>a dictionary<br>student,<br> pupil",
        page.replace(MARKER, "")
    );
    for (text, definition) in [
        // The card's short meaning and word class are not in the panel. A matching dictionary
        // selection must still reach the Definition field.
        ("student", "student"),
        ("noun", "noun"),
        ("<br>student,<br> pupil<br>", "student,<br> pupil"),
        (" <br>\t<br>a <br>\n<br> \u{A0}", "a"),
        // "Select all" takes the page of this program and the articles.
        (&*all, &*kept),
        // A selection that begins above the sentence, beside the `(+)`, has a line break in front of the
        // marker. It is not the block alone, so nothing of it may be lost.
        (
            &*format!("<br>{page}<br>student, pupil"),
            &*format!("{}<br>student, pupil", page.replace(MARKER, "")),
        ),
        ("<br> \n<br>", ""),
        ("\u{FFFC}\u{2063}<br>", ""),
    ] {
        let marked = "ذهب <b>الطلاب</b> إلى المكتبة";
        let info = "noun · ال + طلاب";
        let card = ["طالِب", marked, "student", definition, "طلب", info];
        assert_card(&home, ["طالب", text, sentence], card);
    }
}

/// The card gives each line the direction of its first letter. In an Arabic-English lexicon this is often a
/// letter of the headword.
#[test]
fn an_english_line_that_begins_with_an_arabic_word_gets_a_direction_mark() {
    let home = home();
    let mark = '\u{200E}';
    for line in [
        "طَالِبٌ Seeking: (see 1) and a student.",
        "طالب طَالِبٌ i. q. مُطَالِبٌ, q. v.",
        // The first letter counts, not the bracket or the number in front of it.
        "(2) [طَلَبَةٌ] students",
        // One Latin letter for ten Arabic ones.
        "طالب طالب طل a",
    ] {
        for text in [line.to_string(), format!("طالب<br>{line}<br>student")] {
            let marked = text.replace(line, &format!("{mark}{line}"));
            // For a word that the database knows, and for one that it does not know.
            for word in ["طالب", "قلم"] {
                let request = request([word, &text, "ذهب الطلاب إلى المكتبة"]);
                assert_eq!(note(&home, &request)["fields"]["Definition"], *marked);
            }
        }
    }
    for text in [
        "طَالِبٌ",
        "student طَالِبٌ",
        "\u{200E}طَالِبٌ student",
        "1. – 2.",
        "طالب طالب طلب a",
        "أخذ الطبيب عيّنة من الحمض النوويّ (DNA) ثمّ أرسلها إلى المختبر",
    ] {
        let request = request(["طالب", text, "ذهب الطلاب إلى المكتبة"]);
        assert_eq!(note(&home, &request)["fields"]["Definition"], *text);
    }
}

#[test]
fn the_sound_goes_into_the_field_of_the_arabic_note_type() {
    let home = home();
    let mut request = request(["طالب", "test", "الطالب"]);
    let sound =
        |field: &str| json!([{"url": "https://x/y.mp3", "filename": "y.mp3", "fields": [field]}]);
    request["params"]["note"]["audio"] = sound("Definition");
    let fields = note(&home, &request)["fields"].take();
    assert_eq!(note(&home, &request)["audio"], sound("Audio"));
    assert_eq!(fields.get("Audio"), None);

    let config = "config/gd-arabic/config.toml";
    write(&home, config, "[anki]\naudio = \"Sound\"\n");
    assert_eq!(note(&home, &request)["audio"], sound("Sound"));
    // AnkiConnect would store the file of a sound that no field has.
    write(&home, config, "[anki]\naudio = \"\"\n");
    assert_eq!(note(&home, &request)["audio"], json!([]));

    // This entry names no field, so there is nothing to change in it.
    write(&home, config, "");
    request["params"]["note"]["audio"] = json!(["x"]);
    assert_eq!(note(&home, &request)["audio"], json!(["x"]));
}

#[test]
fn the_tags_and_the_test_for_duplicates() {
    let home = home();
    let mut request = request(["طالب", "test", "الطالب"]);
    request["params"]["note"]["tags"] = json!(["x"]);
    let rewritten = note(&home, &request);
    assert_eq!(rewritten["tags"], json!(["x", "gd-arabic"]));
    assert_eq!(rewritten["options"]["allowDuplicate"], json!(true));

    let settings = "[anki]\ntags = [\"a\", \"x\", \"b\"]\nallow_duplicate = false\n";
    write(&home, "config/gd-arabic/config.toml", settings);
    let rewritten = note(&home, &request);
    assert_eq!(rewritten["tags"], json!(["x", "a", "b"]));
    assert_eq!(rewritten["options"], json!({"allowDuplicate": false}));

    // GoldenDict always sends both, but AnkiConnect does not need them.
    for missing in [Value::Null, json!("x")] {
        request["params"]["note"]["tags"] = missing.clone();
        request["params"]["note"]["options"] = missing;
        let rewritten = note(&home, &request);
        assert_eq!(rewritten["tags"], json!(["a", "x", "b"]));
        assert_eq!(rewritten["options"], json!({"allowDuplicate": false}));
    }
}

#[test]
fn bad_destinations_fail_only_for_arabic_notes() {
    let home = home();
    for (settings, reason) in [
        ("word = \"\"", "word must name a field"),
        ("word = \"  \"", "word must name a field"),
        (
            "word = \"Front\"\nsentence = \"Front\"",
            "word and sentence",
        ),
        ("definition = \"Gloss\"", "gloss and definition"),
        ("audio = \"Info\"", "info and audio"),
        ("root = \" Root\"", "remove surrounding whitespace"),
    ] {
        write(
            &home,
            "config/gd-arabic/config.toml",
            &format!("[anki]\n{settings}\n"),
        );
        assert_not_arabic(&home, request(["学生", "طالب", ""]).to_string());
        let result = rewrite(&home, request(["طالب", "test", "طالب"]).to_string())
            .code(1)
            .stdout("");
        let error = String::from_utf8_lossy(&result.get_output().stderr);
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn the_names_in_the_settings() {
    let home = home();
    let settings = "\
[anki]
deck = \"My deck\"
model = \"My type\"
word = \"Front\"
sentence = \"\"
gloss = \"Back\"
definition = \"More\"
root = \"\"
info = \"Kind\"
";
    write(&home, "config/gd-arabic/config.toml", settings);
    let rewritten = note(&home, &request(["طالب", "test", "ذهب الطلاب"]));
    assert_eq!(rewritten["deckName"], "My deck");
    assert_eq!(rewritten["modelName"], "My type");
    let fields = json!({
        "Front": "طالِب",
        "Back": "student",
        "More": "test",
        "Kind": "noun · ال + طلاب"
    });
    assert_eq!(rewritten["fields"], fields);
}

/// The names of the three incoming fields are those in the settings of GoldenDict, as they are at this
/// moment.
#[test]
fn the_names_in_the_settings_of_goldendict() {
    let home = home();
    let sent = json!({"action": "addNote", "params": {"note": {"fields": {
        "word": "طالب",
        "selected_text": "test",
        "marked_sentence": "ذهب الطلاب",
        // With the names of the first settings.
        "Expression": "شمس",
        "Definition": "sun",
        "Context": "هذا الشمس"
    }}}});
    assert_eq!(note(&home, &sent)["fields"]["Word"], "شَمْس");
    // GoldenDict has these names when nothing was set.
    write(&home, "config/goldendict/config", "<config/>");
    let fields = note(&home, &sent)["fields"].take();
    assert_eq!(fields["Word"], "طالِب");
    assert_eq!(fields["Definition"], "test");
    assert_eq!(fields["Sentence"], "ذهب <b>الطلاب</b>");

    // Without a name for the sentence GoldenDict does not send it. The text has no name here either, and
    // it must not be taken for the sentence.
    let config = GD_CONFIG
        .replace("<sentence>Context<", "<sentence><")
        .replace("<text>Definition<", "<text><");
    write(&home, "config/goldendict/config", &config);
    let sent = json!({"action": "addNote", "params": {"note": {"fields": {
        "Expression": "طالب",
        "": "ذهب الطلاب إلى المكتبة"
    }}}});
    let fields = note(&home, &sent)["fields"].take();
    assert_eq!(fields["Sentence"], "");
    assert_eq!(fields["Definition"], "ذهب الطلاب إلى المكتبة");
}

/// Requests that are not about an Arabic word, whatever is in the settings.
fn other_requests() -> Vec<Vec<u8>> {
    let word = |word| request([word, "a definition", "a sentence"]).to_string();
    let with = |change: fn(&mut Value)| {
        let mut request = request(["كتاب", "", ""]);
        change(&mut request);
        request.to_string()
    };
    let requests = [
        r#"{"action": "version", "version": 6}"#.to_string(),
        word("食べる"),
        word("knjiga"),
        word(""),
        word("ـَ"),
        // No JSON, and JSON that is no request.
        String::new(),
        "كتاب".to_string(),
        r#"{"action": "addNote""#.to_string(),
        r#""addNote""#.to_string(),
        r#"["addNote"]"#.to_string(),
        "{}".to_string(),
        r#"{"action": "addNote"}"#.to_string(),
        r#"{"action": "addNote", "params": {"note": "كتاب"}}"#.to_string(),
        with(|request| request["action"] = json!("canAddNote")),
        with(|request| request["params"]["note"]["fields"] = json!(["كتاب"])),
        with(|request| request["params"]["note"]["fields"]["Context"] = json!(1)),
        with(|request| request["params"]["note"]["fields"] = Value::Null),
    ];
    let requests = requests.into_iter().map(String::into_bytes);
    requests
        .chain([b"{\"action\": \"addNote\xD9\"}".to_vec()])
        .collect()
}

#[test]
fn other_requests_are_left_to_others() {
    // They do not need the settings of GoldenDict or the indexes, and no mistake in the settings stops them.
    let no_files = TempDir::new().unwrap();
    let mistake = TempDir::new().unwrap();
    write(
        &mistake,
        "config/gd-arabic/config.toml",
        "data_dri = \"/data\"\n",
    );
    for home in [&home(), &no_files, &mistake] {
        for request in other_requests() {
            assert_not_arabic(home, request);
        }
    }
}

/// A Japanese or Croatian word with an Arabic definition is not for the Arabic deck.
#[test]
fn the_word_alone_decides() {
    let home = home();
    for word in ["食べる", "knjiga", "", " ", "\u{2063}"] {
        let request = request([word, "كتاب", "هذا كتاب"]);
        assert_not_arabic(&home, request.to_string());
    }
    let request = json!({"action": "addNote", "params": {"note": {"fields": {"Context": "كتاب"}}}});
    assert_not_arabic(&home, request.to_string());
}

/// Checks that an Arabic note is refused with one line that has `part`, and that a note without any
/// Arabic letter is still left to others.
#[track_caller]
fn assert_broken(home: &TempDir, part: &str) {
    // One Arabic letter in any field is enough when nobody can say which field has the word.
    let arabic = request(["كتاب", "", ""]).to_string();
    let command = rewrite(home, arabic).code(1).stdout("");
    let message = String::from_utf8(command.get_output().stderr.clone()).unwrap();
    assert!(message.contains(part), "{message}");
    assert_eq!(message.lines().count(), 1, "{message}");
    // The program that has asked for the card puts the name in front.
    assert!(!message.starts_with("gd-arabic"), "{message}");
    assert_not_arabic(home, request(["食べる", "to eat", "x"]).to_string());
}

#[test]
fn what_is_missing_or_broken() {
    let home = home();
    let data = home.path().join("data/gd-arabic");
    let [morph, headwords] = ["morph.idx", "headwords.idx"].map(|name| data.join(name));

    let good = fs::read(&headwords).unwrap();
    fs::write(&headwords, &good[..good.len() / 2]).unwrap();
    assert_broken(&home, "run gd-arabic index");
    fs::write(&headwords, "of another version").unwrap();
    assert_broken(&home, "run gd-arabic index");
    fs::remove_file(&headwords).unwrap();
    assert_broken(&home, "run gd-arabic index");
    fs::write(&headwords, good).unwrap();
    fs::remove_file(&morph).unwrap();
    assert_broken(&home, "run gd-arabic build-data");
    // The settings say which field has the word, and that one is not Arabic. So no index is needed.
    let japanese = request(["食べる", "كتاب", "هذا كتاب"]);
    assert_not_arabic(&home, japanese.to_string());

    let settings = "config/gd-arabic/config.toml";
    write(&home, settings, "data_dri = \"/data\"\n");
    assert_broken(&home, "`data_dri`");
    write(&home, settings, "");
    fs::remove_file(home.path().join("config/goldendict/config")).unwrap();
    assert_broken(&home, "goldendict/config");
    write(&home, "config/goldendict/config", "<config>");
    assert_broken(&home, "not valid XML");
}

/// While the names of the fields are not known, every field can be the word.
#[test]
fn without_settings_an_arabic_letter_in_any_field_counts() {
    let home = TempDir::new().unwrap();
    for sent in [["x", "كتاب", "x"], ["x", "x", "كتاب"]] {
        let command = rewrite(&home, request(sent).to_string());
        command.code(1).stdout("");
    }
}

/// There is no time to test all of `headwords.idx` first, so damage can come to light as a panic.
#[test]
fn an_index_that_is_damaged_inside() {
    let home = home();
    index_lists(&home, &[&["مسؤول"]]);
    // The word is spelled in another way, and the database does not know it.
    let sent = ["مسئول", "responsible", ""];
    assert_card(&home, sent, ["مسئول", "", "", "responsible", "", ""]);
    damage_last_list(&home, "مسؤول");
    let message = "headwords.idx is damaged: run gd-arabic index\n";
    assert_refused(&home, sent, message);
}

/// A lookup analyses the first 400 words of a long text and no more. The card must not know more than the page.
#[test]
fn a_word_behind_the_limit_of_the_lookup() {
    let home = home();
    for (words_before, is_known) in [(399, true), (400, false)] {
        let before = "جاء ".repeat(words_before);
        let marked = match is_known {
            true => format!("{before}<b>كتاب</b>"),
            false => String::new(),
        };
        let card = ["كِتاب", &marked, "book", "test", "كتب", "noun"];
        assert_card(&home, ["كتاب", "test", &format!("{before}كتاب")], card);
    }
}

/// The card has the same reading, roots, split and highlight as the page, plus the meaning and word
/// class of the reading from the test database.
#[test]
fn the_card_says_what_the_page_says() {
    let home = home();
    let sentence =
        "جاء الطلاب بالكتاب وباع \"مكتبة\"، والعلم أمر ثم كتبها داوود وملحا يكتبون ... الشمس قلم";
    for (word, gloss, label) in [
        ("جاء", "came", "verb"),
        ("الطلاب", "student", "noun"),
        ("طالب", "student", "noun"),
        ("طلب", "student", "noun"),
        ("كتاب", "book", "noun"),
        ("كتب", "write", "verb"),
        ("كِتاب", "book", "noun"),
        ("كَتَب", "write", "verb"),
        ("مكتبة", "library", "noun"),
        ("علم", "science", "noun"),
        ("عَلَم", "flag", "noun"),
        // The article in والعلم rules out the verb, leaving the first noun for this lookup.
        ("عَلِم", "science", "noun"),
        ("أمر", "matter · order", "noun"),
        ("أَمْر", "matter · order", "noun"),
        ("أَمَرّ", "more bitter", "noun"),
        ("داوود", "David", "proper noun"),
        ("شمس", "sun", "noun"),
        ("قلم", "", ""),
        ("باع", "sell", "verb"),
        ("ملح", "salt &amp; &lt;pepper&gt;", "noun"),
        ("هذا", "this", "demonstrative"),
        ("قال", "say", "verb"),
    ] {
        let page = Page::new(&home, word, sentence);
        let is_in_sentence = !page.selected().is_empty();
        let text = |class: &str| html_escape(&page.texts(class).concat());

        // The tag of a selected word becomes `<b>`, all others are dropped.
        let line = page.block().lines().next().unwrap().replace(MARKER, "");
        let pieces = line.split('<').filter_map(|piece| piece.split_once('>'));
        let marked = pieces.map(|(tag, text)| match tag.contains("gda-sel") {
            true => format!("<b>{text}</b>"),
            false => text.to_string(),
        });
        let marked = if is_in_sentence {
            marked.collect()
        } else {
            String::new()
        };
        let lemma = page.texts("gda-lemma").pop().unwrap_or(word.to_string());
        let root = text("gda-root").replace("√ ", "").replace(' ', " / ");
        let mut info = label.to_string();
        if is_in_sentence && !page.texts("gda-seg").is_empty() {
            info = format!("{info} · {}", text("gda-seg"));
        }
        let card = [&*lemma, &marked, gloss, "test", &root, &info];
        assert_card(&home, [word, "test", sentence], card);
    }
}

/// The command only reads: it is given the request, and it answers.
#[test]
fn no_file_is_written() {
    let home = home();
    let before = files_below(home.path());
    note(&home, &request(["طالب", "test", "ذهب الطلاب"]));
    assert_refused(&home, ["قلم", "", "القلم"], NOTHING_KNOWN);
    assert_not_arabic(&home, "");
    assert!(files_below(home.path()) == before, "a file has changed");
}
