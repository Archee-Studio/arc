use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

#[must_use]
pub const fn spot(x: f64, y: f64) -> Spot {
    Spot { x, y }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pen {
    Bold,
    Thin,
    Axis,
    Hatch,
}

impl Pen {
    const fn class(self) -> &'static str {
        match self {
            Self::Bold => "b",
            Self::Thin => "t",
            Self::Axis => "c",
            Self::Hatch => "h",
        }
    }

    #[must_use]
    pub const fn width(self) -> f64 {
        match self {
            Self::Bold => 0.5,
            Self::Thin => 0.18,
            Self::Axis => 0.13,
            Self::Hatch => 0.1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Middle,
    Right,
    Up,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub at: Spot,
    pub side: Side,
    pub size: f64,
    pub clear: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub wide: f64,
    pub high: f64,
    pub lines: Vec<(Spot, Spot, Pen)>,
    pub tips: Vec<[Spot; 3]>,
    pub labels: Vec<Label>,
}

fn write_safe(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    out.reserve(bytes.len());
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let rep = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            _ => continue,
        };
        if i > start
            && let Some(head) = text.get(start..i)
        {
            out.push_str(head);
        }
        out.push_str(rep);
        start = i + 1;
    }
    if start < bytes.len()
        && let Some(tail) = text.get(start..)
    {
        out.push_str(tail);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Styled,
    Flat,
}

impl Drawing {
    #[must_use]
    pub fn svg(&self) -> String {
        self.written(Look::Styled)
    }

    #[must_use]
    pub fn flat(&self) -> String {
        self.written(Look::Flat)
    }

    fn write_lines(&self, out: &mut String, look: Look) {
        let styled = look == Look::Styled;
        let mut last: Option<(Spot, Pen)> = None;
        for (a, b, pen) in &self.lines {
            if last != Some((*a, *pen)) {
                if last.is_some() {
                    out.push_str("\"/>\n");
                }
                if styled {
                    out.push_str("<path class=\"");
                    out.push_str(pen.class());
                    out.push_str("\" d=\"M");
                } else {
                    let dash = if *pen == Pen::Axis {
                        " stroke-dasharray=\"4 1 .6 1\""
                    } else {
                        ""
                    };
                    let done = write!(
                        out,
                        "<path fill=\"none\" stroke=\"#000\" stroke-width=\"{}\"{dash} d=\"M",
                        pen.width()
                    );
                    debug_assert!(done.is_ok());
                }
                let done = write!(out, "{:.3} {:.3}", a.x, a.y);
                debug_assert!(done.is_ok());
            }
            let done = write!(out, "L{:.3} {:.3}", b.x, b.y);
            debug_assert!(done.is_ok());
            last = Some((*b, *pen));
        }
        if last.is_some() {
            out.push_str("\"/>\n");
        }
    }

    fn write_labels(&self, out: &mut String, look: Look) {
        let styled = look == Look::Styled;
        for label in &self.labels {
            let at = label.at;
            let halo = match (label.clear, styled) {
                (true, _) => "",
                (false, true) => " class=\"w\"",
                (false, false) => " stroke=\"#fff\" stroke-width=\"1\" paint-order=\"stroke\"",
            };
            let font = if styled { "" } else { " font-family=\"Arial\"" };
            let anchor = match label.side {
                Side::Left | Side::Up => "start",
                Side::Middle => "middle",
                Side::Right => "end",
            };
            let done = write!(out, "<text{halo}{font}");
            debug_assert!(done.is_ok());
            if label.side == Side::Up {
                let done = write!(out, " transform=\"rotate(-90 {:.3} {:.3})\"", at.x, at.y);
                debug_assert!(done.is_ok());
            }
            let done = write!(
                out,
                " x=\"{:.3}\" y=\"{:.3}\" font-size=\"{:.3}\" text-anchor=\"{anchor}\">",
                at.x, at.y, label.size
            );
            debug_assert!(done.is_ok());
            write_safe(out, &label.text);
            out.push_str("</text>\n");
        }
    }

    fn written(&self, look: Look) -> String {
        let styled = look == Look::Styled;
        let (wide, high) = (self.wide, self.high);
        let est = 512 + self.lines.len() * 28 + self.tips.len() * 64 + self.labels.len() * 96;
        let mut out = String::with_capacity(est);
        let done = writeln!(
            out,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide:.2}mm\" height=\"{high:.2}mm\" viewBox=\"0 0 {wide:.2} {high:.2}\">"
        );
        debug_assert!(done.is_ok());
        if styled {
            out.push_str(
                "<style>path{fill:none;stroke:#000;stroke-width:.18}.b{stroke-width:.5}.c{stroke-dasharray:4 1 .6 1;stroke-width:.13}.h{stroke-width:.1}.a{fill:#000;stroke:none}.w{stroke:#fff;stroke-width:1;paint-order:stroke}text{font-family:Arial,Helvetica,sans-serif}</style>\n",
            );
        }
        self.write_lines(&mut out, look);
        let tip = if styled {
            "class=\"a\""
        } else {
            "fill=\"#000\""
        };
        for [a, b, c] in &self.tips {
            let done = writeln!(
                out,
                "<path {tip} d=\"M{:.3} {:.3}L{:.3} {:.3}L{:.3} {:.3}Z\"/>",
                a.x, a.y, b.x, b.y, c.x, c.y
            );
            debug_assert!(done.is_ok());
        }
        self.write_labels(&mut out, look);
        out.push_str("</svg>\n");
        out
    }
}
