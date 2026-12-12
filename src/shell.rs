//! Magpie's brand colour on the kit's pages, served in place of two of the
//! kit's files.
//!
//! vole-kit's design system (`/static/style.css`, and `/static/shell.css` for
//! the side menu) paints the family's colour and has no setting for a
//! product's own. The kit serves its files before the product's, so these
//! routes answer the same paths with the kit's file followed by
//! `static/magpie-brand.css`: the brand tokens in the magpie's mint, the way
//! Faithful Ferret and Punctual Puffin paint their pages in their own colours.
//! The kit itself, and every other product on it, stays as it is.
//!
//! The answer is the kit's bytes plus Magpie's, so its `ETag` is made from both
//! files' hashes. A browser asks every time and gets `304` when nothing
//! changed, so a new release is never shown with the old colours.

use std::sync::OnceLock;

use axum::Router;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use vole_kit::http::assets::kit_file;

/// Magpie's addition to each of the kit's sheets.
const BRAND: &str = "magpie-brand.css";

/// One of the kit's sheets with Magpie's addition, and the tag of the whole.
struct Joined {
    body: Vec<u8>,
    etag: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The kit's `name` followed by Magpie's [`BRAND`]; `None` if either is
/// missing.
fn join(name: &str) -> Option<Joined> {
    let kit = kit_file(name)?;
    let own = crate::product::static_file(BRAND)?;
    let mut body = kit.data.into_owned();
    body.extend_from_slice(b"\n");
    body.extend_from_slice(&own.data);
    let etag = format!("\"{}{}\"", hex(&kit.sha256[..8]), hex(&own.sha256[..8]));
    Some(Joined { body, etag })
}

fn respond(cell: &'static OnceLock<Option<Joined>>, name: &str, headers: &HeaderMap) -> Response {
    let Some(file) = cell.get_or_init(|| join(name)).as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let not_modified = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == file.etag));
    let mut response = if not_modified {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        (
            [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
            file.body.clone(),
        )
            .into_response()
    };
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if let Ok(v) = HeaderValue::from_str(&file.etag) {
        h.insert(header::ETAG, v);
    }
    response
}

static STYLE: OnceLock<Option<Joined>> = OnceLock::new();
static SHELL: OnceLock<Option<Joined>> = OnceLock::new();

/// `GET /static/style.css` and `/static/shell.css`, in Magpie's colour. Public,
/// like the rest of `/static/`.
pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/static/style.css",
            get(|h: HeaderMap| async move { respond(&STYLE, "style.css", &h) }),
        )
        .route(
            "/static/shell.css",
            get(|h: HeaderMap| async move { respond(&SHELL, "shell.css", &h) }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_joined_sheet_has_both_parts() {
        for name in ["style.css", "shell.css"] {
            let joined = join(name).expect(name);
            let kit = kit_file(name).unwrap();
            let own = crate::product::static_file(BRAND).unwrap();
            assert!(joined.body.starts_with(&kit.data), "{name}");
            assert!(joined.body.ends_with(&own.data), "{name}");
        }
    }
}
