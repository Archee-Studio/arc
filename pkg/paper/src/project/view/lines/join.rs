pub(crate) use crate::ink::flat::P2;
use crate::project::view::lines::COL_NEAR;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Extend,
    Mark,
    Flush,
}

impl End {
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Extend, _) | (_, Self::Extend) => Self::Extend,
            (Self::Mark, _) | (_, Self::Mark) => Self::Mark,
            _ => Self::Flush,
        }
    }
}

pub(crate) struct Seg {
    pub(crate) a: P2,
    pub(crate) b: P2,
    pub(crate) ends: (End, End),
}

pub(crate) type Span = (f64, f64, End, End);

pub(crate) struct Row {
    pub(crate) at: P2,
    pub(crate) way: P2,
    pub(crate) spans: Vec<Span>,
}

pub(crate) fn merge_segs(mut segs: Vec<Seg>) -> Vec<Seg> {
    segs.sort_by(|a, b| b.a.to(b.b).total_cmp(&a.a.to(a.b)));
    let mut rows: Vec<Row> = Vec::new();
    for seg in segs {
        if seg.a.to(seg.b) <= COL_NEAR {
            continue;
        }
        let off = |row: &Row, p: P2| {
            P2::new(p.x - row.at.x, p.y - row.at.y)
                .dot(row.way.left())
                .abs()
        };
        let hit = rows
            .iter()
            .position(|row| off(row, seg.a) < COL_NEAR && off(row, seg.b) < COL_NEAR);
        let index = hit.unwrap_or_else(|| {
            rows.push(Row {
                at: seg.a,
                way: seg.a.way(seg.b),
                spans: Vec::new(),
            });
            rows.len() - 1
        });
        let Some(row) = rows.get_mut(index) else {
            continue;
        };
        let along = |p: P2| P2::new(p.x - row.at.x, p.y - row.at.y).dot(row.way);
        let (sa, sb) = (along(seg.a), along(seg.b));
        let span = if sa <= sb {
            (sa, sb, seg.ends.0, seg.ends.1)
        } else {
            (sb, sa, seg.ends.1, seg.ends.0)
        };
        row.spans.push(span);
    }
    let mut out = Vec::new();
    for mut row in rows {
        row.spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<Span> = Vec::new();
        for (lo, hi, e0, e1) in row.spans {
            match merged.last_mut() {
                Some(last) if lo <= last.1 + COL_NEAR => {
                    let s = if (lo - last.0).abs() < COL_NEAR {
                        last.2.or(e0)
                    } else {
                        last.2
                    };
                    let (end, e) = if hi > last.1 + COL_NEAR {
                        (hi, e1)
                    } else if (hi - last.1).abs() < COL_NEAR {
                        (last.1, last.3.or(e1))
                    } else {
                        (last.1, last.3)
                    };
                    *last = (last.0, end, s, e);
                }
                _ => merged.push((lo, hi, e0, e1)),
            }
        }
        let kept = merged
            .into_iter()
            .filter(|(lo, hi, _, _)| hi - lo > COL_NEAR);
        out.extend(kept.map(|(lo, hi, e0, e1)| Seg {
            a: row.at.along(row.way, lo),
            b: row.at.along(row.way, hi),
            ends: (e0, e1),
        }));
    }
    out
}
