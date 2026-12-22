//! The `csview://` protocol, which serves the page and its assets from the
//! binary. Nothing is read from disk and nothing else is reachable.

use std::borrow::Cow;

use super::{i18n, shortcuts};
use crate::application::settings::{Language, Theme};

/// The scheme the webview loads the page from.
pub const SCHEME: &str = "csview";

/// Where the protocol's addresses start. `WebKitGTK` loads the scheme as it
/// is, while `WebView2` does not load a scheme of its own: wry serves it
/// there as an http host named after it.
#[cfg(not(windows))]
const ORIGIN: &str = "csview://localhost";
#[cfg(windows)]
const ORIGIN: &str = "http://csview.localhost";

/// The address of `path` (which starts with `/`) on the protocol.
#[must_use]
pub fn url(path: &str) -> String {
    format!("{ORIGIN}{path}")
}

/// The page, before [`shell`] fills it in.
const TEMPLATE: &str = include_str!("page/index.html");

/// Every asset: its path, its content type and its bytes.
const ASSETS: &[(&str, &str, &[u8])] = &[
    ("/style.css", CSS, include_bytes!("page/style.css")),
    ("/dom/app.js", JS, include_bytes!("page/dom/app.js")),
    (
        "/dom/columnmenu.js",
        JS,
        include_bytes!("page/dom/columnmenu.js"),
    ),
    (
        "/dom/fileoptions.js",
        JS,
        include_bytes!("page/dom/fileoptions.js"),
    ),
    ("/dom/grid.js", JS, include_bytes!("page/dom/grid.js")),
    ("/dom/help.js", JS, include_bytes!("page/dom/help.js")),
    ("/dom/modal.js", JS, include_bytes!("page/dom/modal.js")),
    (
        "/dom/dropdown.js",
        JS,
        include_bytes!("page/dom/dropdown.js"),
    ),
    (
        "/lib/dropdown.js",
        JS,
        include_bytes!("page/lib/dropdown.js"),
    ),
    ("/dom/recent.js", JS, include_bytes!("page/dom/recent.js")),
    (
        "/dom/settings.js",
        JS,
        include_bytes!("page/dom/settings.js"),
    ),
    ("/dom/findbar.js", JS, include_bytes!("page/dom/findbar.js")),
    (
        "/dom/celleditor.js",
        JS,
        include_bytes!("page/dom/celleditor.js"),
    ),
    ("/dom/unheld.js", JS, include_bytes!("page/dom/unheld.js")),
    ("/dom/diskbar.js", JS, include_bytes!("page/dom/diskbar.js")),
    (
        "/dom/cellmenu.js",
        JS,
        include_bytes!("page/dom/cellmenu.js"),
    ),
    (
        "/dom/titleeditor.js",
        JS,
        include_bytes!("page/dom/titleeditor.js"),
    ),
    (
        "/dom/scroller.js",
        JS,
        include_bytes!("page/dom/scroller.js"),
    ),
    (
        "/lib/scrolling.js",
        JS,
        include_bytes!("page/lib/scrolling.js"),
    ),
    ("/lib/editing.js", JS, include_bytes!("page/lib/editing.js")),
    ("/lib/columns.js", JS, include_bytes!("page/lib/columns.js")),
    ("/lib/diskbar.js", JS, include_bytes!("page/lib/diskbar.js")),
    (
        "/lib/cellmenu.js",
        JS,
        include_bytes!("page/lib/cellmenu.js"),
    ),
    ("/lib/help.js", JS, include_bytes!("page/lib/help.js")),
    ("/dom/discard.js", JS, include_bytes!("page/dom/discard.js")),
    ("/dom/saving.js", JS, include_bytes!("page/dom/saving.js")),
    ("/lib/saving.js", JS, include_bytes!("page/lib/saving.js")),
    (
        "/dom/copyconfirm.js",
        JS,
        include_bytes!("page/dom/copyconfirm.js"),
    ),
    ("/dom/gotorow.js", JS, include_bytes!("page/dom/gotorow.js")),
    ("/dom/sortbar.js", JS, include_bytes!("page/dom/sortbar.js")),
    ("/dom/tabs.js", JS, include_bytes!("page/dom/tabs.js")),
    (
        "/lib/fileoptions.js",
        JS,
        include_bytes!("page/lib/fileoptions.js"),
    ),
    (
        "/lib/filtermenu.js",
        JS,
        include_bytes!("page/lib/filtermenu.js"),
    ),
    ("/lib/find.js", JS, include_bytes!("page/lib/find.js")),
    ("/lib/format.js", JS, include_bytes!("page/lib/format.js")),
    ("/lib/i18n.js", JS, include_bytes!("page/lib/i18n.js")),
    ("/lib/keys.js", JS, include_bytes!("page/lib/keys.js")),
    (
        "/lib/navigation.js",
        JS,
        include_bytes!("page/lib/navigation.js"),
    ),
    (
        "/lib/rowcache.js",
        JS,
        include_bytes!("page/lib/rowcache.js"),
    ),
    (
        "/lib/selection.js",
        JS,
        include_bytes!("page/lib/selection.js"),
    ),
    (
        "/lib/sortlist.js",
        JS,
        include_bytes!("page/lib/sortlist.js"),
    ),
    ("/lib/tabs.js", JS, include_bytes!("page/lib/tabs.js")),
    (
        "/lib/viewport.js",
        JS,
        include_bytes!("page/lib/viewport.js"),
    ),
    ("/lib/zoom.js", JS, include_bytes!("page/lib/zoom.js")),
    (
        "/csview.svg",
        "image/svg+xml",
        include_bytes!("../../assets/csview.svg"),
    ),
    (
        "/fonts/inter-latin.woff2",
        WOFF2,
        include_bytes!("page/fonts/inter-latin.woff2"),
    ),
    (
        "/fonts/inter-latin-ext.woff2",
        WOFF2,
        include_bytes!("page/fonts/inter-latin-ext.woff2"),
    ),
    (
        "/fonts/jetbrains-mono-latin.woff2",
        WOFF2,
        include_bytes!("page/fonts/jetbrains-mono-latin.woff2"),
    ),
    (
        "/fonts/jetbrains-mono-latin-ext.woff2",
        WOFF2,
        include_bytes!("page/fonts/jetbrains-mono-latin-ext.woff2"),
    ),
];

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const WOFF2: &str = "font/woff2";

/// An answer to a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The HTTP status.
    pub status: u16,
    /// The content type.
    pub mime: &'static str,
    /// The content.
    pub body: Cow<'static, [u8]>,
}

/// The paths of every asset, for tests that compare them with the files.
pub fn asset_paths() -> impl Iterator<Item = &'static str> {
    ASSETS.iter().map(|(path, _, _)| *path)
}

/// The page for `language` and `theme`, with the interface text and the
/// shortcut table in it, so it is complete before any script runs.
#[must_use]
pub fn shell(language: Language, theme: Theme) -> String {
    let theme = theme
        .attribute()
        .map(|name| format!(" data-theme=\"{name}\""))
        .unwrap_or_default();
    TEMPLATE
        .replacen(
            "<html lang=\"en-US\">",
            &format!("<html lang=\"{}\"{theme}>", language.tag()),
            1,
        )
        .replacen(
            "id=\"strings\">{}<",
            &format!("id=\"strings\">{}<", script_safe(i18n::source(language))),
            1,
        )
        .replacen(
            "id=\"shortcuts\">[]<",
            &format!("id=\"shortcuts\">{}<", script_safe(&shortcuts::json())),
            1,
        )
}

/// JSON that cannot end the `<script>` element holding it: every `<` is
/// written as the escape `\u003c`, which only occurs inside JSON strings.
fn script_safe(json: &str) -> String {
    json.replace('<', "\\u003c")
}

/// The answer to a request for `path`: the page (`shell`) at the root, an
/// asset, or 404.
#[must_use]
pub fn serve(path: &str, shell: &str) -> Response {
    if path == "/" || path == "/index.html" {
        return Response {
            status: 200,
            mime: HTML,
            body: Cow::Owned(shell.as_bytes().to_vec()),
        };
    }
    ASSETS.iter().find(|(asset, _, _)| *asset == path).map_or(
        Response {
            status: 404,
            mime: "text/plain; charset=utf-8",
            body: Cow::Borrowed(b"not found"),
        },
        |(_, mime, bytes)| Response {
            status: 200,
            mime,
            body: Cow::Borrowed(bytes),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn embedded_json(page: &str, id: &str) -> serde_json::Value {
        let start = format!("id=\"{id}\">");
        let from = page.find(&start).unwrap() + start.len();
        let to = from + page[from..].find("</script>").unwrap();
        serde_json::from_str(&page[from..to]).unwrap()
    }

    #[test]
    #[cfg(not(windows))]
    fn urls() {
        assert_eq!(url("/"), "csview://localhost/");
        assert_eq!(url("/style.css"), "csview://localhost/style.css");
    }

    /// The sources the page's policy lets `directive` load from.
    fn policy_sources(directive: &str) -> Vec<String> {
        let start = TEMPLATE.find("Content-Security-Policy").unwrap();
        let content = &TEMPLATE[start..];
        let from = content.find("content=\"").unwrap() + "content=\"".len();
        let policy = &content[from..from + content[from..].find('"').unwrap()];
        policy
            .split(';')
            .map(str::split_whitespace)
            .find_map(|mut words| {
                (words.next() == Some(directive)).then(|| words.map(str::to_owned).collect())
            })
            .unwrap_or_default()
    }

    #[test]
    fn the_policy_lets_the_page_load_its_own_files_on_both_systems() {
        // WebKitGTK serves the page from csview:, WebView2 from an http
        // host (see ORIGIN): a policy naming only one leaves the page
        // unstyled and dead on the other.
        for directive in ["script-src", "style-src", "font-src", "img-src"] {
            assert_eq!(
                policy_sources(directive),
                ["csview:", "http://csview.localhost"],
                "{directive}: both origins and nothing else (NFR-12)"
            );
        }
        assert_eq!(policy_sources("default-src"), ["'none'"]);
        assert!(policy_sources("frame-src").is_empty(), "no such directive");
    }

    #[test]
    #[cfg(windows)]
    fn urls_on_windows() {
        assert_eq!(url("/"), "http://csview.localhost/");
        assert_eq!(url("/style.css"), "http://csview.localhost/style.css");
    }

    #[test]
    fn the_shell_carries_language_theme_text_and_shortcuts() {
        let page = shell(Language::PtBr, Theme::SerenoDark);
        assert!(page.contains("<html lang=\"pt-BR\" data-theme=\"sereno-dark\">"));
        assert_eq!(
            embedded_json(&page, "strings")["action.open"],
            "Abrir arquivo"
        );
        assert_eq!(
            embedded_json(&page, "shortcuts")[0],
            serde_json::json!(["move", ["↑ ↓ ← →"], "grid"])
        );
    }

    #[test]
    fn the_system_theme_sets_no_attribute() {
        let page = shell(Language::EnUs, Theme::System);
        assert!(page.contains("<html lang=\"en-US\">"));
        assert!(!page.contains("data-theme"));
        assert_eq!(embedded_json(&page, "strings")["action.open"], "Open file");
    }

    #[test]
    fn json_cannot_close_its_script() {
        assert_eq!(
            script_safe(r#"{"a":"</script>"}"#),
            r#"{"a":"\u003c/script>"}"#
        );
        let value: serde_json::Value =
            serde_json::from_str(&script_safe(r#"{"a":"<b>"}"#)).unwrap();
        assert_eq!(value["a"], "<b>");
    }

    #[test]
    fn serves_the_page_at_the_root() {
        for path in ["/", "/index.html"] {
            let response = serve(path, "<p>page</p>");
            assert_eq!(response.status, 200);
            assert_eq!(response.mime, HTML);
            assert_eq!(&*response.body, b"<p>page</p>");
        }
    }

    #[test]
    fn serves_assets_with_their_types() {
        let response = serve("/style.css", "");
        assert_eq!((response.status, response.mime), (200, CSS));
        assert_eq!(&*response.body, include_bytes!("page/style.css"));
        assert_eq!(serve("/dom/app.js", "").mime, JS);
        assert_eq!(serve("/csview.svg", "").mime, "image/svg+xml");
        assert_eq!(serve("/fonts/inter-latin.woff2", "").mime, WOFF2);
    }

    #[test]
    fn anything_else_is_not_found() {
        for path in ["/nope.js", "/../Cargo.toml", "/etc/passwd", ""] {
            let response = serve(path, "page");
            assert_eq!(response.status, 404, "{path}");
            assert_eq!(&*response.body, b"not found");
        }
    }
}
