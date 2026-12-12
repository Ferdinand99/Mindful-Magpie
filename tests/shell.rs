//! The side menu (vole-kit's `Shell::Sidebar`): the entries each role sees, the
//! current entry, the pages that carry the frame, and Magpie's brand colour on
//! the kit's sheets.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use common::{App, Web};

/// The side menu's navigation in `body` (from `<nav class="side-nav"` to its
/// `</nav>`).
fn side_nav(body: &str) -> &str {
    let start = body
        .find(r#"<nav class="side-nav""#)
        .unwrap_or_else(|| panic!("no side menu: {body}"));
    let end = start + body[start..].find("</nav>").expect("an open side menu");
    &body[start..end]
}

/// The side-menu link to `href` (its start tag), if the menu has one.
fn side_link<'a>(nav: &'a str, href: &str) -> Option<&'a str> {
    let needle = format!(r#"<a class="side-link" href="{href}""#);
    let start = nav.find(&needle)?;
    let end = start + nav[start..].find('>')?;
    Some(&nav[start..=end])
}

/// Everybody's entries, in order.
const EVERYONE: [&str; 3] = ["/", "/settings/security", "/settings/tokens"];

/// The administrators' section.
const ADMINS: [&str; 2] = ["/settings/users", "/settings/general"];

#[tokio::test]
async fn each_role_sees_its_entries_in_order() {
    let app = App::new().await;
    for (name, role) in [("vera", "viewer"), ("mia", "editor"), ("ada", "admin")] {
        let mut web = Web::new(&app, name, role).await;
        let page = web.get("/").await;
        assert_eq!(page.status, StatusCode::OK, "{role}: {}", page.body);
        let nav = side_nav(&page.body);
        let mut last = 0;
        for href in EVERYONE {
            let at = nav
                .find(&format!(r#"<a class="side-link" href="{href}""#))
                .unwrap_or_else(|| panic!("{role}: no {href} in {nav}"));
            assert!(at > last || href == "/", "{role}: {href} out of order");
            last = at;
        }
        let admin = role == "admin";
        for href in ADMINS {
            assert_eq!(side_link(nav, href).is_some(), admin, "{role}: {href}");
        }
        assert_eq!(nav.contains(">Manage</h2>"), admin, "{role}: {nav}");
        // The settings item of the top bar is not an entry of its own.
        assert!(side_link(nav, "/settings").is_none(), "{role}");
        // The account at the foot, with the role.
        assert!(page.body.contains(r#"class="side-account""#), "{role}");
        // The top bar and the tab bar of the kit's other frame are not there.
        assert!(!page.body.contains(r#"class="topbar""#), "{role}");
        assert!(!page.body.contains(r#"class="tabbar""#), "{role}");
    }
}

#[tokio::test]
async fn the_current_page_is_marked() {
    let app = App::new().await;
    let mut ada = Web::new(&app, "ada", "admin").await;
    for path in [
        "/",
        "/settings/security",
        "/settings/tokens",
        "/settings/users",
        "/settings/general",
    ] {
        let page = ada.get(path).await;
        assert_eq!(page.status, StatusCode::OK, "{path}: {}", page.body);
        let nav = side_nav(&page.body);
        for href in EVERYONE.iter().chain(ADMINS.iter()) {
            let link = side_link(nav, href).unwrap();
            assert_eq!(
                link.contains(r#"aria-current="page""#),
                *href == path,
                "{path}: {link}"
            );
        }
    }
}

#[tokio::test]
async fn the_frame_has_landmarks_and_a_fold_button() {
    let app = App::new().await;
    let mut mia = Web::new(&app, "mia", "editor").await;
    for path in ["/", "/settings/security"] {
        let page = mia.get(path).await;
        let body = &page.body;
        assert!(
            body.contains(r#"<body class="has-side">"#),
            "{path}: {body}"
        );
        assert!(body.contains(r##"<a class="skip" href="#main">"##));
        assert!(body.contains(r#"<main id="main""#));
        // Folding on a wide screen and the drawer on a phone are buttons that
        // say what they control.
        assert!(body.contains(r#"data-side-collapse aria-controls="side" aria-expanded="true""#));
        assert!(body.contains(r#"data-side-open aria-controls="side" aria-expanded="false""#));
        assert!(body.contains(r#"<link rel="stylesheet" href="/static/shell.css">"#));
        assert!(body.contains(r#"<script src="/static/shell.js"></script>"#));
    }
}

#[tokio::test]
async fn the_consent_pages_are_in_the_frame_with_a_titled_card() {
    let app = App::new().await;
    let mut ada = Web::new(&app, "ada", "admin").await;
    // A request that is not valid: the refusal page.
    let page = ada.get("/connect/extension").await;
    assert_eq!(page.status, StatusCode::BAD_REQUEST, "{}", page.body);
    for needle in [
        r#"<body class="has-side">"#,
        r#"<h1 class="page-title mm-title" id="connect-title">"#,
        r#"<div class="card connect-card">"#,
        r#"href="/static/magpie-ui.css""#,
    ] {
        assert!(page.body.contains(needle), "{needle}: {}", page.body);
    }
}

#[tokio::test]
async fn the_menu_speaks_norwegian() {
    let app = App::new().await;
    let mut ada = Web::new(&app, "ada", "admin").await;
    app.magpie
        .core
        .with_conn(|c| vole_kit::db::settings::set(c, vole_kit::db::settings::LANGUAGE, "nb"))
        .await
        .unwrap();
    let page = ada.get("/").await;
    let nav = side_nav(&page.body);
    assert!(nav.contains(">Startside</span>"), "{nav}");
    assert!(nav.contains(">Administrer</h2>"), "{nav}");
    assert!(!nav.contains(">Manage</h2>"), "{nav}");
}

/// `GET path` without cookies; the status, the body and the `ETag`.
async fn asset(app: &App, path: &str, etag: Option<&str>) -> (StatusCode, String, String) {
    let mut req = Request::get(path);
    if let Some(tag) = etag {
        req = req.header(header::IF_NONE_MATCH, tag);
    }
    let res = app.send(req.body(Body::empty()).unwrap()).await;
    let tag = res.header("etag").to_string();
    (res.status, res.body, tag)
}

#[tokio::test]
async fn the_kits_sheets_carry_magpies_brand_colour() {
    let app = App::new().await;
    for (path, kit_part) in [
        ("/static/style.css", "Vigilant Vole design system"),
        ("/static/shell.css", "vole-kit side-menu shell"),
    ] {
        let (status, body, tag) = asset(&app, path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        let kit_at = body.find(kit_part).unwrap_or_else(|| panic!("{path}: kit"));
        let own_at = body
            .find("--brand: light-dark(#0a7a76, #63e6e2)")
            .unwrap_or_else(|| panic!("{path}: own"));
        assert!(
            kit_at < own_at,
            "{path}: Magpie's part comes after the kit's"
        );
        assert!(!tag.is_empty(), "{path}");
        let (again, _, _) = asset(&app, path, Some(&tag)).await;
        assert_eq!(again, StatusCode::NOT_MODIFIED, "{path}");
    }
    // The kit's script is served as it is.
    let (status, body, _) = asset(&app, "/static/shell.js", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.contains("63e6e2"));
}
