// SPDX-License-Identifier: GPL-3.0-or-later

//! The ids by which GoldenDict tells its dictionaries apart.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{self, Component, Path, PathBuf};

use md5::{Digest, Md5};

/// The id of a dictionary that is made of these files: the MD5 of their names in byte order, each
/// followed by a NUL byte (GoldenDict-ng 26.11.3, src/dict/dictionary.cc, `makeDictionaryId`). So it
/// depends on the names with their folders, never on what is in the files.
pub fn id_of(names: &[impl AsRef<Path>]) -> String {
    let mut names: Vec<Vec<u8>> = names
        .iter()
        .map(|name| {
            let name = name.as_ref().as_os_str();
            if cfg!(windows) {
                // QDir gives GoldenDict forward slashes on Windows too.
                name.to_string_lossy().replace('\\', "/").into_bytes()
            } else {
                name.as_encoded_bytes().to_vec()
            }
        })
        .collect();
    names.sort_unstable();
    let mut bytes = Vec::new();
    for name in names {
        bytes.extend(name);
        bytes.push(0);
    }
    md5_hex(&bytes)
}

pub fn md5_hex(bytes: &[u8]) -> String {
    let digest = Md5::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An absolute path as GoldenDict spells it, which is what `QDir::cleanPath` of Qt makes of it: no part
/// is empty or a `.`, and each `..` is gone together with the part in front of it. The results differ only
/// where a double slash follows a `.` or `..` that ends at the root: Qt makes `//a` of `/.//a` and of
/// `/b/..//a`. Nobody spells a folder like that, so this is not copied.
///
/// Only the text counts. A path through a symbolic link stays as it is, because GoldenDict makes the id
/// from the name that it was given. Do not use `canonicalize` for this: it follows the link, and the group
/// would then have an id that GoldenDict does not know, without any message.
pub fn clean(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        // A `..` that has no part in front of it stays there, as in Qt.
        if part == Component::ParentDir && clean.file_name().is_some() {
            clean.pop();
        } else {
            clean.push(part);
        }
    }
    clean
}

/// The id of the dictionary with this main file. Which other files belong to it is what GoldenDict-ng
/// 26.11.3 says in src/dict/mdx.cc, stardict.cc, dsl.cc and hunspell.cc.
///
/// The file has to exist, unless it is that of a morphology dictionary (`.aff`): the id of the link table
/// is needed before the table is there. A folder is no main file (loaddictionaries.cc, `handlePath`), but it
/// can have the name of one: an archive can unpack into a folder `x.mdx` that has the file `x.mdx` in it.
pub fn id_of_dictionary(main: &Path) -> Result<String, String> {
    let name = full_name(main)?;
    let ending = |path: &Path| path.extension().map(OsStr::to_ascii_lowercase);
    let mut kind = ending(&name).unwrap_or_default();
    let mut base = name.with_extension("");
    if kind == "dz" && ending(&base).is_some_and(|ending| ending == "dsl") {
        kind = "dsl".into();
        base.set_extension("");
    }
    if kind != "aff" && check_file(main)?.is_dir() {
        return Err(format!("{} is a folder, not a file", main.display()));
    }
    let with = |ending: &str| {
        let mut name = base.clone().into_os_string();
        name.push(ending);
        PathBuf::from(name)
    };
    let first_of = |endings: &[&str]| {
        let mut files = endings.iter().map(|ending| with(ending));
        files.find(|file| file.exists())
    };
    let mut names = vec![name.clone()];
    match kind.to_str() {
        Some("aff") => names.push(with(".dic")),
        Some("mdx") => {
            let volumes = (1..).map(|number| with(&format!(".{number}.mdd")));
            let resources = [with(".mdd")].into_iter().chain(volumes);
            names.extend(resources.take_while(|file| file.exists()));
        }
        Some("ifo") => {
            for endings in [
                &[".idx", ".idx.gz", ".idx.dz", ".IDX", ".IDX.GZ", ".IDX.DZ"][..],
                &[".dict", ".dict.dz", ".DICT", ".dict.DZ"],
                &[".syn", ".syn.gz", ".syn.dz", ".SYN", ".SYN.GZ", ".SYN.DZ"],
            ] {
                names.extend(first_of(endings));
            }
            // One of the archives is named after the dictionary, but only up to the first dot.
            let mut own = name.file_prefix().unwrap_or_default().to_os_string();
            own.push(".res.zip");
            let archives = [OsStr::new("res.zip"), &own, OsStr::new("res/res.zip")];
            let archives = archives.map(|archive| name.with_file_name(archive));
            names.extend(archives.into_iter().filter(|file| file.exists()));
        }
        // An archive with pictures and sounds is not a part of the id here.
        Some("dsl") => names.extend(first_of(&[
            "_abrv.dsl",
            "_abrv.dsl.dz",
            "_ABRV.DSL",
            "_ABRV.DSL.DZ",
            "_ABRV.DSL.dz",
        ])),
        _ => {
            return Err(format!(
                "{} does not end in .mdx, .ifo, .dsl, .dsl.dz or .aff: use --files for another format, \
                 except .zim (the Commands page of the wiki says which files to give)",
                main.display()
            ))
        }
    }
    Ok(id_of(&names))
}

/// The id of a dictionary in another format, made from the names of exactly these files. For most formats
/// these have to be all files of the dictionary, but a `.gls` counts without its archive (gls.cc), and an
/// EPWING dictionary counts with its folder (epwing.cc). A `.zim` has no such id: GoldenDict takes a checksum
/// that stands in the file (zim.cc).
pub fn id_of_files(files: &[PathBuf]) -> Result<String, String> {
    let names = files.iter().map(|file| {
        check_file(file)?;
        full_name(file)
    });
    Ok(id_of(&names.collect::<Result<Vec<_>, _>>()?))
}

/// The absolute path of a file, as GoldenDict spells it when its settings name the folder in the same way.
fn full_name(file: &Path) -> Result<PathBuf, String> {
    let absolute = path::absolute(file).map_err(|error| cannot_read(file, error))?;
    Ok(clean(&absolute))
}

/// What the system knows about a file or a folder. It has to be there.
fn check_file(file: &Path) -> Result<fs::Metadata, String> {
    fs::metadata(file).map_err(|error| cannot_read(file, error))
}

fn cannot_read(file: &Path, error: io::Error) -> String {
    format!("cannot read {}: {error}", file.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn the_id_is_the_one_that_goldendict_gives() {
        // GoldenDict-ng 26.11.3 has this id for the Japanese morphology dictionary in this folder.
        let id = "a4b0c0b061cead2d9377d20dbf976b42";
        let [aff, dic] = [
            "/usr/share/hunspell/ja_JP.aff",
            "/usr/share/hunspell/ja_JP.dic",
        ];
        assert_eq!(id_of(&[aff, dic]), id);
        assert_eq!(id_of(&[dic, aff]), id);
        assert_ne!(id_of(&[aff]), id);
        assert_eq!(id_of_dictionary(Path::new(aff)).unwrap(), id);
    }

    #[test]
    fn md5_as_hexadecimal_digits() {
        // RFC 1321, A.5.
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn a_path_is_cleaned_as_text() {
        // What `QDir::cleanPath` of Qt 6.12.1 gives.
        for (path, expected) in [
            ("/", "/"),
            ("/a/b", "/a/b"),
            ("/a/b/", "/a/b"),
            ("//a///b", "/a/b"),
            ("/./a/./b/.", "/a/b"),
            ("/a/../b", "/b"),
            ("/a/b/..", "/a"),
            ("/a/b/../../c", "/c"),
            ("/a/..", "/"),
            ("/..", "/.."),
            ("/../a", "/../a"),
            ("/a/../../b", "/../b"),
            ("/../../a/..", "/../.."),
            ("/a/.../..b/.c", "/a/.../..b/.c"),
            ("/عربي/../ب ج/", "/ب ج"),
        ] {
            assert_eq!(clean(Path::new(path)), Path::new(expected), "{path}");
            // A comparison of paths does not see every difference in the text.
            assert_eq!(clean(Path::new(path)).to_str(), Some(expected), "{path}");
        }
    }

    /// A folder with these empty files.
    fn folder_with(files: &[&str]) -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        for file in files {
            let file = folder.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        folder
    }

    /// The MD5 of these names in the folder, which have to be in byte order.
    fn expected(folder: &Path, names: &[&str]) -> String {
        assert!(names.is_sorted(), "{names:?}");
        let names = names
            .iter()
            .map(|name| format!("{}/{name}\0", folder.display()));
        md5_hex(names.collect::<String>().as_bytes())
    }

    #[test]
    fn the_files_that_belong_to_a_main_file() {
        for (files, main, belonging) in [
            // MDX: the resource files without a gap in their numbers, the one without a number first.
            (
                &["x.mdx", "x.mdd", "x.1.mdd", "x.3.mdd", "y.mdd"][..],
                "x.mdx",
                &["x.1.mdd", "x.mdd", "x.mdx"][..],
            ),
            (
                &["x.mdx", "x.mdd", "x.1.mdd", "x.2.mdd", "x.3.mdd"],
                "x.mdx",
                &["x.1.mdd", "x.2.mdd", "x.3.mdd", "x.mdd", "x.mdx"],
            ),
            (&["x.mdx", "x.1.mdd"], "x.mdx", &["x.mdx"]),
            (&["x y.MDX", "x y.mdd"], "x y.MDX", &["x y.MDX", "x y.mdd"]),
            // StarDict: one file of each kind, and all archives.
            (
                &["x.ifo", "x.idx", "x.dict", "x.syn", "y.syn"],
                "x.ifo",
                &["x.dict", "x.idx", "x.ifo", "x.syn"],
            ),
            (
                &["x.ifo", "x.idx.gz", "x.idx.dz", "x.dict.dz", "x.syn.dz"],
                "x.ifo",
                &["x.dict.dz", "x.idx.gz", "x.ifo", "x.syn.dz"],
            ),
            (
                &["x.ifo", "x.idx.dz", "x.dict", "x.syn.gz", "x.syn.dz"],
                "x.ifo",
                &["x.dict", "x.idx.dz", "x.ifo", "x.syn.gz"],
            ),
            (
                &[
                    "x.ifo",
                    "x.idx",
                    "x.idx.gz",
                    "x.dict",
                    "x.dict.dz",
                    "x.syn",
                    "x.syn.gz",
                ],
                "x.ifo",
                &["x.dict", "x.idx", "x.ifo", "x.syn"],
            ),
            (
                &["x.ifo", "x.IDX", "x.DICT", "x.SYN.GZ"],
                "x.ifo",
                &["x.DICT", "x.IDX", "x.SYN.GZ", "x.ifo"],
            ),
            (
                &[
                    "x.ifo",
                    "x.idx",
                    "x.dict",
                    "res.zip",
                    "x.res.zip",
                    "res/res.zip",
                ],
                "x.ifo",
                &[
                    "res.zip",
                    "res/res.zip",
                    "x.dict",
                    "x.idx",
                    "x.ifo",
                    "x.res.zip",
                ],
            ),
            // The name of the archive ends at the first dot, the other names at the last one.
            (
                &[
                    "Mokhtar v0.2 (Ar-Ar).ifo",
                    "Mokhtar v0.2 (Ar-Ar).idx",
                    "Mokhtar v0.2 (Ar-Ar).dict.dz",
                    "Mokhtar v0.2 (Ar-Ar).res.zip",
                    "Mokhtar v0.res.zip",
                ],
                "Mokhtar v0.2 (Ar-Ar).ifo",
                &[
                    "Mokhtar v0.2 (Ar-Ar).dict.dz",
                    "Mokhtar v0.2 (Ar-Ar).idx",
                    "Mokhtar v0.2 (Ar-Ar).ifo",
                    "Mokhtar v0.res.zip",
                ],
            ),
            // DSL: the abbreviations, but no archive.
            (
                &["x.dsl", "x_abrv.dsl", "x_abrv.dsl.dz", "x.dsl.files.zip"],
                "x.dsl",
                &["x.dsl", "x_abrv.dsl"],
            ),
            (
                &["x.dsl.dz", "x_abrv.dsl.dz", "x.dsl.dz.files.zip"],
                "x.dsl.dz",
                &["x.dsl.dz", "x_abrv.dsl.dz"],
            ),
            (&["x.y.DSL", "x_abrv.dsl"], "x.y.DSL", &["x.y.DSL"]),
            // A morphology dictionary: two files, whether they are there or not.
            (&["x.aff", "x.dic", "x.idx"], "x.aff", &["x.aff", "x.dic"]),
            (&[], "ar_XY.aff", &["ar_XY.aff", "ar_XY.dic"]),
        ] {
            let folder = folder_with(files);
            let id = id_of_dictionary(&folder.path().join(main)).unwrap();
            assert_eq!(id, expected(folder.path(), belonging), "{files:?}");
        }
    }

    #[test]
    fn the_same_file_has_one_id_and_a_link_has_another() {
        let folder = folder_with(&["sub/x.mdx", "sub/x.mdd"]);
        let folder = folder.path();
        std::os::unix::fs::symlink(folder.join("sub"), folder.join("link")).unwrap();
        for (main, pair) in [("x.mdx", ["x.mdd", "x.mdx"]), ("y.aff", ["y.aff", "y.dic"])] {
            let id = |path: &str| {
                let path = format!("{}/{path}/{main}", folder.display());
                id_of_dictionary(Path::new(&path)).unwrap()
            };
            let [plain, link] =
                ["sub", "link"].map(|name| pair.map(|file| format!("{name}/{file}")));
            let plain = expected(folder, &plain.each_ref().map(String::as_str));
            let link = expected(folder, &link.each_ref().map(String::as_str));
            for path in ["sub", "/sub/.", "sub/../sub", "link/../sub"] {
                assert_eq!(id(path), plain, "{path}");
            }
            assert_eq!(id("link"), link);
            assert_ne!(link, plain);
        }
        // A link to a file is a main file too, with the name of the link.
        let main = folder.join("y.mdx");
        std::os::unix::fs::symlink(folder.join("sub/x.mdx"), &main).unwrap();
        let id = id_of_dictionary(&main).unwrap();
        assert_eq!(id, expected(folder, &["y.mdx"]));
    }

    #[test]
    fn exactly_the_given_files_make_the_id() {
        let folder = folder_with(&[
            "x.index",
            "x.dict.dz",
            "y.gls",
            "y.gls.files.zip",
            "book/catalogs",
            "book/data/honmon",
        ]);
        for (files, names) in [
            (
                &["x.index", "./x.dict.dz"][..],
                &["x.dict.dz", "x.index"][..],
            ),
            // GoldenDict does not count the archive.
            (&["y.gls"], &["y.gls"]),
            // An EPWING dictionary, for which the folder counts as well.
            (
                &["book/data/honmon", "book/catalogs", "book/"],
                &["book", "book/catalogs", "book/data/honmon"],
            ),
        ] {
            let files: Vec<_> = files.iter().map(|file| folder.path().join(file)).collect();
            let id = expected(folder.path(), names);
            assert_eq!(id_of_files(&files).unwrap(), id, "{files:?}");
        }
        // A `.aff` has to exist here as well.
        let missing = [folder.path().join("x.aff")];
        let error = id_of_files(&missing).unwrap_err();
        let expected = format!("cannot read {}: ", missing[0].display());
        assert!(error.starts_with(&expected), "{error}");
    }

    #[test]
    fn a_file_without_an_id() {
        let folder = folder_with(&[
            "a.zim",
            "x.dict.dz",
            "x",
            "folder.mdx/folder.mdx",
            "folder.ifo/folder.ifo",
            "folder.dsl.dz/folder.dsl.dz",
        ]);
        let another_format = "{} does not end in .mdx, .ifo, .dsl, .dsl.dz or .aff: use --files \
                              for another format, except .zim (the Commands page of the wiki says which files to give)";
        for (main, message) in [
            ("missing.mdx", "cannot read {}: "),
            ("missing.ifo", "cannot read {}: "),
            ("missing.dsl.dz", "cannot read {}: "),
            ("a.zim", another_format),
            ("x.dict.dz", another_format),
            ("x", another_format),
            ("folder.mdx", "{} is a folder, not a file"),
            ("folder.ifo/", "{} is a folder, not a file"),
            ("folder.dsl.dz", "{} is a folder, not a file"),
        ] {
            let main = folder.path().join(main);
            let error = id_of_dictionary(&main).unwrap_err();
            let expected = message.replace("{}", main.to_str().unwrap());
            assert!(error.starts_with(&expected), "{error}");
        }
    }
}
