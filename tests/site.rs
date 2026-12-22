//! Checks that hold the website (docs/, FR-70 to FR-72) to the app it
//! presents, so that neither drifts from the other unnoticed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use csview::presentation::shortcuts::SHORTCUTS;
use regex::Regex;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

fn page() -> String {
    read("docs/index.html")
}

/// Text as the browser shows it: entities read, white space collapsed.
fn shown(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The page's English for each key: the text of each element named by
/// `data-i18n`, the `aria-label` of each by `data-i18n-label` and the `alt`
/// of each by `data-i18n-alt`. A key used twice must hold the same text.
fn page_texts() -> BTreeMap<String, String> {
    let page = page();
    let mut texts = BTreeMap::new();
    let mut keep = |key: &str, text: String| {
        let before = texts.insert(key.to_owned(), text.clone());
        assert!(before.is_none_or(|before| before == text), "{key} differs");
    };
    let parts = Regex::new(r#"<\w+[^>]*?\sdata-i18n="([^"]+)"[^>]*>([^<]*)<"#).unwrap();
    for found in parts.captures_iter(&page) {
        keep(&found[1], shown(&found[2]));
    }
    for (marker, attribute) in [("data-i18n-label", "aria-label"), ("data-i18n-alt", "alt")] {
        let tags = Regex::new(&format!(r#"<[^>]*\s{marker}="([^"]+)"[^>]*>"#)).unwrap();
        let value = Regex::new(&format!(r#"\s{attribute}="([^"]*)""#)).unwrap();
        for found in tags.captures_iter(&page) {
            let text = value.captures(&found[0]).expect(attribute)[1].to_owned();
            keep(&found[1], shown(&text));
        }
    }
    texts
}

fn translations(language: &str) -> BTreeMap<String, String> {
    serde_json::from_str(&read(&format!("docs/i18n/{language}.json"))).unwrap()
}

/// The English translations are the page's own text, and pt-BR has every
/// key, each with some text.
#[test]
fn the_site_is_translated_whole() {
    let texts = page_texts();
    assert!(texts.len() > 50, "the page's texts were not found");
    assert_eq!(translations("en-US"), texts);
    let portuguese = translations("pt-BR");
    assert_eq!(
        portuguese.keys().collect::<BTreeSet<_>>(),
        texts.keys().collect::<BTreeSet<_>>()
    );
    let empty: Vec<&String> = portuguese
        .iter()
        .filter(|(_, text)| text.trim().is_empty())
        .map(|(key, _)| key)
        .collect();
    assert!(empty.is_empty(), "untranslated: {empty:?}");
}

/// The version on the page is the one being built.
#[test]
fn the_site_names_this_version() {
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        page().contains(&format!("<b>v{version}</b>")),
        "docs/index.html does not name v{version}"
    );
}

/// Every key the site shows is one of the app's shortcuts (FR-58).
#[test]
fn the_site_shows_only_real_shortcuts() {
    let known: BTreeSet<&str> = SHORTCUTS
        .iter()
        .flat_map(|shortcut| shortcut.keys.iter().copied())
        .collect();
    let keys = Regex::new(r"<kbd data-keys>([^<]+)</kbd>").unwrap();
    let shown: Vec<String> = keys
        .captures_iter(&page())
        .map(|found| found[1].to_owned())
        .collect();
    assert!(shown.len() >= 10, "the site's shortcuts were not found");
    let unknown: Vec<&String> = shown
        .iter()
        .filter(|keys| !known.contains(keys.as_str()))
        .collect();
    assert!(unknown.is_empty(), "not shortcuts of the app: {unknown:?}");
}

/// The palette blocks of `css`, each opener with its lines.
fn palettes(css: &str) -> Vec<(String, String)> {
    let openers = [
        ":root,\n[data-palette=\"sereno-light\"] {",
        ":root:not([data-theme]) {",
        ":root[data-theme=\"sereno-dark\"],\n[data-palette=\"sereno-dark\"] {",
    ];
    openers
        .iter()
        .map(|opener| {
            let from = css.find(opener).expect(opener) + opener.len();
            let to = from + css[from..].find('}').unwrap();
            ((*opener).to_owned(), css[from..to].trim().to_owned())
        })
        .collect()
}

/// The site's palettes are the app's, so its themes look like the app.
#[test]
fn the_site_uses_the_app_s_palettes() {
    let app = palettes(&read("src/presentation/page/style.css"));
    assert!(app.iter().all(|(_, lines)| lines.lines().count() > 10));
    assert_eq!(palettes(&read("docs/style.css")), app);
}

/// The site offers the app's themes, by their names in the app's settings.
#[test]
fn the_site_offers_the_app_s_themes() {
    let page = page();
    let item = Regex::new(r#"role="menuitemradio" value="([^"]+)""#).unwrap();
    let offered: Vec<String> = item
        .captures_iter(&page)
        .map(|found| found[1].to_owned())
        .collect();
    assert_eq!(offered, ["system", "sereno-light", "sereno-dark"]);
    for theme in &offered {
        let key = format!("\"settings.theme.{theme}\"");
        assert!(
            read("src/presentation/page/i18n/en-US.json").contains(&key),
            "the app has no theme {theme}"
        );
    }
    let script = read("docs/lib/site.js");
    assert!(script.contains(r#"["system", "sereno-light", "sereno-dark"]"#));
}

/// The fonts are the app's, byte for byte.
#[test]
fn the_site_uses_the_app_s_fonts() {
    for font in ["inter-latin.woff2", "jetbrains-mono-latin.woff2"] {
        let site = fs::read(root().join("docs/fonts").join(font)).unwrap();
        let app = fs::read(root().join("src/presentation/page/fonts").join(font)).unwrap();
        assert!(site == app, "docs/fonts/{font} is not the app's");
    }
    let icon = fs::read(root().join("docs/csview.svg")).unwrap();
    let app = fs::read(root().join("assets/csview.svg")).unwrap();
    assert!(icon == app, "docs/csview.svg is not the app's icon");
}

/// The site's own address (FR-74).
const ADDRESS: &str = "https://marcos-venicius.github.io/csview/";

/// The repository the install steps clone (FR-70, NFR-04).
const REPOSITORY: &str = "https://github.com/marcos-venicius/csview.git";

/// Where the Windows downloads are (NFR-12): the files of the latest
/// release, which the install section links to.
const DOWNLOADS: [&str; 2] = [
    "https://github.com/marcos-venicius/csview/releases/latest/download/csview-setup-x64.exe",
    "https://github.com/marcos-venicius/csview/releases/latest/download/csview-windows-x64.exe",
];

/// Nothing on the site is fetched from elsewhere (FR-70); its own address
/// only says where it lives, and the downloads are links to follow.
#[test]
fn the_site_fetches_nothing_from_elsewhere() {
    let outside =
        Regex::new(r#"(src|href)="(https?:)?//|url\(\s*["']?(https?:)?//|fetch\(\s*["'`]https?:"#)
            .unwrap();
    for file in [
        "docs/index.html",
        "docs/style.css",
        "docs/dom/site.js",
        "docs/lib/site.js",
    ] {
        let mut text = read(file).replace(&format!("href=\"{ADDRESS}\""), "");
        for download in DOWNLOADS {
            text = text.replace(&format!("href=\"{download}\""), "");
        }
        assert!(
            outside.find(&text).is_none(),
            "{file} reaches outside the site"
        );
    }
}

/// Every absolute address the site gives, for search engines and for links
/// shared (FR-74), is its own, but for the repository the install steps
/// clone and the Windows downloads.
#[test]
fn the_site_names_only_its_own_address() {
    let absolute = Regex::new(r#"https?://[^"\s<]+"#).unwrap();
    for file in ["docs/index.html", "docs/robots.txt", "docs/sitemap.xml"] {
        let text = read(file);
        let foreign: Vec<&str> = absolute
            .find_iter(&text)
            .map(|found| found.as_str())
            .filter(|address| {
                !address.starts_with(ADDRESS)
                    && *address != REPOSITORY
                    && !DOWNLOADS.contains(address)
                    && !address.starts_with("https://schema.org")
                    && !address.starts_with("http://www.sitemaps.org/schemas/")
            })
            .collect();
        assert!(foreign.is_empty(), "{file} names {foreign:?}");
        assert!(text.contains(ADDRESS), "{file} does not name {ADDRESS}");
    }
    let page = page();
    for tag in [
        r#"<link rel="canonical" href="ADDRESS" />"#,
        r#"<meta property="og:url" content="ADDRESS" />"#,
        r#"<meta property="og:image" content="ADDRESSog.png" />"#,
        r#"<meta name="twitter:image" content="ADDRESSog.png" />"#,
        r#"<meta name="twitter:card" content="summary_large_image" />"#,
    ] {
        let tag = tag.replace("ADDRESS", ADDRESS);
        assert!(page.contains(&tag), "missing {tag}");
    }
    assert!(read("docs/robots.txt").contains(&format!("Sitemap: {ADDRESS}sitemap.xml")));
    assert!(read("docs/sitemap.xml").contains(&format!("<loc>{ADDRESS}</loc>")));
}

/// The shared picture is there, as large as the page says it is.
#[test]
fn the_shared_picture_is_1200_by_630() {
    let png = fs::read(root().join("docs/og.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    assert_eq!((size(16), size(20)), (1200, 630));
    let page = page();
    assert!(page.contains(r#"<meta property="og:image:width" content="1200" />"#));
    assert!(page.contains(r#"<meta property="og:image:height" content="630" />"#));
}

/// The structured data reads, and names the version being built and the
/// size the page gives.
#[test]
fn the_structured_data_is_current() {
    let page = page();
    let from = page.find(r#"<script type="application/ld+json">"#).unwrap();
    let from = from + page[from..].find('>').unwrap() + 1;
    let to = from + page[from..].find("</script>").unwrap();
    let data: serde_json::Value = serde_json::from_str(&page[from..to]).unwrap();
    assert_eq!(data["@type"], "SoftwareApplication");
    assert_eq!(data["name"], "csview");
    assert_eq!(data["url"], ADDRESS);
    assert_eq!(data["softwareVersion"], env!("CARGO_PKG_VERSION"));
    let size = data["fileSize"].as_str().unwrap();
    assert!(
        page.contains(&format!("<b>{size}</b>")),
        "the page does not give {size}"
    );
}
