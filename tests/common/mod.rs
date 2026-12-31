// SPDX-License-Identifier: GPL-3.0-or-later

//! What the tests of several files need.

// Each of these files is a program of its own, and not every one of them needs everything here.
#![allow(
    dead_code,
    clippy::allow_attributes,
    reason = "`expect` would complain in a file that needs everything"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use assert_cmd::prelude::*;
use percent_encoding::percent_decode_str;
use roxmltree::{Document, Node};
use tempfile::TempDir;

/// The program with folders of its own for settings, data and cache, so that no test reads or
/// writes the files of the person who runs it.
pub fn gd_arabic(home: &TempDir) -> Command {
    let mut command = Command::cargo_bin("gd-arabic").unwrap();
    command
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_DATA_HOME", home.path().join("data"))
        .env("XDG_CACHE_HOME", home.path().join("cache"));
    command
}

/// Writes a morphology database into the folder and returns its path.
pub fn write_db(home: &TempDir, text: &str) -> PathBuf {
    let db = home.path().join("morphology.db");
    fs::write(&db, text).unwrap();
    db
}

/// The folders of a person who has compiled this morphology database.
pub fn home_with_data(text: &str) -> TempDir {
    let home = TempDir::new().unwrap();
    let db = write_db(&home, text);
    let command = gd_arabic(&home)
        .args(["build-data", "--db"])
        .arg(db)
        .assert();
    command.code(0);
    home
}

/// Gives this person dictionaries with these headwords and builds the index of them.
pub fn index_lists(home: &TempDir, dictionaries: &[&[&str]]) {
    let names: Vec<String> = (0..dictionaries.len()).map(|n| n.to_string()).collect();
    let names = names.iter().map(String::as_str);
    let dictionaries: Vec<_> = names.zip(dictionaries.iter().copied()).collect();
    index_named_lists(home, &dictionaries);
}

/// The same for dictionaries with these names.
pub fn index_named_lists(home: &TempDir, dictionaries: &[(&str, &[&str])]) {
    let lists = TempDir::new().unwrap();
    for (name, headwords) in dictionaries {
        let list = lists.path().join(format!("{name}.txt"));
        fs::write(list, headwords.join("\n")).unwrap();
    }
    let command = gd_arabic(home)
        .args(["index", "--from-lists"])
        .arg(lists.path())
        .assert();
    command.code(0);
}

/// Damages the index of the headwords in a way that is only noticed when the last list of the file is read.
/// That has to be the list of this spelling. It says after each spelling how many dictionaries have it, and
/// none is impossible.
pub fn damage_last_list(home: &TempDir, spelling: &str) {
    let file = home.path().join("data/gd-arabic/headwords.idx");
    let mut index = fs::read(&file).unwrap();
    let mut places = index.windows(spelling.len());
    let last = places
        .rposition(|bytes| bytes == spelling.as_bytes())
        .unwrap();
    index[last + spelling.len()] = 0;
    fs::write(&file, index).unwrap();
}

/// The lines of the prefixes, suffixes and stems: match key, category and features. A TAB is written
/// as `\t`, because the line of the empty prefix begins and ends with one, and an editor could remove
/// it there.
const PREFIXES: &str = "\
\tP-any\t
و\tP-any\tdiac:وَ bw:وَ/CONJ gloss:and prc2:wa_conj d3tok:وَ+_
ف\tP-any\tdiac:فَ bw:فَ/CONJ gloss:so prc2:fa_conj d3tok:فَ+_
ب\tP-preposition\tdiac:بِ bw:بِ/PREP gloss:with prc1:bi_prep d3tok:بِ+_
ل\tP-preposition\tdiac:لِ bw:لِ/PREP gloss:for prc1:li_prep d3tok:لِ+_
ال\tP-article\tdiac:ال bw:ال/DET gloss:the prc0:Al_det stt:d d3tok:ال+_
وال\tP-article\tdiac:وَال bw:وَ/CONJ+ال/DET gloss:and_+_the prc2:wa_conj prc0:Al_det stt:d d3tok:وَ+_ال+_
بال\tP-article\tdiac:بِال bw:بِ/PREP+ال/DET gloss:with_+_the prc1:bi_prep prc0:Al_det stt:d d3tok:بِ+_ال+_
ي\tP-person\tdiac:يَ bw:يَ/IV3MS gloss:he d3tok:يَ
سي\tP-person\tdiac:سَيَ bw:سَ/FUT_PART+يَ/IV3MS gloss:will_+_he prc1:sa_fut mod:i d3tok:سَ+_يَ
فسي\tP-person\tdiac:فَسَيَ bw:فَ/CONJ+سَ/FUT_PART+يَ/IV3MS gloss:so_+_will_+_he prc2:fa_conj prc1:sa_fut mod:i d3tok:فَ+_سَ+_يَ
ت\tP-person\tdiac:تَ bw:تَ/IV2MS gloss:you per:2 d3tok:تَ
ت\tP-person\tdiac:تَ bw:تَ/IV3FS gloss:she per:3 gen:f d3tok:تَ
وت\tP-person\tdiac:وَتَ bw:وَ/CONJ+تَ/IV2MS gloss:and_+_you prc2:wa_conj per:2 d3tok:وَ+_تَ
";

const SUFFIXES: &str = "\
\tS-none\t
ها\tS-possessive\tdiac:ها bw:ها/POSS_PRON_3FS gloss:her stt:c enc0:3fs_poss d3tok:_+ها
ها\tS-perfect-object\tdiac:ها bw:ها/PVSUFF_DO:3FS gloss:her enc0:3fs_dobj d3tok:_+ها
ها\tS-imperfect-object\tdiac:ها bw:ها/IVSUFF_DO:3FS gloss:her enc0:3fs_dobj d3tok:_+ها
ون\tS-they\tdiac:ُونَ bw:ُونَ/IVSUFF_SUBJ:MP_MOOD:I gloss:they mod:i num:p form_num:p d3tok:ُونَ
ونها\tS-they\tdiac:ُونَها bw:ُونَ/IVSUFF_SUBJ:MP_MOOD:I+ها/IVSUFF_DO:3FS gloss:they_+_her mod:i num:p form_num:p enc0:3fs_dobj d3tok:ُونَ_+ها
ي\tS-you\tdiac:ِي bw:ِي/IVSUFF_SUBJ:2FS_MOOD:SJ gloss:you gen:f d3tok:ِي
ا\tS-indefinite\tdiac:اً bw:اً/CASE_INDEF_ACC gloss:a_certain cas:a d3tok:اً
";

/// The stems with the features that are their own; `common_features` has the others.
const STEMS: &str = "\
كتاب\tnoun\tdiac:كِتاب lex:كِتاب_1 root:ك.ت.ب pattern:1ِ2ا3 gloss:book pos_lex_logprob:-3.9
كتب\tplural\tdiac:كُتُب lex:كِتاب_1 root:ك.ت.ب pattern:1ُ2ُ3 gloss:books pos_lex_logprob:-3.9
كتب\tperfect\tdiac:كَتَب lex:كَتَب-u_1 root:ك.ت.ب pattern:1َ2َ3 gloss:wrote pos_lex_logprob:-4.2
كتب\tpassive\tdiac:كُتِب lex:كَتَب-u_1 root:ك.ت.ب pattern:1ُ2ِ3 gloss:be_written pos_lex_logprob:-4.2
كتب\timperfect\tdiac:كْتُب lex:كَتَب-u_1 root:ك.ت.ب pattern:1ْ2ُ3 gloss:write pos_lex_logprob:-4.2
مكتبه\tfeminine\tdiac:مَكْتَبَة lex:مَكْتَبَة_1 root:ك.ت.ب pattern:مَ1ْ2َ3َة gloss:library pos_lex_logprob:-4.7
طلاب\tplural\tdiac:طُلّاب lex:طالِب_1 root:ط.ل.ب pattern:1ُ2ّا3 gloss:students pos_lex_logprob:-4.4
طالب\tnoun\tdiac:طالِب lex:طالِب_1 root:ط.ل.ب pattern:1ا2ِ3 gloss:student pos_lex_logprob:-4.4
شمس\tfeminine\tdiac:شَمْس lex:شَمْس_1 root:ش.م.س pattern:1َ2ْ3 gloss:sun pos_lex_logprob:-4.6
هذا\tdemonstrative\tdiac:هٰذا lex:هٰذا_1 root:NTWS pattern:هٰذا gloss:this pos_lex_logprob:-2.2
داوود\tname\tdiac:داوُود lex:داوُود_1 root:NTWS pattern:داوُود gloss:David pos_lex_logprob:-4.9
امر\tnoun\tdiac:أَمْر lex:أَمْر_1 root:#.م.ر pattern:أَ2ْ3 gloss:matter pos_lex_logprob:-3.8
امر\tnoun\tdiac:أَمْر lex:أَمْر_2 root:#.م.ر pattern:أَ2ْ3 gloss:order pos_lex_logprob:-4.1
علم\tnoun\tdiac:عَلَم lex:عَلَم_1 root:ع.ل.م pattern:1َ2َ3 gloss:flag pos_lex_logprob:-5.1
علم\tnoun\tdiac:عِلْم lex:عِلْم_1 root:ع.ل.م pattern:1ِ2ْ3 gloss:science pos_lex_logprob:-4.0
علم\tperfect\tdiac:عَلِم lex:عَلِم-a_1 root:ع.ل.م pattern:1َ2ِ3 gloss:knew pos_lex_logprob:-4.5
ان\tpseudo-verb\tdiac:إِنَّ lex:إِنَّ_1 root:#.ن.ن pattern:إِ2ّ gloss:indeed pos_lex_logprob:-2.7
ان\tconjunction\tdiac:أَنَّ lex:أَنَّ_1 root:#.ن.ن pattern:أَ2ّ gloss:that pos_lex_logprob:-2.1
الي\tpreposition\tdiac:إِلَى lex:إِلَى_1 root:#.ل.# pattern:إِ2َى gloss:to pos_lex_logprob:-2.0
ليس\tperfect\tdiac:لَيْس lex:لَيْسَ_1 root:ل.#.س pattern:1َيْ3 gloss:be_not
قال\tperfect\tdiac:قال lex:قال-u_1 root:ق.#.ل pattern:1ا3 gloss:said pos_lex_logprob:-2.3
قول\timperfect\tdiac:قُول lex:قال-u_1 root:ق.#.ل pattern:1ُو3 gloss:say pos_lex_logprob:-2.3
باع\tperfect\tdiac:باع lex:باع-i_1 root:ب.#.ع pattern:1ا3 gloss:sold pos_lex_logprob:-4.8
بيع\timperfect\tdiac:بِيع lex:باع-i_1 root:ب.#.ع pattern:1ِي3 gloss:sell pos_lex_logprob:-4.8
باع\tnoun\tdiac:باع lex:باع_1 root:ب.#.ع pattern:1ا3 gloss:fathom pos_lex_logprob:-5.9
ابواع\tplural\tdiac:أَبْواع lex:باع_1 root:ب.#.ع pattern:أَ1ْوا3 gloss:fathoms pos_lex_logprob:-5.9
جاء\tperfect\tdiac:جاء lex:جاء_1 root:ج.#.# pattern:1اء gloss:came pos_lex_logprob:-3.2
استطاع\tperfect\tdiac:ٱِسْتَطاع lex:ٱِسْتَطاع_1 root:ط.#.ع pattern:ٱِسْتَ1ا3 gloss:could pos_lex_logprob:-3.7
تلفاز\tnoun\tdiac:تِلْفاز lex:تِلْفاز_1 root:NTWS pattern:تِلْفاز gloss:television pos_lex_logprob:-5.0
";

/// The categories of prefix and stem, of stem and suffix, and of prefix and suffix that can stand
/// together.
const TABLE_AB: &str = "\
P-any noun
P-any plural
P-any feminine
P-any perfect
P-any passive
P-any preposition
P-any conjunction
P-any pseudo-verb
P-any demonstrative
P-any adverb
P-any name
P-preposition noun
P-preposition plural
P-preposition feminine
P-article noun
P-article plural
P-article feminine
P-person imperfect
";

const TABLE_BC: &str = "\
noun S-none
noun S-possessive
noun S-indefinite
plural S-none
plural S-possessive
feminine S-none
perfect S-none
perfect S-perfect-object
passive S-none
imperfect S-none
imperfect S-imperfect-object
imperfect S-they
imperfect S-you
preposition S-none
conjunction S-none
pseudo-verb S-none
demonstrative S-none
adverb S-none
name S-none
";

const TABLE_AC: &str = "\
P-any S-none
P-any S-possessive
P-any S-perfect-object
P-any S-indefinite
P-preposition S-none
P-preposition S-possessive
P-article S-none
P-person S-none
P-person S-imperfect-object
P-person S-they
P-person S-you
";

/// What all stems of a category have in common: the tag behind the stem in `bw`, and the features.
fn common_features(cat: &str) -> (&'static str, String) {
    let nominal = |pos, gen, num| {
        format!(
            "pos:{pos} prc0:0 per:na asp:na vox:na mod:na gen:- num:- stt:i cas:u \
             form_gen:{gen} form_num:{num} rat:i"
        )
    };
    let verb = |asp, vox| {
        format!(
            "pos:verb prc0:0 per:3 asp:{asp} vox:{vox} mod:i gen:m num:s stt:na cas:na \
             form_gen:m form_num:s rat:n"
        )
    };
    let particle = |pos| {
        format!(
            "pos:{pos} prc0:na per:na asp:na vox:na mod:na gen:na num:na stt:na cas:na \
             form_gen:na form_num:na rat:na"
        )
    };
    match cat {
        "noun" => ("NOUN", nominal("noun", "m", "s")),
        "plural" => ("NOUN", nominal("noun", "m", "p")),
        "feminine" => ("NOUN", nominal("noun", "f", "s")),
        "name" => ("NOUN_PROP", nominal("noun_prop", "m", "s")),
        "perfect" => ("PV", verb("p", "a")),
        "passive" => ("PV_PASS", verb("p", "p")),
        "imperfect" => ("IV", verb("i", "a")),
        "preposition" => ("PREP", particle("prep")),
        "conjunction" => ("SUB_CONJ", particle("conj_sub")),
        "pseudo-verb" => ("PSEUDO_VERB", particle("verb_pseudo")),
        "demonstrative" => ("DEM_PRON_MS", particle("pron_dem")),
        "adverb" => ("ADV", particle("adv")),
        _ => panic!("no stem category {cat}"),
    }
}

/// A morphology database with a few words, as text. The words are real, but all lines were written
/// by hand for these tests; with the real database they have only the format in common.
pub fn mini_db() -> String {
    mini_db_with("")
}

/// The same with more stems. They are written like those above.
pub fn mini_db_with(stems: &str) -> String {
    let stems = STEMS.lines().chain(stems.lines()).map(|line| {
        let cat = line.split('\t').nth(1).unwrap();
        let (_, diac) = line.split_once("diac:").unwrap();
        let (diac, _) = diac.split_once(' ').unwrap();
        let (tag, features) = common_features(cat);
        format!(
            "{line} bw:{diac}/{tag} d3tok:{diac} prc3:0 prc2:0 prc1:0 enc0:0 source:lex {features}\n"
        )
    });
    // The first five sections describe the features. The program has no use for them.
    [
        "###DEFINES###\nDEFINE pos pos:noun pos:verb pos:prep\n",
        "###DEFAULTS###\nDEFAULT pos:noun prc3:0 prc2:0\n",
        "###ORDER###\nORDER diac lex gloss pos\n",
        "###TOKENIZATIONS###\nTOKENIZATION d3tok\n",
        "###STEMBACKOFF###\nSTEMBACKOFF ALL noun\n",
        "###PREFIXES###\n",
        PREFIXES,
        "###SUFFIXES###\n",
        SUFFIXES,
        "###STEMS###\n",
        &stems.collect::<String>(),
        "###TABLE AB###\n",
        TABLE_AB,
        "###TABLE BC###\n",
        TABLE_BC,
        "###TABLE AC###\n",
        TABLE_AC,
    ]
    .concat()
}

/// The data folder with the real morphology database. Its path is absolute, because a test makes a
/// symbolic link to a file in it from a folder of its own, where a relative path would lead nowhere.
pub fn real_data() -> Option<PathBuf> {
    let folder: PathBuf = match std::env::var_os("GD_ARABIC_TEST_DATA") {
        Some(folder) => folder.into(),
        None => std::env::home_dir()?.join(".local/share/gd-arabic"),
    };
    // An empty path has no absolute form. It names no folder either, so there is no data.
    std::path::absolute(folder).ok()
}

/// GoldenDict's settings file in the form in which version 26.11.3 writes it (src/config.cc), with
/// invented entries. In the group "Arabic", A, B and C are made of files. "Voice" is a dictionary as
/// well, but its id stands nowhere else in the file. Everything with SECRET in it must never be
/// shown.
pub const GD_CONFIG: &str = r#"<config version="1">
 <paths>
  <path recursive="1">/dictionaries</path>
 </paths>
 <sounddirs/>
 <dictionaryOrder id="0" name="">
  <dictionary name="Dictionary D">dddddddddddddddddddddddddddddddd</dictionary>
  <mutedDictionaries/>
 </dictionaryOrder>
 <inactiveDictionaries id="0" name="">
  <dictionary name="Switched off">66666666666666666666666666666666</dictionary>
  <mutedDictionaries/>
 </inactiveDictionaries>
 <groups>
  <group id="1" name="日本語" icon="japan.png">
   <dictionary name="Dictionary D">dddddddddddddddddddddddddddddddd</dictionary>
   <dictionary name="Japanese (JP) Morphology">a4b0c0b061cead2d9377d20dbf976b42</dictionary>
   <mutedDictionaries/>
  </group>
  <group id="808405264" name="Arabic">
   <dictionary name="gd-arabic">11111111111111111111111111111111</dictionary>
   <dictionary name="Dictionary A">aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa</dictionary>
   <dictionary name="A wiki">22222222222222222222222222222222</dictionary>
   <dictionary name="A web site">33333333333333333333333333333333</dictionary>
   <dictionary name="An HTTP service">44444444444444444444444444444444</dictionary>
   <dictionary name="A DICT server">55555555555555555555555555555555</dictionary>
   <dictionary name="B &amp; Sons">bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</dictionary>
   <dictionary name="Switched off">66666666666666666666666666666666</dictionary>
   <dictionary name="Voice">77777777777777777777777777777777</dictionary>
   <dictionary name="Dictionary C">cccccccccccccccccccccccccccccccc</dictionary>
   <dictionary name="Arabic (GDARABIC) Morphology">63feb382f48700beaec6c7f44029d627</dictionary>
   <mutedDictionaries>
    <mutedDictionary>dddddddddddddddddddddddddddddddd</mutedDictionary>
   </mutedDictionaries>
  </group>
 </groups>
 <hunspell dictionariesPath="/usr/share/hunspell">
  <enabled>ja_JP</enabled>
  <enabled>ar_GDARABIC</enabled>
 </hunspell>
 <forvo>
  <enable>1</enable>
  <apiKey>SECRET-KEY</apiKey>
  <languageCodes>ar</languageCodes>
 </forvo>
 <mediawikis>
  <mediawiki id="22222222222222222222222222222222" name="A wiki" url="https://SECRET-WIKI" enabled="1" icon="" lang=""/>
 </mediawikis>
 <websites>
  <website id="33333333333333333333333333333333" name="A web site" url="https://SECRET-SITE" enabled="1" icon="" script=""/>
 </websites>
 <dictservers>
  <server id="55555555555555555555555555555555" name="A DICT server" url="dict://SECRET-SERVER" enabled="1" databases="" strategies="" icon=""/>
 </dictservers>
 <programs>
  <program id="11111111111111111111111111111111" name="gd-arabic" commandLine="/bin/gd-arabic --word %GDWORD% --sentence %GDSEARCH%" enabled="1" type="2" icon="gd.svg"/>
  <program id="88888888888888888888888888888888" name="Speech" commandLine="speak SECRET-COMMAND" enabled="0" type="0" icon=""/>
 </programs>
 <httpServices>
  <httpService id="44444444444444444444444444444444" name="An HTTP service" enabled="1" type="0" method="GET" url="https://SECRET-SERVICE" icon="">
   <headers>
    <header k="Authorization" v="SECRET-HEADER"/>
   </headers>
  </httpService>
 </httpServices>
 <preferences>
  <ignoreDiacritics>0</ignoreDiacritics>
  <ignorePunctuation>1</ignorePunctuation>
  <proxyserver enabled="1" useSystemProxy="0">
   <type>0</type>
   <host>localhost</host>
   <port>3128</port>
   <user>SECRET-USER</user>
   <password>SECRET-PASSWORD</password>
  </proxyserver>
  <ankiConnectServer enabled="1">
   <host>127.0.0.1</host>
   <port>8766</port>
   <deck>Sentences</deck>
   <model>Basic</model>
   <text>Definition</text>
   <word>Expression</word>
   <sentence>Context</sentence>
   <addAudio>0</addAudio>
  </ankiConnectServer>
 </preferences>
</config>
"#;

/// A headword list in the form in which GoldenDict-ng 26.11.3 writes it (src/headwordscache.cc).
pub fn headword_list(headwords: &[&str]) -> Vec<u8> {
    let mut strings = Vec::new();
    let mut table = Vec::new();
    for headword in headwords {
        table.extend((strings.len() as u32).to_le_bytes());
        strings.extend(headword.as_bytes());
        strings.push(0);
    }
    let numbers = [3, headwords.len(), 20 + strings.len()].map(|n| (n as u32).to_le_bytes());
    [b"GDBTHDW0", &numbers.concat()[..], &strings, &table].concat()
}

/// The headword list of the dictionary whose id is this digit 32 times.
pub fn list_file(index: &Path, digit: &str) -> PathBuf {
    index.join(format!("{}_HW_x", digit.repeat(32)))
}

/// The folders of a person who has GoldenDict with the settings `GD_CONFIG`. Of the group Arabic it has
/// indexed the dictionaries A, B and C, of the other group nothing.
pub fn home_with_goldendict() -> TempDir {
    let home = TempDir::new().unwrap();
    let [config, index] = ["config/goldendict", "cache/goldendict/index"].map(|folder| {
        let folder = home.path().join(folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    });
    fs::write(config.join("config"), GD_CONFIG).unwrap();
    for (digit, headwords) in [
        ("a", &["كِتَاب", "قلم", "كتب"][..]),
        ("b", &["كتاب", "ك ت ب", "على كل حال"]),
        ("c", &["0 ك ت ب", "0 أ خ ط ب و ط", "book", "library"]),
    ] {
        fs::write(list_file(&index, digit), headword_list(headwords)).unwrap();
    }
    home
}

/// The files below a folder with their contents and the times of their last change.
pub fn files_below(folder: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_below(&path));
        } else {
            let changed = fs::metadata(&path).unwrap().modified().unwrap();
            files.push((path.clone(), fs::read(path).unwrap(), changed));
        }
    }
    files.sort();
    files
}

/// A made-up word with a vowel mark on each of its three letters, in up to 512 different ways. They
/// are in the order of their bytes.
pub fn vocalised(number: usize) -> Vec<String> {
    let mark = |number: usize| char::from_u32(0x064B + number as u32 % 8).unwrap();
    let word = |n| format!("ض{}ص{}ث{}", mark(n / 64), mark(n / 8), mark(n));
    (0..number).map(word).collect()
}

/// What the program prints for a looked-up word and the text in the search bar.
pub struct Page(pub String);

impl Page {
    pub fn new(home: &TempDir, word: &str, sentence: &str) -> Page {
        let command = gd_arabic(home)
            .args(["--word", word, "--sentence", sentence])
            .assert();
        let command = command.code(0).stderr("");
        Page(String::from_utf8(command.get_output().stdout.clone()).unwrap())
    }

    /// The page without its style.
    pub fn block(&self) -> &str {
        let (block, style) = self.0.split_once("<style>").unwrap();
        let (_, after) = style.split_once("</style>\n").unwrap();
        assert!(!block.contains("<script"));
        if !after.is_empty() {
            let (tag, body) = after.split_once('>').unwrap();
            assert!(tag.starts_with("<script data-role="));
            let script = include_str!("../../assets/goldendict/entries.js");
            assert_eq!(body, format!("{script}</script>\n"));
        }
        block
    }

    /// Gives every element of a class to `read`.
    pub fn each<T>(&self, class: &str, read: impl Fn(Node) -> T) -> Vec<T> {
        // Apart from the line break, the page is written like XML.
        let xml = self.block().replace("<br>", "<br/>");
        let document = Document::parse(&xml).unwrap();
        let has_class = |node: &Node| {
            let classes = node.attribute("class").unwrap_or_default();
            classes.split(' ').any(|own| own == class)
        };
        document.descendants().filter(has_class).map(read).collect()
    }

    /// The text that is seen in every element of a class.
    pub fn texts(&self, class: &str) -> Vec<String> {
        self.each(class, text)
    }

    /// The links in the elements of a class: what is seen, and what a click looks up.
    pub fn links(&self, class: &str) -> Vec<[String; 2]> {
        let links = self.each(class, |element| -> Vec<[String; 2]> {
            let links = element.descendants().filter(|node| node.has_tag_name("a"));
            links.map(|link| [text(link), target(link)]).collect()
        });
        links.concat()
    }

    /// The highlighted words.
    pub fn selected(&self) -> Vec<String> {
        self.texts("gda-sel")
    }

    /// Checks that the words are plain text that no link leads out of.
    #[track_caller]
    pub fn assert_no_links(&self) {
        assert_eq!(self.links("gd-arabic"), [[""; 2]; 0]);
    }
}

/// What is seen in a part of the page.
fn text(node: Node) -> String {
    let texts = node.descendants().filter(Node::is_text);
    texts.filter_map(|text| text.text()).collect()
}

fn target(link: Node) -> String {
    let href = link.attribute("href").unwrap();
    let target = href.strip_prefix("gdlookup://localhost/").unwrap();
    percent_decode_str(target)
        .decode_utf8()
        .unwrap()
        .into_owned()
}
