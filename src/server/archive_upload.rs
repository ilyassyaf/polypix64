//! The multipart allowance belongs to Open, not to Save/export JSON or other uploads.
use super::{AppState, Json, StatusCode, Value};
use crate::pp64;
use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Request};
use axum::http::request::Parts;
use axum::routing::{post, MethodRouter};
use serde_json::json;

type ApiError = (StatusCode, Json<Value>);
pub(super) const MULTIPART_OVERHEAD: usize = 64 * 1024;

fn error(status: StatusCode, detail: String) -> ApiError {
    (status, Json(json!({ "detail": detail })))
}

pub(super) fn archive_error(e: anyhow::Error) -> ApiError {
    let status = if e.is::<pp64::LimitExceeded>() {
        StatusCode::PAYLOAD_TOO_LARGE
    } else {
        StatusCode::BAD_REQUEST
    };
    error(status, format!("{e:#}"))
}

pub(super) fn route(file_limit: usize, overhead: usize) -> MethodRouter<AppState> {
    post(
        move |parts: Parts, wire: Result<Bytes, BytesRejection>| async move {
            let wire = wire.map_err(|e| error(e.status(), e.body_text()))?;
            let bytes = upload_file(parts, wire, file_limit, overhead).await?;
            let mut result = json!({ "ok": true });
            result["data"] = tokio::task::spawn_blocking(move || pp64::decode_pp64(&bytes))
                .await
                .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "Archive decoder unavailable".into()))?
                .map_err(archive_error)?;
            Ok::<_, ApiError>(Json(result))
        },
    )
    .layer(DefaultBodyLimit::max(file_limit + overhead))
}

async fn upload_file(
    parts: Parts,
    wire: Bytes,
    file_limit: usize,
    overhead: usize,
) -> Result<Bytes, ApiError> {
    // Measure the *entire* limited body, including trailing fields and framing,
    // without trusting Content-Length. Parsing only up to the first file can't do that.
    let wire_len = wire.len();
    let mut mp = Multipart::from_request(Request::from_parts(parts, Body::from(wire)), &())
        .await
        .map_err(|e| error(e.status(), e.body_text()))?;
    let multipart_error =
        |e: axum::extract::multipart::MultipartError| error(e.status(), e.body_text());
    let mut file = Bytes::new();
    let mut fallback = Bytes::new();
    while let Some(field) = mp.next_field().await.map_err(multipart_error)? {
        let is_preferred = field.name() == Some("file") || field.file_name().is_some();
        let data = field.bytes().await.map_err(multipart_error)?;
        if data.is_empty() {
            continue;
        }
        if is_preferred {
            file = data;
            break;
        }
        if fallback.is_empty() {
            fallback = data;
        }
    }
    if file.is_empty() {
        file = fallback;
    }
    pp64::check_file_size(file.len(), file_limit).map_err(archive_error)?;
    if wire_len - file.len() > overhead {
        return Err(error(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("Multipart overhead exceeds {overhead} bytes"),
        ));
    }
    if file.is_empty() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "missing .pp64 file upload".into(),
        ));
    }
    Ok(file)
}
