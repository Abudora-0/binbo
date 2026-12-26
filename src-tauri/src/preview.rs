//! Hands the webview the bytes of one drive file, so it can be looked at without
//! saving it first. rclone's address and password stay on this side.

use tauri::{
    async_runtime,
    http::{header, Request, Response, StatusCode},
    Manager, Runtime, UriSchemeContext, UriSchemeResponder,
};

use crate::files::Files;

pub const SCHEME: &str = "preview";

/// A player asks for a file piece by piece, and no piece is larger than this.
const CHUNK: u64 = 4 * 1024 * 1024;
/// Images and PDFs are sent whole, so they have to fit in memory.
const MAX_WHOLE: u64 = 60 * 1024 * 1024;

pub fn handle<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let handle = context.app_handle().clone();
    async_runtime::spawn(async move {
        let response = respond(&handle.state::<Files>(), &request)
            .await
            .unwrap_or_else(|(status, message)| refusal(status, message));
        // The phone draws PDFs itself and fetches them from the app's own page.
        #[cfg(mobile)]
        let response = allow_app(response);
        responder.respond(response);
    });
}

#[cfg(mobile)]
fn allow_app(mut response: Response<Vec<u8>>) -> Response<Vec<u8>> {
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("http://tauri.localhost"),
    );
    response
}

type Refusal = (StatusCode, String);

async fn respond(
    files: &Files,
    request: &Request<Vec<u8>>,
) -> std::result::Result<Response<Vec<u8>>, Refusal> {
    let Target {
        account,
        path,
        file,
    } = target(&request.uri().to_string())
        .ok_or((StatusCode::BAD_REQUEST, "No file was named.".to_owned()))?;
    let kind = content_type(&path).ok_or((
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "Binbo cannot show this kind of file.".to_owned(),
    ))?;
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_range);

    let (start, limit) = match range {
        Some((start, end)) => (start, piece(start, end)),
        None => (0, MAX_WHOLE),
    };
    let part = files
        .read(account, &path, file.as_deref(), start, limit)
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.user_message()))?;

    let response = Response::builder()
        .header(header::CONTENT_TYPE, kind)
        // A file is only ever what its name says, never a page.
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store");
    let length = part.bytes.len() as u64;

    let response = if range.is_some() {
        if length == 0 {
            return Err((StatusCode::RANGE_NOT_SATISFIABLE, String::new()));
        }
        let total = part
            .total
            .map_or_else(|| "*".to_owned(), |total| total.to_string());
        response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(
                header::CONTENT_RANGE,
                format!("bytes {start}-{}/{total}", start + length - 1),
            )
    } else if part.total.is_some_and(|total| total > length) {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "This file is too large to preview.".to_owned(),
        ));
    } else {
        response.status(StatusCode::OK)
    };

    response
        .header(header::CONTENT_LENGTH, length)
        .body(part.bytes)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}

fn refusal(status: StatusCode, message: String) -> Response<Vec<u8>> {
    let mut response = Response::new(message.into_bytes());
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response
}

#[derive(Debug, PartialEq)]
struct Target {
    account: i64,
    path: String,
    /// The Drive id, sent when the path alone could mean more than one file.
    file: Option<String>,
}

/// The file named by `?account=1&path=Folder/photo.jpg`, with `&file=<id>` if needed.
fn target(url: &str) -> Option<Target> {
    let url = reqwest::Url::parse(url).ok()?;
    let value = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    Some(Target {
        account: value("account")?.parse().ok()?,
        path: value("path").filter(|path| !path.is_empty())?,
        file: value("file"),
    })
}

/// The first range of a `Range` header, as its first byte and, if given, its last.
fn parse_range(header: &str) -> Option<(u64, Option<u64>)> {
    let (start, end) = header
        .strip_prefix("bytes=")?
        .split(',')
        .next()?
        .split_once('-')?;
    Some((start.trim().parse().ok()?, end.trim().parse().ok()))
}

fn piece(start: u64, end: Option<u64>) -> u64 {
    end.map_or(CHUNK, |end| end.saturating_sub(start).saturating_add(1))
        .min(CHUNK)
}

/// Only these are served. HTML and SVG are left out on purpose, as they can run script.
fn content_type(path: &str) -> Option<&'static str> {
    let (_, extension) = path.rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_file_from_the_address() {
        let url = "http://preview.localhost/file?account=2&path=My+photos%2Fa%26b%23.jpg";
        let found = target(url).unwrap();
        assert_eq!(found.account, 2);
        assert_eq!(found.path, "My photos/a&b#.jpg");
        assert_eq!(found.file, None);
        let twin = target(&format!("{url}&file=1a-B")).unwrap();
        assert_eq!(twin.file.as_deref(), Some("1a-B"));
        assert_eq!(target("http://preview.localhost/file?account=2"), None);
    }

    #[test]
    fn never_serves_more_than_a_chunk() {
        assert_eq!(parse_range("bytes=0-"), Some((0, None)));
        assert_eq!(parse_range("bytes=10-19"), Some((10, Some(19))));
        assert_eq!(parse_range("bytes=-500"), None);
        assert_eq!(piece(0, None), CHUNK);
        assert_eq!(piece(10, Some(19)), 10);
        assert_eq!(piece(0, Some(u64::MAX)), CHUNK);
    }

    #[test]
    fn refuses_anything_that_could_run_script() {
        assert_eq!(content_type("a/Photo.JPG"), Some("image/jpeg"));
        assert_eq!(content_type("page.html"), None);
        assert_eq!(content_type("drawing.svg"), None);
        assert_eq!(content_type("no-extension"), None);
    }
}
