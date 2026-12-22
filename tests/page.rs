//! Checks that cross the page's files and the Rust that serves them.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use csview::application::settings::Language;
use csview::presentation::i18n::Strings;
use csview::presentation::protocol::{asset_paths, serve};
use csview::presentation::shortcuts::SHORTCUTS;

const PAGE: &str = "src/presentation/page";

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every file the page loads is embedded and served byte for byte; the
/// others (the template, the translations, tests and licences) are not.
#[test]
fn every_page_file_is_served() {
    let page = root().join(PAGE);
    let mut expected = BTreeSet::new();
    for file in files_under(&page) {
        // As served: joined with `/` on every system.
        let relative = file
            .strip_prefix(&page)
            .unwrap()
            .components()
            .map(|part| part.as_os_str().to_str().unwrap())
            .collect::<Vec<_>>()
            .join("/");
        let name = file.file_name().unwrap().to_str().unwrap();
        let skipped = relative == "index.html"
            || relative.starts_with("i18n/")
            || name.ends_with(".test.js")
            || file
                .extension()
                .is_some_and(|extension| extension == "txt" || extension == "md");
        if !skipped {
            let path = format!("/{relative}");
            assert_eq!(*serve(&path, "").body, fs::read(&file).unwrap(), "{path}");
            expected.insert(path);
        }
    }
    let served: BTreeSet<String> = asset_paths()
        .filter(|path| *path != "/csview.svg")
        .map(str::to_owned)
        .collect();
    assert_eq!(served, expected);
}

/// The keys of one translation file.
fn keys(language: Language) -> BTreeSet<String> {
    Strings::new(language).keys().map(str::to_owned).collect()
}

/// The `{name}` placeholders of a text.
fn placeholders(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
        .collect()
}

#[test]
fn translations_have_the_same_keys_and_placeholders() {
    let english = Strings::new(Language::EnUs);
    let portuguese = Strings::new(Language::PtBr);
    assert_eq!(keys(Language::EnUs), keys(Language::PtBr));
    assert!(keys(Language::EnUs).len() > 50);
    for key in english.keys() {
        assert!(!english.text(key).is_empty(), "{key} is empty");
        assert!(!portuguese.text(key).is_empty(), "{key} is empty");
        assert_eq!(
            placeholders(english.text(key)),
            placeholders(portuguese.text(key)),
            "{key}"
        );
    }
}

/// The keys the code uses: `.text("…")` and `.fill("…"` in Rust, `t("…")`
/// and `data-i18n…="…"` in the page, and `action.<id>` for each shortcut.
fn used_keys() -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    let mut sources = files_under(&root().join("src"));
    sources.retain(|file| {
        file.extension()
            .is_some_and(|extension| ["rs", "js", "html"].contains(&extension.to_str().unwrap()))
            && !file.to_str().unwrap().ends_with(".test.js")
    });
    let openers = [
        ".text(\"",
        ".fill(\"",
        "t(\"",
        "data-i18n=\"",
        "data-i18n-label=\"",
    ];
    for file in sources {
        let text = fs::read_to_string(&file).unwrap();
        for opener in openers {
            for (at, _) in text.match_indices(opener) {
                // `t("` must be the call itself, not the end of `closest("`.
                let before = text[..at].chars().next_back().unwrap_or(' ');
                if opener == "t(\"" && (before.is_alphanumeric() || before == '_') {
                    continue;
                }
                let key = text[at + opener.len()..].split('"').next().unwrap();
                if key.contains('.') && !key.contains(' ') {
                    used.insert(key.to_owned());
                }
            }
        }
    }
    for shortcut in SHORTCUTS {
        used.insert(format!("action.{}", shortcut.id));
    }
    used
}

#[test]
fn every_key_in_use_is_translated() {
    let translated = keys(Language::EnUs);
    let missing: Vec<_> = used_keys()
        .into_iter()
        .filter(|key| !translated.contains(key) && !key.starts_with("no."))
        .collect();
    assert!(missing.is_empty(), "missing translations: {missing:?}");
}

/// The dark palette is written twice in style.css (see the comment there);
/// the two blocks must agree.
#[test]
fn both_dark_palettes_agree() {
    let css = fs::read_to_string(root().join(PAGE).join("style.css")).unwrap();
    let block = |opener: &str| -> HashSet<String> {
        let from = css.find(opener).unwrap() + opener.len();
        let to = from + css[from..].find('}').unwrap();
        css[from..to]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let system = block(":root:not([data-theme]) {");
    let chosen = block(":root[data-theme=\"sereno-dark\"],\n[data-palette=\"sereno-dark\"] {");
    assert!(system.len() > 10);
    assert_eq!(system, chosen);
}
