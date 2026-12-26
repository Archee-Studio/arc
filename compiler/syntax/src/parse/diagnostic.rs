use super::{Parsed, Parser};
use crate::lexer::Span;
use crate::version::{ArcVersion, COMPILER_VERSION, SUPPORTED_MAX, SUPPORTED_MIN};

#[derive(Debug)]
pub(super) enum Header<'a> {
    Missing,
    Invalid(&'a str),
    Newer(ArcVersion),
    Older(ArcVersion),
}

impl Parser<'_> {
    pub(super) fn reject_header(&mut self, span: Span, issue: Header<'_>) -> Parsed<ArcVersion> {
        let unsupported = |value: &str| {
            format!(
                "this `arc` reads Arc {SUPPORTED_MIN} through {SUPPORTED_MAX}, the file says `{value}`"
            )
        };
        match issue {
            Header::Missing => self.fail(
                span,
                "the file does not say which Arc it is written for",
                format!("make the first line `arc {COMPILER_VERSION}`"),
            ),
            Header::Invalid(text) => self.fail(
                span,
                unsupported(text),
                format!("write `arc {COMPILER_VERSION}` (supported: {SUPPORTED_MIN} through {SUPPORTED_MAX})"),
            ),
            Header::Newer(version) => self.fail(
                span,
                format!("this `arc` supports up to Arc {SUPPORTED_MAX}, the file says `{version}`"),
                format!("upgrade `arc` to open files for Arc {version} (this build supports {SUPPORTED_MIN} through {SUPPORTED_MAX})"),
            ),
            Header::Older(version) => self.fail(
                span,
                unsupported(&version.to_string()),
                format!("write `arc {SUPPORTED_MIN}` or newer (up to `arc {SUPPORTED_MAX}`)"),
            ),
        }
    }
}
