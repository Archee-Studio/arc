pub use crate::mcp::skill::{SKILL_PAGE_NAMES, skill_page};

use crate::args::GlobalOpts;
use crate::error::DriveError;
use crate::render::{CliOutput, OutputFormat, json_escape};

pub fn cmd_skill(page: Option<&str>, global: &GlobalOpts) -> Result<CliOutput, DriveError> {
    let Some((canon, text)) = skill_page(page) else {
        let bad = page.unwrap_or("index");
        return Err(DriveError::Usage(format!(
            "unknown guide topic `{bad}` (run `arc guide list`)"
        )));
    };
    if global.format == OutputFormat::Json {
        return Ok(CliOutput::ok(format!(
            "{{\"ok\":true,\"page\":{},\"text\":{}}}\n",
            json_escape(canon),
            json_escape(text)
        )));
    }
    Ok(CliOutput::ok(text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::{SKILL_PAGE_NAMES, skill_page};

    #[test]
    fn all_named_pages_resolve() {
        for name in SKILL_PAGE_NAMES {
            assert_eq!(skill_page(Some(name)).map(|(k, _)| k), Some(name));
        }
        let full_text = skill_page(Some("full")).map_or("", |(_, text)| text);
        assert!(full_text.contains("std/core") && full_text.contains("dimension"));
        assert_eq!(skill_page(None).map(|(k, _)| k), Some("index"));
        assert_eq!(skill_page(Some("nope")), None);
    }
}
