// SPDX-License-Identifier: GPL-3.0-or-later

//! The page of a lookup, as GoldenDict gets it: where the words of the sentence lead, which of them is
//! highlighted, and what the page says about it.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;

use assert_cmd::prelude::*;
use common::{
    damage_last_list, gd_arabic, home_with_data, index_lists, mini_db_with, real_data, Page,
};
use gd_arabic::headwords::Headwords;
use gd_arabic::morph::Morph;
use gd_arabic::render::block_text;
use gd_arabic::select::{describe, Sentence, MAX_WORDS};
use gd_arabic::text::skeleton;
use serde_json::{json, Value};
use tempfile::TempDir;

/// The folders of a person who has these dictionaries and the small morphology database with these stems
/// added to it.
fn home(stems: &str, dictionaries: &[&[&str]]) -> TempDir {
    let home = home_with_data(&mini_db_with(stems));
    index_lists(&home, dictionaries);
    home
}

/// Dictionary forms with a shadda, as the database writes them: "to gild", "that" and "indeed". The shadda
/// stands before its vowel; in NFC it stands behind it.
const GILD: &str = "ذَه\u{651}\u{64E}ب";
const THAT: &str = "أَن\u{651}\u{64E}";
const INDEED: &str = "إِن\u{651}\u{64E}";

/// `ذَهَب` "to go" and "gold", and `GILD`.
const GOLD: &str = "\
ذهب\tperfect\tdiac:ذَهَب lex:ذَهَب-a_1 root:ذ.ه.ب pattern:1َ2َ3 gloss:go pos_lex_logprob:-3.0
ذهب\tnoun\tdiac:ذَهَب lex:ذَهَب_1 root:ذ.ه.ب pattern:1َ2َ3 gloss:gold pos_lex_logprob:-4.0
ذهب\tperfect\tdiac:ذَه\u{651}\u{64E}ب lex:ذَه\u{651}\u{64E}ب_1 root:ذ.ه.ب pattern:1َ2ّ3 gloss:gild pos_lex_logprob:-5.0
";

/// A word that is a dictionary form itself and a form of another one that has no vowel marks: `قِيل`
/// "talk", and "was said" from `قال`.
const TALK: &str = "\
قيل\tnoun\tdiac:قِيل lex:قِيل_1 root:ق.#.ل pattern:1ِي3 gloss:talk pos_lex_logprob:-2.0
قيل\tpassive\tdiac:قِيل lex:قال-u_1 root:ق.#.ل pattern:1ِي3 gloss:be_said pos_lex_logprob:-2.3
";

#[test]
fn the_dictionary_filter_applies_only_to_a_selected_lemma() {
    let home = home(GOLD, &[&["طالب", "طلب", "ذهب"]]);
    let sentence = "ذهب الطلاب";
    for (query, text) in [("طالب", "طالب"), ("طلب", sentence), (sentence, sentence)] {
        let page = Page::new(&home, query, text);
        assert!(!page.0.contains("<script"), "{query}");
    }
    let page = Page::new(
        &home,
        "طالب",
        "ذهب الطلاب </script><script>alert(1)</script>",
    );
    assert_eq!(page.0.matches("<script").count(), 1);
    assert!(page.0.contains("&lt;/script&gt;"));
    assert!(page.0.contains(r#"<script data-role="nominal""#));
    assert!(page
        .0
        .contains(r#".gd-arabic { font-family: "Noto Naskh Arabic","#));
    assert_eq!(page.selected(), ["الطلاب"]);
}

#[test]
fn a_sentence_without_a_selection() {
    let home = home(GOLD, &[&["ذهب", "طالب", "إلى", "مكتبة", "طلب"]]);
    let sentence = "ذهب الطُّلّاب إلى  «المكتبة» فورا.";
    let expected = "\
<div class=\"gd-arabic\" dir=\"rtl\" lang=\"ar\">\
<div class=\"gda-sentence\">\u{2063}\u{2063}\
<a class=\"gda-w\" href=\"gdlookup://localhost/%D8%B0%D9%87%D8%A8\">ذهب</a> \
<a class=\"gda-w\" href=\"gdlookup://localhost/%D8%B7%D8%A7%D9%84%D8%A8\">الطُّلّاب</a> \
<a class=\"gda-w\" href=\"gdlookup://localhost/%D8%A5%D9%84%D9%89\">إلى</a>  «\
<a class=\"gda-w\" href=\"gdlookup://localhost/%D9%85%D9%83%D8%AA%D8%A8%D8%A9\">المكتبة</a>» \
<span class=\"gda-u\">فورا</span>.</div>
</div>
";
    // The first lookup of a sentence has it as the word as well.
    assert_eq!(Page::new(&home, sentence, sentence).block(), expected);
    assert_eq!(Page::new(&home, "x", sentence).block(), expected);
}

#[test]
fn a_sentence_with_a_selection() {
    let home = home("", &[&["علم", "طالب"]]);
    let page = Page::new(&home, "علم", "قال الطالب: والعلم.");
    let expected = "\
<div class=\"gd-arabic\" dir=\"rtl\" lang=\"ar\">\
<div class=\"gda-sentence\">\u{2063}\u{2063}\
<span class=\"gda-u\">قال</span> \
<a class=\"gda-w\" href=\"gdlookup://localhost/%D8%B7%D8%A7%D9%84%D8%A8\">الطالب</a>: \
<a class=\"gda-w gda-sel\" href=\"gdlookup://localhost/%D8%B9%D9%84%D9%85\">والعلم</a>.</div>
<div class=\"gda-info\">
<div class=\"gda-main\">\
<span class=\"gda-seg\">و + ال + علم</span> \
<a class=\"gda-lemma\" href=\"gdlookup://localhost/%D8%B9%D9%84%D9%85\">عِلْم</a> \
<span class=\"gda-root\"><span dir=\"ltr\">√</span> <a href=\"gdlookup://localhost/%D8%B9%D9%84%D9%85\">علم</a></span></div>
<div class=\"gda-alt\">\
<a href=\"gdlookup://localhost/%D8%B9%D9%8E%D9%84%D9%8E%D9%85\">عَلَم</a></div>
</div>
</div>
";
    assert_eq!(page.block(), expected);
}

#[test]
fn a_word_links_to_its_first_dictionary_form_that_a_dictionary_has() {
    // The first reading of `كتب` is the plural of `كتاب`.
    let home = home("", &[&["كتب"]]);
    let page = Page::new(&home, "كتب", "كتب الطالب");
    assert_eq!(page.links("gda-sentence"), [["كتب", "كتب"]]);
    assert_eq!(page.texts("gda-main"), ["كَتَب √ كتب"]);
    // What comes before it is told, but it leads nowhere.
    assert_eq!(page.texts("gda-alt"), ["كِتاب"]);
    assert_eq!(page.links("gda-alt"), [[""; 2]; 0]);
}

#[test]
fn at_most_three_readings_before_the_chosen_one_are_listed() {
    let name = |number| {
        format!(
            "سمك\tname\tdiac:سَمَك{number} lex:سَمَك{number}_1 root:NTWS pattern:سَمَك gloss:name-{number} \
             pos_lex_logprob:-{number}\n"
        )
    };
    let noun =
        "سمك\tnoun\tdiac:سُمْك lex:سُمْك_1 root:NTWS pattern:سُمْك gloss:thickness pos_lex_logprob:-7\n";
    let stems = (1..6).map(name).collect::<String>() + noun;
    let home = home(&stems, &[&["سمك"]]);
    let page = Page::new(&home, "سمك", "سمك");
    assert_eq!(page.texts("gda-main"), ["سُمْك"]);
    let expected = "سَمَك1 · سَمَك2 · سَمَك3";
    assert_eq!(page.texts("gda-alt"), [expected]);
}

#[test]
fn a_word_links_to_its_root_when_no_dictionary_has_its_dictionary_form() {
    let home = home("", &[&["ك ت ب", "قيل"], &["قول"]]);
    let page = Page::new(&home, "كتب", "قال: المكتبة");
    assert_eq!(
        page.links("gda-sentence"),
        [["قال", "قول"], ["المكتبة", "كتب"]]
    );
    assert_eq!(page.selected(), ["المكتبة"]);
    // The dictionary form is no link, because nothing would be found.
    assert_eq!(page.texts("gda-lemma"), ["مَكْتَبَة"]);
    assert_eq!(page.links("gda-main"), [["كتب", "كتب"]]);
}

#[test]
fn a_root_comes_before_a_headword_that_is_spelled_like_the_word() {
    let home = home("", &[&["ك ت ب", "كتابها"]]);
    let page = Page::new(&home, "x", "كتابها x");
    assert_eq!(page.links("gda-sentence"), [["كتابها", "كتب"]]);
}

#[test]
fn the_root_of_a_less_probable_reading_is_no_target() {
    let name = "مكتبه\tname\tdiac:مَكْتَبَة lex:مَكْتَبَة_2 root:NTWS pattern:مَكْتَبَة gloss:Maktaba pos_lex_logprob:-1\n";
    let home = home(name, &[&["ك ت ب"]]);
    let page = Page::new(&home, "مكتبة", "مكتبة x");
    assert_eq!(page.texts("gda-main"), ["مَكْتَبَة"]);
    assert_eq!(page.texts("gda-alt"), [""; 0]);
    page.assert_no_links();
}

#[test]
fn a_word_without_a_reading_links_to_the_headword_in_it() {
    for (dictionary, token, expected) in [
        // The word as it is spelled, whatever its vowel marks.
        (&["سمكة"][..], "سَمَكَةٌ", Some("سمكة")),
        // A single letter as well.
        (&["و"], "و", Some("و")),
        // As a dictionary spells it, not as it was typed: the letters of a Persian keyboard, another
        // hamza.
        (&["مكسيكي"], "مکسیکی", Some("مكسيكي")),
        (&["مسؤولية"], "مسئولية", Some("مسؤولية")),
        // Without the short words in front and behind. The rest keeps its hamza.
        (&["إيميل"], "بالإيميل", Some("إيميل")),
        (&["إيميل"], "وبإيميله", Some("إيميل")),
        (&["إيميل"], "وبالإيميل", Some("إيميل")),
        (&["مسؤولية"], "والمسئولية", Some("مسؤولية")),
        // As little as possible is cut off, and rather at the end than in front.
        (&["لمبات", "مبات", "لمبا"], "للمبات", Some("لمبات")),
        (&["نانا", "ونا"], "ونانا", Some("نانا")),
        (&["بوك", "كبو"], "كبوك", Some("كبو")),
        // Two letters are a word, but one is none, and the parts must not overlap.
        (&["يد"], "ويد", Some("يد")),
        (&["س", "ه"], "وسه", None),
        (&["ها"], "ها", Some("ها")),
        (&["هه"], "هها", None),
        // No headword is in this one.
        (&["كتب"], "سمكة", None),
    ] {
        let home = home("", &[dictionary]);
        let page = Page::new(&home, "x", &format!("{token} x"));
        match expected {
            Some(target) => assert_eq!(page.links("gda-sentence"), [[token, target]]),
            None => {
                page.assert_no_links();
                assert_eq!(page.texts("gda-u"), [token]);
            }
        }
    }
}

#[test]
fn a_word_that_no_dictionary_has_is_plain_text() {
    let home = home("", &[&["كتاب"]]);
    let page = Page::new(&home, "سمكة", "سمكة");
    let expected = "\
<div class=\"gd-arabic\" dir=\"rtl\" lang=\"ar\">\
<div class=\"gda-sentence\">\u{2063}\u{2063}<span class=\"gda-u gda-sel\">سمكة</span></div>
<div class=\"gda-none\" dir=\"ltr\">no entry found</div>
</div>
";
    assert_eq!(page.block(), expected);

    // The line is for a single word only, and only when a dictionary has nothing for it.
    let page = Page::new(&home, "سمكة", "سمكة سمكة");
    assert_eq!(page.selected(), ["سمكة", "سمكة"]);
    assert_eq!(page.texts("gda-none"), [""; 0]);
    let page = Page::new(&home, "كتاب", "كتاب");
    assert_eq!(page.texts("gda-none"), [""; 0]);

    // What is known about the word is said all the same.
    let page = Page::new(&home, "شمس", "«شمس»");
    assert_eq!(page.texts("gda-main"), ["شَمْس"]);
    assert_eq!(page.texts("gda-none"), ["no entry found"]);
    page.assert_no_links();
}

/// "no entry found" is about the word in the search bar. The looked-up word can be another one.
#[test]
fn no_entry_found_stands_right_under_the_word_that_has_none() {
    let home = home("", &[&["كتاب"]]);
    for (word, sentence, expected) in [
        ("شمس", "شمس", ["شمس", "no entry found", "شَمْس"]),
        // After a typing mistake the reader has gone back to the page before. The search bar still has
        // the mistake.
        ("كتاب", "كتابب", ["كتابب", "no entry found", "كِتاب"]),
    ] {
        let page = Page::new(&home, word, sentence);
        let text = page.texts("gd-arabic").concat().replace('\u{2063}', "");
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(lines, expected);
    }
}

#[test]
fn a_dictionary_form_that_a_dictionary_spells_with_another_hamza_is_a_target() {
    let stem = "مسؤول\tnoun\tdiac:مَسْؤُول lex:مَسْؤُول_1 root:NTWS pattern:مَسْؤُول gloss:official pos_lex_logprob:-4\n";
    let home = home(stem, &[&["مسئول"]]);
    let page = Page::new(&home, "مسؤول", "قال المسؤول");
    // The link table leads from the dictionary form to the spelling that the dictionary has.
    assert_eq!(page.links("gda-sentence"), [["المسؤول", "مسؤول"]]);
    assert_eq!(page.links("gda-main"), [["مَسْؤُول", "مسؤول"]]);
}

#[test]
fn a_dictionary_form_that_a_dictionary_spells_without_its_hamza_is_no_target() {
    let stem =
        "اكل\tnoun\tdiac:أَكْل lex:أَكْل_1 root:NTWS pattern:أَكْل gloss:food pos_lex_logprob:-4\n";
    let home = home(stem, &[&["اكل"]]);
    let page = Page::new(&home, "x", "أكل أكل");
    page.assert_no_links();
    assert_eq!(page.texts("gda-u"), ["أكل", "أكل"]);
    // Who leaves the hamza out gets what the dictionary has.
    let page = Page::new(&home, "x", "اكل");
    assert_eq!(page.links("gda-sentence"), [["اكل", "اكل"]]);
}

/// The rules that find the clicked word, each where those before it find nothing.
#[test]
fn what_a_looked_up_word_selects() {
    let lists = [
        &["ذهب", "طالب", "علم", "قال", "قيل", "كتاب", "كتب"][..],
        &["ط ل ب", "ك ت ب", "إيميل", "أمر", "امر"],
    ];
    let home = home(&format!("{GOLD}{TALK}"), &lists);
    let gild = format!("{GILD} √ ذهب");
    for (word, sentence, selected, main) in [
        // A link to another reading: its dictionary form with vowel marks.
        ("عَلَم", "قال: العلم", "العلم", "ال + علم عَلَم √ علم"),
        (GILD, "قال: ذهب", "ذهب", &gild),
        // The same marks in the order of NFC.
        ("ذَهَ\u{651}ب", "قال: ذهب", "ذهب", &gild),
        // The link of a word in the sentence.
        ("طالب", "قال الطلاب", "الطلاب", "ال + طلاب طالِب √ طلب"),
        ("إيميل", "قال: بالإيميل", "بالإيميل", ""),
        // A link to a root.
        ("طلب", "قال الطلاب", "الطلاب", "ال + طلاب طالِب √ طلب"),
        // The root in a spelling that the page has no link for.
        ("امر", "قال الأمر", "الأمر", "ال + أمر أَمْر √ أمر"),
        // The root `كتب` of the first reading, and not the verb `كَتَب`.
        ("كتب", "قال: كتب", "كتب", "كِتاب √ كتب"),
        // A link to another reading whose dictionary form has no vowel marks.
        ("قال", "الطلاب: قيل", "قيل", "قال √ قيل"),
        // The word as it stands in the sentence, and nearly so.
        ("الطلاب", "قال الطلاب", "الطلاب", "ال + طلاب طالِب √ طلب"),
        ("الطُّلّاب", "قال الطلاب", "الطلاب", "ال + طلاب طالِب √ طلب"),
        ("المسؤول", "قال المسئول", "المسئول", ""),
        ("مسئولية", "مسئولية: مسؤولية", "مسئولية", ""),
        // Quran print writes this hamza on a tatweel. It counts like the letter in an ordinary text.
        ("شيئا", "شيءا: شَيْـًٔا", "شَيْـًٔا", ""),
        ("شيءا", "قال: شَيْـًٔا", "شَيْـًٔا", ""),
        // What stands around the word does not count.
        ("كتاب؟", "هذا كتاب", "كتاب", "كِتاب √ كتب"),
        ("«كتاب»", "هذا كتاب", "كتاب", "كِتاب √ كتب"),
    ] {
        let page = Page::new(&home, word, sentence);
        assert_eq!(page.selected(), [selected], "{word}");
        // A word without a reading is highlighted, but there is nothing to say about it.
        let main: &[&str] = if main.is_empty() { &[] } else { &[main] };
        assert_eq!(page.texts("gda-main"), main, "{word}");
        assert_eq!(page.texts("gda-info").is_empty(), main.is_empty(), "{word}");
    }
}

#[test]
fn all_words_that_a_rule_finds_are_selected_and_the_first_one_is_described() {
    let home = home("", &[&["طالب", "كتاب", "مكتبة"], &["كتب"]]);
    let page = Page::new(&home, "طالب", "قال الطلاب: والطالب، للطالب.");
    // The test database has no prefix `لل`. The last word has no reading, but a link like the others.
    assert_eq!(page.selected(), ["الطلاب", "والطالب", "للطالب"]);
    assert_eq!(page.texts("gda-main"), ["ال + طلاب طالِب"]);
    // Two words of one root.
    let page = Page::new(&home, "كتب", "الطالب والمكتبة والكتاب");
    assert_eq!(page.selected(), ["والمكتبة", "والكتاب"]);
    assert_eq!(page.texts("gda-main"), ["و + ال + مكتبة مَكْتَبَة √ كتب"]);
    // The link of a word comes before the root of others.
    let page = Page::new(&home, "كتاب", "المكتبة: كتابها");
    assert_eq!(page.selected(), ["كتابها"]);
}

#[test]
fn a_text_of_several_words_selects_nothing() {
    let home = home("", &[&["كتاب", "قال", "طالب", "أتو|أتا"]]);
    // GoldenDict puts backslashes into the sentence, but not into the word.
    let typed = r"قال الطالب \[1\]: كتاب\?";
    let page = Page::new(&home, "قال الطالب [1]: كتاب?", typed);
    assert_eq!(
        page.texts("gda-sentence"),
        ["\u{2063}\u{2063}قال الطالب [1]: كتاب?"]
    );
    assert!(!page.0.contains('\\'));
    for word in [
        "قال الطالب [1]: كتاب?",
        "كتاب كبير",
        "قال كتاب",
        "أتو|أتا",
        "book",
        "",
        "؟",
    ] {
        let page = Page::new(&home, word, typed);
        assert_eq!(page.selected(), [""; 0], "{word}");
        assert_eq!(page.texts("gda-info"), [""; 0], "{word}");
    }
}

#[test]
fn a_single_word_is_described_by_its_chosen_reading() {
    let name = "كتابها\tnoun\tdiac:كِتابها lex:كِتابها_1 root:NTWS pattern:كِتابها gloss:Kitabha\n";
    let home = home(name, &[&["كتاب", "كتابها", "علم", "شيئا"]]);
    // The name is spelled exactly like the word.
    let page = Page::new(&home, "كتابها", "كتابها");
    assert_eq!(page.selected(), ["كتابها"]);
    assert_eq!(page.texts("gda-main"), ["كتاب + ها كِتاب"]);
    assert_eq!(page.links("gda-alt"), [["كِتابها", "كِتابها"]]);
    // The program is started without a sentence, or with one in another language.
    for sentence in ["", "book"] {
        assert_eq!(Page::new(&home, "كتابها", sentence).0, page.0);
    }
    // In a longer sentence the same word means the name: its link is there.
    let page = Page::new(&home, "كتابها", "هذا كتابها");
    assert_eq!(page.texts("gda-main"), ["كِتابها"]);

    // Quran print writes this hamza on a tatweel. There is no reading.
    let page = Page::new(&home, "شَيْـًٔا", "شَيْـًٔا");
    assert_eq!(page.selected(), ["شَيْـًٔا"]);
    assert_eq!(page.links("gda-sentence"), [["شَيْـًٔا", "شيئا"]]);
    assert_eq!(page.texts("gda-info"), [""; 0]);

    // After a click on another reading the looked-up word has marks that the sentence has not.
    let page = Page::new(&home, "عَلَم", "علم");
    assert_eq!(page.texts("gda-main"), ["عَلَم √ علم"]);
    // Typed with the marks it is a single word again, and the marks decide between the readings.
    let page = Page::new(&home, "عَلِم", "عَلِم");
    assert_eq!(page.texts("gda-main"), ["عَلِم √ علم"]);
}

#[test]
fn a_single_word_may_have_its_vowel_marks_in_another_order() {
    let stems = "\
علم\tperfect\tdiac:عَلَّم lex:عَلَّم_1 root:ع.ل.م pattern:1َ2ّ3 gloss:teach pos_lex_logprob:-4
علمها\tnoun\tdiac:عَلَّمها lex:عَلَّمها_1 root:NTWS pattern:عَلَّمها gloss:Allamha
";
    let home = home(stems, &[&["علم", "علمها"]]);
    let [vowel_first, shadda_first] = ["عَل\u{64E}\u{651}مها", "عَل\u{651}\u{64E}مها"];
    for (word, sentence) in [(vowel_first, shadda_first), (shadda_first, vowel_first)] {
        let page = Page::new(&home, word, sentence);
        assert_eq!(page.selected(), [sentence]);
        // It is the same word, so its chosen reading counts, and not the name that is spelled like it.
        assert_eq!(page.texts("gda-lemma"), ["عَلَّم"]);
    }
}

#[test]
fn a_word_that_is_not_in_the_sentence_is_described_as_well() {
    let home = home(GOLD, &[&["ذهب", "علم", "باع", "قال", "بوع"]]);
    let page = Page::new(&home, "علم", "قال الطالب");
    assert_eq!(page.selected(), [""; 0]);
    assert_eq!(page.texts("gda-main"), ["عِلْم √ علم"]);
    // The next page does not know this one, so the vowel marks have to say which reading is meant.
    assert_eq!(page.links("gda-main"), [["عِلْم", "عِلْم"], ["علم", "علم"]]);
    assert_eq!(page.texts("gda-alt"), ["عَلِم · عَلَم"]);
    assert_eq!(page.links("gda-alt"), [["عَلِم", "عَلِم"], ["عَلَم", "عَلَم"]]);
    let page = Page::new(&home, "عَلَم", "قال الطالب");
    assert_eq!(page.texts("gda-main"), ["عَلَم √ علم"]);

    // Another reading that the next page would not describe is no link.
    let page = Page::new(&home, "ذهب", "قال الطالب");
    assert_eq!(page.texts("gda-main"), ["ذَهَب √ ذهب"]);
    assert_eq!(page.texts("gda-alt"), [GILD]);
    assert_eq!(page.links("gda-alt"), [[GILD, GILD]]);
    // But the first one always is, because it is the way to the entries of the word: from the plural
    // `أبواع` to the noun `باع`, although that is first of all a verb.
    let page = Page::new(&home, "أبواع", "قال الطالب");
    assert_eq!(page.links("gda-main"), [["باع", "باع"], ["بوع", "بوع"]]);
    let page = Page::new(&home, "باع", "قال الطالب");
    assert_eq!(page.texts("gda-main"), ["باع √ بوع"]);

    // A word without a reading has nothing to describe.
    let page = Page::new(&home, "سمكة", "قال الطالب");
    assert_eq!(page.texts("gda-info"), [""; 0]);
}

#[test]
fn a_click_on_another_reading_makes_it_the_described_one() {
    let home = home(GOLD, &[&["ذهب"]]);
    let sentence = "ذهب الطالب";
    let page = Page::new(&home, "ذهب", sentence);
    assert_eq!(page.texts("gda-main"), ["ذَهَب √ ذهب"]);
    assert_eq!(page.links("gda-main"), [["ذَهَب", "ذهب"], ["ذهب", "ذهب"]]);
    // Verb and noun have the same dictionary form, so a click could not tell them apart.
    assert_eq!(page.texts("gda-alt"), [GILD]);
    assert_eq!(page.links("gda-alt"), [[GILD, GILD]]);

    let page = Page::new(&home, GILD, sentence);
    assert_eq!(page.selected(), ["ذهب"]);
    assert_eq!(page.texts("gda-main"), [format!("{GILD} √ ذهب")]);
    // With its vowel marks the link keeps this reading. Without them it would be that of the word.
    assert_eq!(page.links("gda-main"), [[GILD, GILD], ["ذهب", "ذهب"]]);
    assert_eq!(page.links("gda-alt"), [["ذَهَب", "ذهب"]]);
}

#[test]
fn dictionary_forms_without_vowel_marks() {
    let hot = "حار\tnoun\tdiac:حارّ lex:حارّ_1 root:ح.ر.ر pattern:1ا2ّ gloss:hot";
    let confused = "حار\tperfect\tdiac:حار lex:حار-u_1 root:ح.#.ر pattern:1ا3 gloss:be_confused";
    let pair = |hot_number, confused_number| {
        format!(
            "{hot} pos_lex_logprob:{hot_number}\n{confused} pos_lex_logprob:{confused_number}\n"
        )
    };
    // The link of the second reading would be that of the word itself.
    let home_1 = home(&pair(-4, -5), &[&["حار"]]);
    let page = Page::new(&home_1, "حار", "حار قال");
    assert_eq!(page.links("gda-main"), [["حارّ", "حار"]]);
    assert_eq!(page.texts("gda-alt"), ["حار"]);
    assert_eq!(page.links("gda-alt"), [[""; 2]; 0]);
    // The other way round the marks tell the second one apart.
    let home_2 = home(&pair(-5, -4), &[&["حار"]]);
    let page = Page::new(&home_2, "حار", "حار قال");
    assert_eq!(page.links("gda-main"), [["حار", "حار"]]);
    assert_eq!(page.links("gda-alt"), [["حارّ", "حارّ"]]);
    let page = Page::new(&home_2, "حارّ", "حار قال");
    assert_eq!(page.texts("gda-main"), ["حارّ"]);
    // The same with two readings that differ in nothing but the dictionary form.
    let quarter =
        "حار\tnoun\tdiac:حار lex:حار_1 root:ح.ر.ر pattern:1ا3 gloss:quarter pos_lex_logprob:-5\n";
    let home_3 = home(&format!("{hot} pos_lex_logprob:-4\n{quarter}"), &[&["حار"]]);
    let page = Page::new(&home_3, "حار", "حار قال");
    assert_eq!(page.texts("gda-alt"), ["حار"]);
    assert_eq!(page.links("gda-alt"), [[""; 2]; 0]);

    // `آن` is only a reading of `أن` when the hamza is read in another way. A click on it would not
    // find the word again.
    let time = "ان\tnoun\tdiac:آن lex:آن_1 root:NTWS pattern:آن gloss:time pos_lex_logprob:-3\n";
    let home_4 = home(time, &[&["أن", "آن", "إن"]]);
    let page = Page::new(&home_4, "أن", "أن قال");
    assert_eq!(page.texts("gda-lemma"), [THAT]);
    let others = [format!("{INDEED} · آن")];
    assert_eq!(page.texts("gda-alt"), others);
    assert_eq!(page.links("gda-alt"), [[INDEED, INDEED]]);
    assert_eq!(Page::new(&home_4, "آن", "أن قال").selected(), [""; 0]);

    // Another reading with a key of its own needs no marks, and the click finds it.
    let home_5 = home(TALK, &[&["قيل", "قال"]]);
    let page = Page::new(&home_5, "قيل", "قيل كتاب");
    assert_eq!(page.texts("gda-main"), ["قِيل √ قيل"]);
    assert_eq!(page.links("gda-alt"), [["قال", "قال"]]);
    let page = Page::new(&home_5, "قال", "قيل كتاب");
    assert_eq!(page.texts("gda-main"), ["قال √ قيل"]);
    assert_eq!(page.links("gda-main"), [["قال", "قال"], ["قيل", "قيل"]]);
}

#[test]
fn two_readings_that_differ_only_in_their_root() {
    let flag =
        "علم\tnoun\tdiac:عَلَم lex:عَلَم_2 root:ع.ل.ل pattern:عَلَم gloss:mark pos_lex_logprob:-6\n";
    let home = home(flag, &[&["علم", "علل"]]);
    let page = Page::new(&home, "علم", "علم قال");
    assert_eq!(page.texts("gda-alt"), ["عَلِم · عَلَم"]);
    // A click would show the first of the two in both cases.
    assert_eq!(page.links("gda-alt"), [["عَلِم", "عَلِم"], ["عَلَم", "عَلَم"]]);

    // The other root selects the second one. Its dictionary form is plain text, so the link to
    // the first one still belongs in the alternatives, even though it has the same spelling.
    let page = Page::new(&home, "علل", "علم قال");
    assert_eq!(page.texts("gda-main"), ["عَلَم √ علل"]);
    assert_eq!(page.links("gda-main"), [["علل", "علل"]]);
    assert_eq!(page.links("gda-alt").last().unwrap(), &["عَلَم", "عَلَم"]);
}

#[test]
fn an_alternative_keeps_its_place_when_only_the_later_reading_has_a_link() {
    // A word from an article. The noun باع is first among the alternatives, but a lookup of باع
    // itself gives the verb. The link therefore belongs to the last reading.
    let stems = "\
سمك\tnoun\tdiac:سَمَك lex:سَمَك_1 root:س.م.ك pattern:1َ2َ3 gloss:fish pos_lex_logprob:-2
سمك\tnoun\tdiac:سَمَك lex:باع_1 root:ب.#.ع pattern:1ا3 gloss:fathom pos_lex_logprob:-3
سمك\tnoun\tdiac:سَمَك lex:كِتاب_1 root:ك.ت.ب pattern:1ِ2ا3 gloss:book pos_lex_logprob:-4
سمك\tperfect\tdiac:سَمَك lex:باع-i_1 root:ب.#.ع pattern:1ا3 gloss:sold pos_lex_logprob:-5
";
    let home = home(stems, &[&["سمك", "باع", "كتاب"]]);
    let page = Page::new(&home, "سمك", "قال الطالب");
    assert_eq!(page.texts("gda-alt"), ["باع · كِتاب"]);
    assert_eq!(page.links("gda-alt"), [["باع", "باع"], ["كِتاب", "كِتاب"]]);
}

#[test]
fn two_orders_of_the_same_vowel_marks_give_one_alternative() {
    let other = "ذهب\tnoun\tdiac:ذَهَ\u{651}ب lex:ذَهَ\u{651}ب_1 root:ذ.ه.ب pattern:1َ2ّ3 gloss:other pos_lex_logprob:-6\n";
    let home = home(&format!("{GOLD}{other}"), &[&["ذهب"]]);
    let page = Page::new(&home, "ذهب", "ذهب الطالب");
    assert_eq!(page.texts("gda-alt"), [GILD]);
    assert_eq!(page.links("gda-alt"), [[GILD, GILD]]);
    let page = Page::new(&home, GILD, "ذهب الطالب");
    assert_eq!(page.texts("gda-alt"), ["ذَهَب"]);
}

#[test]
fn a_later_link_keeps_the_mark_order_of_the_reading_it_opens() {
    // The noun has the vowel first and no link. The verb spells the same form with shadda first.
    let stems = "\
سمك\tnoun\tdiac:سَمَك lex:سَمَك_1 root:س.م.ك pattern:1َ2َ3 gloss:fish pos_lex_logprob:-2
سمك\tnoun\tdiac:سَمَك lex:ذَهَ\u{651}ب_1 root:ذ.ه.ب pattern:1َ2ّ3 gloss:other pos_lex_logprob:-3
سمك\tperfect\tdiac:سَمَك lex:ذَه\u{651}\u{64E}ب_1 root:ذ.ه.ب pattern:1َ2ّ3 gloss:gild pos_lex_logprob:-4
";
    let home = home(&format!("{GOLD}{stems}"), &[&["سمك", "ذهب"]]);
    let page = Page::new(&home, "سمك", "قال الطالب");
    assert_eq!(page.links("gda-alt"), [[GILD, GILD]]);
    let after = Page::new(&home, GILD, "قال الطالب");
    assert_eq!(page.texts("gda-alt"), after.texts("gda-lemma"));
}

#[test]
fn links_that_choose_different_words_must_not_be_merged() {
    // Both words have the noun ذَهَب among their readings. With the vowel marks the link
    // selects both words, but the unmarked link goes straight to the second one.
    let extra = "\
سمك\tnoun\tdiac:سَمَك lex:سَمَك_1 root:س.م.ك pattern:1َ2َ3 gloss:fish pos_lex_logprob:-2
سمك\tnoun\tdiac:سَمَك lex:ذَهَب_1 root:ذ.ه.ب pattern:1َ2َ3 gloss:gold pos_lex_logprob:-3
";
    let home = home(&format!("{GOLD}{extra}"), &[&["ذهب", "سمك"]]);
    let sentence = "سمك ذهب";
    let page = Page::new(&home, GILD, sentence);
    assert_eq!(page.selected(), ["ذهب"]);
    assert_eq!(Page::new(&home, "ذهب", sentence).selected(), ["ذهب"]);
    assert_eq!(Page::new(&home, "ذَهَب", sentence).selected(), ["سمك", "ذهب"]);
    assert_eq!(page.links("gda-alt"), [["ذَهَب", "ذهب"], ["ذَهَب", "ذَهَب"]]);
}

#[test]
fn a_dictionary_form_stays_a_link_when_an_earlier_word_has_it_too() {
    let home = home("", &[&["كتاب"]]);
    let page = Page::new(&home, "وكتاب", "كتب: وكتاب");
    assert_eq!(page.selected(), ["وكتاب"]);
    assert_eq!(page.links("gda-main"), [["كِتاب", "كتاب"]]);
    let page = Page::new(&home, "كتاب", "كتب: وكتاب");
    assert_eq!(page.selected(), ["كتب", "وكتاب"]);
}

#[test]
fn a_click_on_a_root_keeps_the_reading_that_has_it() {
    // The root of the first reading of `كتب`, `كِتاب`, is spelled like the second reading, `كَتَب`.
    let home = home("", &[&["كتاب", "كتب"]]);
    let page = Page::new(&home, "كتاب", "كتب الطالب");
    assert_eq!(page.links("gda-main"), [["كِتاب", "كتاب"], ["كتب", "كتب"]]);
    let page = Page::new(&home, "كتب", "كتب الطالب");
    assert_eq!(page.texts("gda-main"), ["كِتاب √ كتب"]);
}

#[test]
fn the_roots_on_the_page() {
    let stems = "\
دعا\tperfect\tdiac:دَعا lex:دَعا-u_1 root:د.ع.# pattern:1َ2ا gloss:call pos_lex_logprob:-3
هنا\tadverb\tdiac:هُنا lex:هُنا_1 root:ه.ن.# pattern:1ُ2ا gloss:here pos_lex_logprob:-2
فقط\tadverb\tdiac:فَقَط lex:فَقَط_1 root:ف.ق.ط pattern:1َ2َ3 gloss:only pos_lex_logprob:-2
";
    let lists = [
        &["دعا", "هنا", "فقط", "إلى", "قال", "طالب"][..],
        &["هنأ", "هنا", "ألي", "إلى", "ولي", "قول", "ق ي ل"],
    ];
    let with_roots = |word, expected: &[&str]| {
        let home = home(stems, &lists);
        let page = Page::new(&home, word, word);
        assert_eq!(page.texts("gda-root"), expected, "{word}");
        // A root link looks its own letters up.
        for [shown, target] in page.links("gda-root") {
            assert_eq!(shown, target);
        }
        page.links("gda-root").len()
    };
    assert_eq!(with_roots("قال", &["√ قول قيل"]), 2);
    // Both roots of `دعا` begin with the only spelling that is there.
    assert_eq!(with_roots("دعا", &["√ دعا"]), 1);
    assert_eq!(with_roots("فقط", &["√ فقط"]), 1);
    // An adverb with a masked letter, a function word, a root that no dictionary has.
    for word in ["هنا", "إلى", "طالب"] {
        assert_eq!(with_roots(word, &[]), 0);
    }
}

#[test]
fn a_word_with_one_reading_has_no_line_for_others() {
    let home = home("", &[&["كتاب"]]);
    let page = Page::new(&home, "كتاب", "كتاب");
    assert_eq!(page.texts("gda-main"), ["كِتاب"]);
    assert_eq!(page.links("gda-main"), [["كِتاب", "كتاب"]]);
    assert_eq!(page.texts("gda-alt"), [""; 0]);
}

#[test]
fn six_other_readings_are_shown_and_a_click_reaches_no_more() {
    // Nine readings of `بر`, which differ in the last letter of the dictionary form.
    let stems = ["ا", "ب", "ت", "ث", "ج", "ح", "خ", "د", "ذ"].map(|letter| {
        format!("بر\tnoun\tdiac:بَر lex:بَر{letter}_1 root:NTWS pattern:بَر gloss:{letter} pos_lex_logprob:-4\n")
    });
    let keys = [
        "برا", "برب", "برت", "برث", "برج", "برح", "برخ", "برد", "برذ",
    ];
    let home = home(&stems.concat(), &[&keys[1..]]);
    let page = Page::new(&home, "برب", "بر قال");
    assert_eq!(page.texts("gda-lemma"), ["بَرب"]);
    // The first one stands before the chosen one, the last one is too far behind it.
    let shown: Vec<String> = page.links("gda-alt").concat();
    assert_eq!(shown.len(), 2 * 6, "{shown:?}");
    assert!(page.texts("gda-alt")[0].starts_with("بَرا · بَرت"));
    assert!(shown.contains(&"بَرد".to_string()) && !shown.contains(&"بَرذ".to_string()));
    assert_eq!(Page::new(&home, "بَرد", "بر قال").selected(), ["بر"]);
    assert_eq!(Page::new(&home, "بَرذ", "بر قال").selected(), [""; 0]);
    assert_eq!(Page::new(&home, "برذ", "بر قال").selected(), [""; 0]);
}

#[test]
fn the_text_of_the_sentence_is_shown_as_it_was_typed() {
    let home = home("", &[&["كتاب", "مكسيكي"]]);
    let sentence = " <b>كِـتـابٌ</b>\t& \"مکسیکی\" 'x'\n«كتا\u{200D}ب»\r\n";
    let page = Page::new(&home, "x", sentence);
    let line = page.block().lines().next().unwrap();
    assert!(line.starts_with(
        "<div class=\"gd-arabic\" dir=\"rtl\" lang=\"ar\">\
         <div class=\"gda-sentence\">\u{2063}\u{2063} &lt;b&gt;<a class=\"gda-w\" href=\"gdlookup://localhost/"
    ));
    assert!(line.contains("</a>&lt;/b&gt;\t&amp; &quot;<a class=\"gda-w\""));
    assert!(line.contains("&quot; &#39;x&#39;<br>«<a"));
    assert!(line.ends_with("</a>»<br></div>"), "{line}");
    let shown = page.texts("gda-sentence").concat();
    let typed = sentence.replace("\r\n", "").replace('\n', "");
    assert_eq!(shown, format!("\u{2063}\u{2063}{typed}"));
    // The letters of a Persian keyboard are shown, but the link has the Arabic ones.
    let targets = [
        ["كِـتـابٌ", "كتاب"],
        ["مکسیکی", "مكسيكي"],
        ["كتا\u{200D}ب", "كتاب"],
    ];
    assert_eq!(page.links("gda-sentence"), targets);
}

/// The spelling and the split are escaped. The meanings never enter the HTML, even in attributes.
#[test]
fn the_page_escapes_forms_and_omits_meanings_and_word_classes() {
    let stems = "\
سمك\tnoun\tdiac:سَم&ك lex:سَم&ك_1 root:NTWS pattern:سَمَك gloss:fish_&_<chips> pos_lex_logprob:-4
سمك\tnoun\tdiac:سُم<ك lex:سُم<ك_1 root:NTWS pattern:سُمْك gloss:<thick>_&_thin pos_lex_logprob:-5
";
    let home = home(stems, &[&["سم&ك"]]);
    // The second page is about a word that is not in the sentence. There the dictionary form is a link.
    for (sentence, links) in [("السمك قال", 0), ("قال", 1)] {
        let page = Page::new(&home, "السمك", sentence);
        assert_eq!(page.texts("gda-main"), ["ال + سم&ك سَم&ك"]);
        assert_eq!(page.texts("gda-alt"), ["سُم<ك"]);
        assert_eq!(page.links("gda-info").len(), links);
        for hidden in [
            "fish",
            "chips",
            "thick",
            "thin",
            "noun",
            "gda-gloss",
            "gda-pos",
        ] {
            assert!(!page.0.contains(hidden), "{hidden} in {}", page.0);
        }
    }
}

/// GoldenDict can send what a person sees of the page to Anki. The Anki step compares it with `block_text`.
#[test]
fn the_text_of_the_block_is_what_a_person_sees() {
    let home = home(GOLD, &[&["ذهب", "طالب", "كتاب", "كتب"], &["طلب"]]);
    let data = home.path().join("data/gd-arabic");
    let morph = Morph::open(&data.join("morph.idx")).unwrap();
    let headwords = Headwords::open(&data.join("headwords.idx")).unwrap();
    for (word, sentence, has_others) in [
        ("x", "ذهب الطلاب <إلى> \"المكتبة\" & فورا.", false),
        ("طالب", "ذهب الطلاب إلى المكتبة", false),
        ("ذَهَب", "ذهب الطلاب إلى المكتبة", true),
        ("كتب", "ذهب الطلاب", true),
        ("كتاب", "فورا", false),
        ("كتب", "كتب", true),
    ] {
        let page = Page::new(&home, word, sentence);
        let sentence = Sentence::new(&morph, &headwords, sentence, MAX_WORDS);
        let [first, others] = block_text(&sentence, word);
        assert_eq!(!others.is_empty(), has_others, "{word}");
        assert_eq!(others, page.texts("gda-alt").concat());
        let seen = page.texts("gd-arabic").concat();
        assert_eq!(first + &others, seen.replace('\n', ""));
    }
}

#[test]
fn a_very_long_text_is_not_analysed_to_its_end() {
    let home = home("", &[&["كتاب", "مكتبة"]]);
    let sentence = "كتاب ".repeat(400) + "المكتبة";
    let page = Page::new(&home, "مكتبة", &sentence);
    assert_eq!(page.links("gda-sentence").len(), 400);
    assert_eq!(page.texts("gda-u"), ["المكتبة"]);
    // It cannot be selected either, so the word is described as one of its own.
    assert_eq!(page.selected(), [""; 0]);
    assert_eq!(page.texts("gda-main"), ["مَكْتَبَة"]);
}

/// Every link has to lead to something that a dictionary has. A dictionary form has to lead to a page
/// about the same reading, where the word that it stands under is highlighted too. The links of the first
/// pages are followed, and those of all pages that they lead to.
#[test]
fn every_link_leads_somewhere() {
    let lists = [
        &[
            "ذهب",
            "كِتَاب",
            "كتب",
            "علم",
            "قول",
            "بوع",
            "باع",
            "مسؤول",
            "أمر",
        ][..],
        &[
            "ط ل ب",
            "ك ت ب",
            "0 ق و ل",
            "طالِب",
            "إيميل",
            "على",
            "إن",
            "ذ ه ب",
        ],
    ];
    let home = home(&format!("{GOLD}{TALK}"), &lists);
    let data = home.path().join("data/gd-arabic");
    let morph = Morph::open(&data.join("morph.idx")).unwrap();
    let headwords = Headwords::open(&data.join("headwords.idx")).unwrap();
    let sentences = [
        "ذهب الطلاب إلى المكتبة",
        "كتب علم وكتاب",
        "قيل باع",
        "علم",
        "قال: بالإيميل، المسئول والكتب",
        "إن أن امر",
    ];
    let mut followed = BTreeSet::new();
    let mut links = 0;
    for sentence in sentences {
        let analysis = Sentence::new(&morph, &headwords, sentence, MAX_WORDS);
        let mut words: Vec<String> = sentence.split(' ').map(String::from).collect();
        words.extend(["ابواع", "كتب", "الشمس", sentence].map(String::from));
        while let Some(word) = words.pop() {
            if !followed.insert((sentence, word.clone())) {
                continue;
            }
            let page = Page::new(&home, &word, sentence);
            for [shown, target] in page.links("gda-sentence") {
                assert_eq!(skeleton(&target), target, "{shown}");
                assert!(headwords.stored_key(&target).is_some(), "{shown} {target}");
                words.push(target);
            }
            for [_, target] in page.links("gda-root") {
                assert!(headwords.dict_count(&target) > 0, "{target}");
                words.push(target);
            }
            let selected = page.selected();
            let before = describe(&analysis, &word);
            for class in ["gda-lemma", "gda-alt"] {
                for [shown, target] in page.links(class) {
                    // A dictionary form can have vowel marks. The link table leads from them to the key.
                    assert!(headwords.has_content(&skeleton(&target)), "{shown}");
                    words.push(target.clone());
                    // For a word of an article this link is the way to its entries, so it is there
                    // whatever the next page describes.
                    if class == "gda-lemma" && selected.is_empty() {
                        continue;
                    }
                    let next = Page::new(&home, &target, sentence);
                    if let Some(described) = selected.first() {
                        assert!(next.selected().contains(described), "{word} {shown}");
                    }
                    assert_eq!(next.texts("gda-lemma"), [shown.as_str()], "{word}");
                    // Word classes and meanings do not appear on the page. Compare the readings
                    // behind the links, so a click cannot silently change either one.
                    let (source, active) = before.described().unwrap();
                    let after = describe(&analysis, &target);
                    let (destination, at) = after.described().unwrap();
                    let reached = &destination.analyzed.readings[at];
                    assert!(
                        source.shown().any(|index| {
                            let reading = &source.analyzed.readings[index];
                            (index == active) == (class == "gda-lemma")
                                && reading.lemma == shown
                                && reading.pos == reached.pos
                                && reading.rootinfo == reached.rootinfo
                                && reading.gloss == reached.gloss
                        }),
                        "{word} {shown}"
                    );
                    links += 1;
                }
            }
        }
    }
    // With few links there would be little to check.
    assert!(links > 40, "{links}");
}

/// Checks that the lookup of `word` in a sentence prints this message and nothing else. DIR stands for the
/// data folder.
#[track_caller]
fn assert_error(home: &TempDir, word: &str, expected: &str) {
    let page = Page::new(home, word, "كتاب").0;
    let folder = home.path().join("data/gd-arabic");
    let page = page.replace(folder.to_str().unwrap(), "DIR");
    let expected = format!("<div class=\"gd-arabic gda-error\">gd-arabic: {expected}</div>\n");
    assert_eq!(page, expected);
}

#[test]
fn an_index_that_cannot_be_used_becomes_a_message_in_the_page() {
    let missing = "No such file or directory (os error 2)";
    let home = TempDir::new().unwrap();
    assert_error(
        &home,
        "كتاب",
        &format!("cannot read DIR/morph.idx: {missing}; run gd-arabic build-data --db FILE"),
    );
    let home = home_with_data(&mini_db_with(""));
    assert_error(
        &home,
        "كتاب",
        &format!("cannot read DIR/headwords.idx: {missing}; run gd-arabic index"),
    );
    // For another language no index is needed.
    assert_eq!(Page::new(&home, "cat", "the cat").0, "");

    index_lists(&home, &[&["مسؤول"]]);
    let folder = home.path().join("data/gd-arabic");
    for (name, command) in [
        ("morph.idx", "gd-arabic build-data --db FILE"),
        ("headwords.idx", "gd-arabic index"),
    ] {
        let file = folder.join(name);
        let good = fs::read(&file).unwrap();
        // The version is part of the first eight bytes.
        fs::write(&file, [b"GDAR0000", &good[8..]].concat()).unwrap();
        let expected = format!("{name} was built by another version: run {command}");
        assert_error(&home, "كتاب", &expected);
        fs::write(&file, &good[..good.len() / 2]).unwrap();
        let expected = format!("{name} is damaged: run {command}");
        assert_error(&home, "كتاب", &expected);
        fs::write(&file, good).unwrap();
    }

    // Here the damage is only found when the list is read for a word that a dictionary spells in another
    // way. That ends in a panic inside the program.
    damage_last_list(&home, "مسؤول");
    assert_error(
        &home,
        "مسئول",
        "headwords.idx is damaged: run gd-arabic index",
    );
}

/// The folders of a person who has the real morphology database and these dictionaries, `None` without
/// the database.
fn home_with_real_data(dictionaries: &[&[&str]]) -> Option<TempDir> {
    let index = real_data().map(|folder| folder.join("morph.idx"));
    let Some(index) = index.filter(|file| file.exists()) else {
        println!("skipped: no morphology data");
        return None;
    };
    let home = TempDir::new().unwrap();
    let folder = home.path().join("data/gd-arabic");
    fs::create_dir_all(&folder).unwrap();
    symlink(index, folder.join("morph.idx")).unwrap();
    index_lists(&home, dictionaries);
    Some(home)
}

#[test]
fn bismi_restores_the_alef_of_ism_but_keeps_the_word_in_the_sentence() {
    // Include the misleading headwords too. A dictionary hit for بسم must not hide اسم.
    let Some(home) = home_with_real_data(&[&["اسم", "سمي", "سمو", "بسم", "سم", "الله"]])
    else {
        return;
    };
    for (token, following, split) in [
        ("بِسْمِ", "اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ", "ب + اسم"),
        ("بسم", "الله", "ب + اسم"),
        ("بسم", "ٱللَّهِ", "ب + اسم"),
        ("بسم", "ﷲ", "ب + اسم"),
        ("بِسۡمِ", "ٱللَّهِ", "ب + اسم"),
        ("وبسم", "الله", "و + ب + اسم"),
        ("فَبِسْمِ", "الله", "ف + ب + اسم"),
        ("بِاسْمِ", "الله", "ب + اسم"),
    ] {
        let sentence = format!("{token} {following}");
        let initial = Page::new(&home, &sentence, &sentence);
        assert_eq!(
            initial.links("gda-sentence")[0],
            [token, "اسم"],
            "{sentence}"
        );
        let page = Page::new(&home, "اسم", &sentence);
        assert_eq!(page.selected(), [token], "{sentence}");
        assert_eq!(page.texts("gda-lemma"), ["اِسْم"]);
        assert_eq!(page.texts("gda-seg"), [split]);
        assert!(page.links("gda-root").iter().any(|link| link[1] == "سمو"));
        assert!(!page
            .texts("gda-root")
            .iter()
            .any(|root| root.contains("بسم")));
    }
    // The word can also be a verb or the preposition before سَمّ. Respect explicit vowels.
    for (sentence, key) in [
        ("بَسَمَ الطفل", "بسم"),
        ("بَسَمَ الله", "بسم"),
        ("بِسَمٍّ شديد", "سم"),
    ] {
        let page = Page::new(&home, sentence, sentence);
        assert_eq!(page.links("gda-sentence")[0][1], key);
    }
    let direct = Page::new(&home, "بسم", "بسم");
    assert!(direct.links("gda-alt").iter().any(|link| link[0] == "اِسْم"));
    assert!(!direct.0.contains("<script"));
}

#[test]
fn inflected_believers_keep_the_surface_form_and_link_to_the_right_root() {
    let Some(home) = home_with_real_data(&[&["مؤمن", "أمن", "يمن", "0 أ م ن", "0 ي م ن"]])
    else {
        return;
    };
    for (token, number) in [
        ("مُؤْمِنُونَ", "plural"),
        ("الْمُؤْمِنِينَ", "plural"),
        ("وبالمؤمنات", "plural"),
        // The same unmarked ending can be dual. With explicit marks it must not be tagged plural.
        ("الْمُؤْمِنَيْنِ", ""),
    ] {
        let sentence = format!("قالوا {token}");
        let page = Page::new(&home, "مؤمن", &sentence);
        assert_eq!(page.selected(), [token]);
        assert_eq!(page.texts("gda-lemma"), ["مُؤْمِن"]);
        assert_eq!(page.links("gda-root"), [["أمن", "أمن"]]);
        assert!(!page.block().contains("يمن"));
        assert!(!page.block().contains("believer"));
        assert!(
            page.0.contains(&format!(
                r#"<script data-role="nominal" data-number="{number}" data-root="أمن">"#
            )),
            "{token}"
        );
        if token == "وبالمؤمنات" {
            assert_eq!(page.texts("gda-seg"), ["و + ب + ال + مؤمنات"]);
        }
        let root = Page::new(&home, "أمن", &sentence);
        assert!(!root.0.contains("<script"));
    }
    let direct = Page::new(&home, "مؤمن", "مؤمن");
    assert!(!direct.0.contains("<script"));
}

/// The roots of the first reading of a word with this dictionary form and word class.
#[track_caller]
fn roots(home: &TempDir, word: &str, lemma: &str, pos: &str) -> Value {
    let command = gd_arabic(home)
        .args(["analyze", "--format", "json", word])
        .assert();
    let word: Value = serde_json::from_slice(&command.code(0).get_output().stdout).unwrap();
    let readings = word["readings"].as_array().unwrap();
    let mut readings = readings.iter();
    let reading = readings.find(|r| r["key"] == lemma && r["pos"] == pos);
    reading.unwrap()["roots"].clone()
}

#[test]
fn the_roots_of_real_words() {
    let words = [
        "قول", "قيل", "بيع", "بوع", "دعو", "دعا", "أكل", "اكل", "وكل",
    ];
    let Some(home) = home_with_real_data(&[&words]) else {
        return;
    };
    // The optional dictionary data can confirm individual roots. Only suppress the second
    // candidate if the compiled index explicitly identifies the right radical for that lexeme.
    let lex = gd_arabic(&home)
        .args(["lex", "قال", "باع", "أكل"])
        .assert()
        .success();
    let entries = std::str::from_utf8(&lex.get_output().stdout).unwrap();
    for (word, pos, confirmed, mut expected) in [
        (
            "قال",
            "verb",
            "قال\tverb\tق#ل|W\t",
            json!([["قول"], ["قيل"]]),
        ),
        (
            "باع",
            "verb",
            "باع\tverb\tب#ع|Y\t",
            json!([["بيع"], ["بوع"]]),
        ),
        (
            "باع",
            "noun",
            "باع\tnoun\tب#ع|W\t",
            json!([["بوع"], ["بيع"]]),
        ),
        (
            "أكل",
            "verb",
            "أَكَل\tverb\t#كل|H\t",
            json!([["أكل", "اكل"], ["وكل"]]),
        ),
    ] {
        if entries.lines().any(|line| line.starts_with(confirmed)) {
            expected.as_array_mut().unwrap().truncate(1);
        }
        assert_eq!(roots(&home, word, word, pos), expected, "{word} {pos}");
    }
    assert_eq!(roots(&home, "دعا", "دعا", "verb")[0], json!(["دعو", "دعا"]));

    let home = home_with_real_data(&[&["وزن", "يزن"]]).unwrap();
    assert_eq!(roots(&home, "ميزان", "ميزان", "noun")[0], json!(["وزن"]));
    // `ماء` "water" is one of the words whose root is known.
    for (list, expected) in [
        (&["موه", "موأ", "ماء"][..], json!([["موه"]])),
        (&["م و ه"], json!([["موه"]])),
        (&["موأ", "ماء", "ميه"], json!([])),
    ] {
        let home = home_with_real_data(&[list]).unwrap();
        assert_eq!(roots(&home, "ماء", "ماء", "noun"), expected);
    }
}
