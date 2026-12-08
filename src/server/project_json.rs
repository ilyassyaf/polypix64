//! Opt-in gzip for project Save and .pp64 export only. The usual Axum body limit
//! still applies to the bytes on the wire; an independent budget bounds inflation.
use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use flate2::read::MultiGzDecoder;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::io::Read;

const MAX_PROJECT_JSON: usize = 64 * 1024 * 1024;

pub(super) struct ProjectJson<T>(pub(super) T);

fn error(status: StatusCode, detail: &str) -> Response {
    (status, Json(json!({ "detail": detail }))).into_response()
}

fn inflate(wire: &[u8], limit: usize) -> Result<Vec<u8>, (StatusCode, &'static str)> {
    let mut gzip = MultiGzDecoder::new(wire);
    let mut plain = Vec::new();
    let invalid = |_| (StatusCode::BAD_REQUEST, "Invalid or truncated gzip project");
    gzip.by_ref()
        .take(limit as u64)
        .read_to_end(&mut plain)
        .map_err(invalid)?;
    // Probe the decoder itself, not its untrusted gzip size trailer. Do not grow
    // the buffer past the limit just to discover that an extra byte exists.
    if gzip.read(&mut [0]).map_err(invalid)? != 0 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Decoded project exceeds 64 MiB",
        ));
    }
    Ok(plain)
}

impl<S, T> FromRequest<S> for ProjectJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send + 'static,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let mut encodings = req.headers().get_all(header::CONTENT_ENCODING).iter();
        let encoding = encodings.next();
        if encodings.next().is_some() {
            return Err(error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Expected a single project content encoding",
            ));
        }
        if encoding.is_none_or(|e| e.as_bytes().eq_ignore_ascii_case(b"identity")) {
            // Preserve the existing JSON media types, validation and 32 MiB limit.
            return Json::<T>::from_request(req, state)
                .await
                .map(|Json(v)| Self(v))
                .map_err(IntoResponse::into_response);
        }
        if !encoding.is_some_and(|e| e.as_bytes().eq_ignore_ascii_case(b"gzip")) {
            return Err(error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Unsupported project content encoding",
            ));
        }
        let mime = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .unwrap_or("")
            .trim();
        if !mime.eq_ignore_ascii_case("application/json") {
            return Err(error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Expected gzipped application/json",
            ));
        }
        let wire = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        tokio::task::spawn_blocking(move || {
            let plain =
                inflate(&wire, MAX_PROJECT_JSON).map_err(|(s, message)| error(s, message))?;
            Json::<T>::from_bytes(&plain)
                .map(|Json(v)| Self(v))
                .map_err(IntoResponse::into_response)
        })
        .await
        .map_err(|_| {
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Project decoder unavailable",
            )
        })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    #[test]
    fn decoded_limit_checks_actual_length_and_validates_the_trailer() {
        let data = br#"{"name":"a small valid document"}"#;
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(data).unwrap();
        let wire = enc.finish().unwrap();
        assert_eq!(inflate(&wire, data.len()).unwrap(), data);
        assert_eq!(
            inflate(&wire, data.len() - 1).unwrap_err().0,
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(
            inflate(&wire[..wire.len() - 1], data.len()).unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
    }
}
