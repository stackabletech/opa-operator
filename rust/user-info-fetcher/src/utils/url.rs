use snafu::{Snafu, ensure};

#[derive(Debug, PartialEq, Eq, Snafu)]
pub enum UrlError {
    #[snafu(display(
        "failed to use {segments} as url path segment{plural}",
        segments = segments.join(", "),
        plural = if segments.len() == 1 { "" } else { "s" }
    ))]
    InvalidSegments { segments: Vec<String> },

    #[snafu(display("failed to append path segments to url as it cannot be a base"))]
    CannotBeABase,
}

/// An extension trait for [`url::Url`], most notably providing a safe alternative for
/// [`url::Url::join`]: [`UrlExt::join_safe`].
pub trait UrlExt: Sized {
    /// Returns a clone of this URL with each of `segments` appended as exactly one URL path segment
    /// to the existing path segments.
    ///
    /// Compared to [`url::Url::join`], it protects users against (accidental) misuse (especially
    /// when dealing with untrusted input) in two ways:
    ///
    /// 1. It rejects invalid segments: Empty segments, `.`, `..`, and segments containing any of
    ///    `\t`, `\n`, `\r`.
    /// 2. It only appends segments, the base URL is never replaced.
    fn join_safe<T>(&self, segments: &[T]) -> Result<Self, UrlError>
    where
        T: AsRef<str>;
}

impl UrlExt for url::Url {
    fn join_safe<T>(&self, segments: &[T]) -> Result<Self, UrlError>
    where
        T: AsRef<str>,
    {
        let invalid_segments = segments
            .iter()
            .map(AsRef::as_ref)
            .filter(|s| matches!(*s, "" | "." | "..") || s.contains(['\t', '\n', '\r']))
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();

        ensure!(
            invalid_segments.is_empty(),
            InvalidSegmentsSnafu {
                segments: invalid_segments
            }
        );

        let mut url = self.clone();
        url.path_segments_mut()
            // A URL cannot be a base when:
            //
            // - its scheme is not one of the "special" schemes (http, https, ws, wss, ftp, file), and
            // - it has no authority (no // after the scheme)
            //
            // Examples: mailto:user@example.com, javascript:alert(1)
            //
            // See https://url.spec.whatwg.org/#cannot-be-a-base-url-path-state
            .map_err(|()| CannotBeABaseSnafu.build())?
            .pop_if_empty()
            .extend(segments);

        Ok(url)
    }
}
