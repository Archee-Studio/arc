use std::collections::BTreeMap;

use crate::error::SimError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct XmlNode {
    pub(crate) name: String,
    pub(crate) line: usize,
    pub(crate) parent: Option<usize>,
    pub(crate) attrs: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct XmlDoc {
    pub(crate) nodes: Vec<XmlNode>,
    pub(crate) roots: Vec<usize>,
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0, line: 1 }
    }

    fn rest(&self) -> &'a str {
        self.src.get(self.pos..).unwrap_or("")
    }

    fn peek_char(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos = self.pos.saturating_add(ch.len_utf8());
        if ch == '\n' {
            self.line = self.line.saturating_add(1);
        }
        Some(ch)
    }

    fn consume_prefix(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            for _ in prefix.chars() {
                let _ch = self.bump_char();
            }
            true
        } else {
            false
        }
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.peek_char() {
            if ch.is_ascii_whitespace() {
                let _ch = self.bump_char();
            } else {
                break;
            }
        }
    }

    fn skip_until(&mut self, end_marker: &str, start_line: usize, label: &str) -> Result<(), SimError> {
        while !self.rest().is_empty() {
            if self.consume_prefix(end_marker) {
                return Ok(());
            }
            let _ch = self.bump_char();
        }
        Err(SimError::XmlParse {
            line: start_line,
            detail: format!("unclosed {label}"),
        })
    }

    fn read_name(&mut self) -> Result<String, SimError> {
        let start = self.pos;
        let line = self.line;
        while let Some(ch) = self.peek_char() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':') {
                let _ch = self.bump_char();
            } else {
                break;
            }
        }
        let name = self.src.get(start..self.pos).unwrap_or("");
        if name.is_empty() {
            return Err(SimError::XmlParse {
                line,
                detail: "expected xml identifier".to_owned(),
            });
        }
        Ok(name.to_owned())
    }

    fn read_attr_value(&mut self) -> Result<String, SimError> {
        let line = self.line;
        let quote = self.bump_char().ok_or_else(|| SimError::XmlParse {
            line,
            detail: "expected quote for attribute value".to_owned(),
        })?;
        if quote != '"' && quote != '\'' {
            return Err(SimError::XmlParse {
                line,
                detail: format!("expected quote for attribute value, got '{quote}'"),
            });
        }
        let start = self.pos;
        while let Some(ch) = self.bump_char() {
            if ch == quote {
                let end = self.pos.saturating_sub(ch.len_utf8());
                let raw = self.src.get(start..end).unwrap_or("");
                return unescape_xml(raw, line);
            }
        }
        Err(SimError::XmlParse {
            line,
            detail: "unterminated attribute value".to_owned(),
        })
    }

    fn parse_attrs(&mut self, tag_line: usize) -> Result<(BTreeMap<String, String>, bool), SimError> {
        let mut attrs = BTreeMap::new();
        loop {
            self.skip_ws();
            if self.consume_prefix("/>") {
                return Ok((attrs, true));
            }
            if self.consume_prefix(">") {
                return Ok((attrs, false));
            }
            if self.rest().is_empty() {
                return Err(SimError::XmlParse {
                    line: tag_line,
                    detail: "unclosed start tag".to_owned(),
                });
            }
            let attr_line = self.line;
            let key = self.read_name()?;
            self.skip_ws();
            if !self.consume_prefix("=") {
                return Err(SimError::XmlParse {
                    line: attr_line,
                    detail: format!("expected '=' after attribute '{key}'"),
                });
            }
            self.skip_ws();
            let val = self.read_attr_value()?;
            if attrs.insert(key.clone(), val).is_some() {
                return Err(SimError::XmlParse {
                    line: attr_line,
                    detail: format!("duplicate attribute '{key}'"),
                });
            }
        }
    }
}

fn unescape_xml(raw: &str, line: usize) -> Result<String, SimError> {
    if !raw.contains('&') {
        return Ok(raw.to_owned());
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp_idx) = rest.find('&') {
        if let Some(prefix) = rest.get(..amp_idx) {
            out.push_str(prefix);
        }
        let after_amp = rest.get(amp_idx.saturating_add(1)..).unwrap_or("");
        let semi_idx = after_amp.find(';').ok_or_else(|| SimError::XmlParse {
            line,
            detail: "unterminated xml entity".to_owned(),
        })?;
        let entity = after_amp.get(..semi_idx).unwrap_or("");
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            other => {
                return Err(SimError::XmlParse {
                    line,
                    detail: format!("unsupported xml entity '&{other};'"),
                });
            }
        }
        rest = after_amp.get(semi_idx.saturating_add(1)..).unwrap_or("");
    }
    out.push_str(rest);
    Ok(out)
}

pub(crate) fn parse_xml(src: &str) -> Result<XmlDoc, SimError> {
    if src.trim().is_empty() {
        return Err(SimError::XmlParse {
            line: 1,
            detail: "empty xml document".to_owned(),
        });
    }
    let mut parser = Parser::new(src);
    let mut nodes: Vec<XmlNode> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();

    while !parser.rest().is_empty() {
        if parser.peek_char() == Some('<') {
            let tag_line = parser.line;
            if parser.consume_prefix("<!--") {
                parser.skip_until("-->", tag_line, "xml comment")?;
                continue;
            }
            if parser.consume_prefix("<?") {
                parser.skip_until("?>", tag_line, "processing instruction")?;
                continue;
            }
            if parser.consume_prefix("<![CDATA[") {
                parser.skip_until("]]>", tag_line, "cdata section")?;
                continue;
            }
            if parser.consume_prefix("</") {
                let close_name = parser.read_name()?;
                parser.skip_ws();
                if !parser.consume_prefix(">") {
                    return Err(SimError::XmlParse {
                        line: tag_line,
                        detail: format!("malformed closing tag '</{close_name}'"),
                    });
                }
                let open_idx = stack.pop().ok_or_else(|| SimError::XmlParse {
                    line: tag_line,
                    detail: format!("unexpected closing tag '</{close_name}>'"),
                })?;
                let open_name = nodes
                    .get(open_idx)
                    .map(|n| n.name.as_str())
                    .unwrap_or("");
                if open_name != close_name {
                    return Err(SimError::XmlParse {
                        line: tag_line,
                        detail: format!(
                            "mismatched closing tag '</{close_name}>', expected '</{open_name}>'"
                        ),
                    });
                }
                continue;
            }
            let _lt = parser.bump_char();
            let name = parser.read_name()?;
            let (attrs, self_closing) = parser.parse_attrs(tag_line)?;
            let parent = stack.last().copied();
            let idx = nodes.len();
            nodes.push(XmlNode { name, line: tag_line, parent, attrs });
            if parent.is_none() {
                roots.push(idx);
            }
            if !self_closing {
                stack.push(idx);
            }
        } else {
            let ch = parser.bump_char().unwrap_or(' ');
            if stack.is_empty() && !ch.is_ascii_whitespace() {
                return Err(SimError::XmlParse {
                    line: parser.line,
                    detail: format!("unexpected text '{ch}' outside root element"),
                });
            }
        }
    }

    if let Some(unclosed_idx) = stack.last().copied() {
        let (uname, uline) = nodes
            .get(unclosed_idx)
            .map(|n| (n.name.as_str(), n.line))
            .unwrap_or(("<unknown>", parser.line));
        return Err(SimError::XmlParse {
            line: uline,
            detail: format!("unclosed tag '<{uname}>'"),
        });
    }

    if roots.is_empty() {
        return Err(SimError::XmlParse {
            line: 1,
            detail: "document contains no root element".to_owned(),
        });
    }

    Ok(XmlDoc { nodes, roots })
}

impl XmlDoc {
    pub(crate) fn has_ancestor(&self, mut idx: usize, ancestor_name: &str) -> bool {
        while let Some(parent_idx) = self.nodes.get(idx).and_then(|n| n.parent) {
            if let Some(parent) = self.nodes.get(parent_idx) {
                if parent.name == ancestor_name {
                    return true;
                }
                idx = parent_idx;
            } else {
                break;
            }
        }
        false
    }

    pub(crate) fn immediate_parent_name(&self, idx: usize) -> Option<&str> {
        let parent_idx = self.nodes.get(idx)?.parent?;
        self.nodes.get(parent_idx).map(|n| n.name.as_str())
    }
}
