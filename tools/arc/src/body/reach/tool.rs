use std::f64::consts::TAU;

use arc_design::Value;
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, overlap};

use crate::body::seat::size;

const SPANNER: &str = include_str!("spanner.csv");
const SOCKET: &str = include_str!("socket.csv");
const KEY: &str = include_str!("key.csv");
const NEAR: f64 = 0.05;
const ALLOWED: f64 = 0.1;
const TURNS: usize = 36;
const FLIPPED: usize = 3;
const FULL: usize = 6;
const LOOSE: f64 = 0.3;
const SEAT: f64 = 0.2;

#[derive(Clone, Copy, Debug)]
pub(super) enum Grip {
    Outside(f64),
    Inside(f64),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub(super) at: V3,
    pub(super) way: V3,
    pub(super) tall: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Own {
    wide: f64,
    long: f64,
}

impl Own {
    pub(super) fn read(value: &Value) -> Option<Self> {
        let length = |name: &str| value.field(name)?.number().map(|size| size.base);
        Some(Self {
            wide: length("d")?,
            long: length("length")?,
        })
    }
}

pub(super) struct Stopped {
    pub(super) by: usize,
    pub(super) gap: f64,
    pub(super) needs: String,
}

struct Table(Vec<Vec<f64>>);

impl Table {
    fn read(text: &str) -> Self {
        let rows = text.lines().skip(1).map(|line| {
            let cells = line.split(',');
            cells.filter_map(|cell| cell.trim().parse().ok()).collect()
        });
        Self(rows.collect())
    }

    fn row(&self, across: f64) -> Option<&[f64]> {
        let same = |row: &&Vec<f64>| row.first().is_some_and(|size| (size - across).abs() < NEAR);
        self.0.iter().find(same).map(Vec::as_slice)
    }
}

pub(super) struct Tools {
    spanners: Table,
    sockets: Table,
    keys: Table,
}

type Others<'a, 'b> = &'a [(usize, &'b Body)];

fn body(leaf: Leaf) -> Body {
    Body {
        path: String::new(),
        leaves: vec![leaf],
    }
}

fn rod(room: &Room, (from, to): (f64, f64), wide: f64) -> Body {
    let r = wide / 2.0;
    let outline = Outline::polygon(&[(0.0, 0.0), (to - from, 0.0), (to - from, r), (0.0, r)]);
    let pose = Pose::new(room.at + room.way * from, room.way, room.way.normal());
    body(Leaf::new(
        "",
        Shape::Turn {
            outline,
            sweep: TAU,
        },
        pose,
    ))
}

fn arm(room: &Room, turn: usize, (up, high): (f64, f64), (wide, long): (f64, f64)) -> Body {
    let (u, v) = (room.way.normal(), room.way.cross(room.way.normal()));
    let share = f64::from(u32::try_from(turn % TURNS).unwrap_or(0)) / 36.0;
    let (sin, cos) = (TAU * share).sin_cos();
    let out = u * cos + v * sin;
    let (w, h) = (wide / 2.0, high / 2.0);
    let outline = Outline::polygon(&[(-w, -h), (w, -h), (w, h), (-w, h)]);
    let pose = Pose::new(room.at + room.way * up, out, room.way.cross(out));
    body(Leaf::new(
        "",
        Shape::Extrude {
            outline,
            length: long,
        },
        pose,
    ))
}

fn hit(tool: &Body, others: Others<'_, '_>) -> Option<(usize, V3)> {
    let mut each = others.iter();
    each.find_map(|(index, other)| Some((*index, overlap(tool, other, ALLOWED)?)))
}

fn swings(others: Others<'_, '_>, steps: usize, shape: impl Fn(usize) -> Body) -> bool {
    let free: Vec<bool> = (0..TURNS)
        .map(|turn| hit(&shape(turn), others).is_none())
        .collect();
    (0..TURNS).any(|start| {
        (0..=steps).all(|step| free.get((start + step) % TURNS).copied().unwrap_or(false))
    })
}

impl Tools {
    pub(super) fn shipped() -> Self {
        Self {
            spanners: Table::read(SPANNER),
            sockets: Table::read(SOCKET),
            keys: Table::read(KEY),
        }
    }

    pub(super) fn know(&self, grip: Grip) -> bool {
        match grip {
            Grip::Outside(across) => {
                self.spanners.row(across).is_some() || self.sockets.row(across).is_some()
            }
            Grip::Inside(across) => self.keys.row(across).is_some(),
        }
    }

    pub(super) fn sure(&self, grip: Grip) -> bool {
        match grip {
            Grip::Outside(across) => self.sockets.row(across).is_some(),
            Grip::Inside(_) => true,
        }
    }

    pub(super) fn stopped(
        &self,
        grip: Grip,
        own: Option<Own>,
        ends: &[Room],
        others: Others<'_, '_>,
    ) -> Option<Stopped> {
        let (Grip::Outside(wide) | Grip::Inside(wide)) = grip;
        let clear = |room: &&Room| hit(&rod(room, (SEAT, SEAT + 1.0), wide), others).is_none();
        let some = ends.len() > 1 && ends.iter().any(|room| clear(&room));
        let mut last = None;
        for room in ends.iter().filter(|room| !some || clear(room)) {
            let near = |(_, other): &&(usize, &Body)| {
                let reach = own.map_or(2.0 * 480.0, |own| 2.0 * own.long);
                other
                    .bounds()
                    .is_some_and(|span| span.holds(room.at, reach))
            };
            let others: Vec<(usize, &Body)> = others.iter().filter(near).copied().collect();
            last = Some(match (own, grip) {
                (Some(own), _) => Self::straight(own, room, &others)?,
                (None, Grip::Outside(across)) => self.outside(across, room, &others)?,
                (None, Grip::Inside(across)) => self.inside(across, room, &others)?,
            });
        }
        last
    }

    fn straight(own: Own, room: &Room, others: Others<'_, '_>) -> Option<Stopped> {
        let (by, spot) = hit(&rod(room, (0.0, own.long), own.wide), others)?;
        let needs = format!(
            "your tool needs {} mm across and {} mm along the axis",
            size(own.wide),
            size(own.long)
        );
        Some(Stopped::new(by, spot, room, needs))
    }

    fn outside(&self, across: f64, room: &Room, others: Others<'_, '_>) -> Option<Stopped> {
        let mut first = None;
        let mut needs = Vec::new();
        if let Some([_, wide, long]) = self.sockets.row(across) {
            let low = (LOOSE - 1.0) * room.tall;
            let found = hit(&rod(room, (low, low + long.max(room.tall)), *wide), others)?;
            first = Some(found);
            needs.push(format!(
                "a socket needs {} mm across for {} mm along the axis (ISO 2725-1)",
                size(*wide),
                size(*long)
            ));
        }
        if let Some([_, thick, wide, long]) = self.spanners.row(across) {
            let low = -room.tall / 2.0;
            let jaw = rod(room, (low, low + thick), *wide);
            let blocked = hit(&jaw, others);
            let handle = |turn: usize| {
                arm(
                    room,
                    turn,
                    (low + thick / 2.0, *thick),
                    (across, long - wide / 2.0),
                )
            };
            if blocked.is_none() && swings(others, FLIPPED, handle) {
                return None;
            }
            first = first
                .or(blocked)
                .or_else(|| (0..TURNS).find_map(|turn| hit(&handle(turn), others)));
            needs.push(format!(
                "an open spanner needs {} mm across the jaw and a {} mm handle that swings 30 degrees (IS 2028)",
                size(*wide),
                size(*long)
            ));
        }
        let (by, spot) = first?;
        Some(Stopped::new(by, spot, room, needs.join("; ")))
    }

    fn inside(&self, across: f64, room: &Room, others: Others<'_, '_>) -> Option<Stopped> {
        let [_, wide, long, short] = self.keys.row(across)? else {
            return None;
        };
        let column = |up: f64| hit(&rod(room, (0.0, up - room.tall), *wide), others);
        let (by, spot) = column(*long)?;
        let low = column(*short);
        let bend = |up: f64| up - room.tall - across / 2.0;
        let bent = |turn: usize| arm(room, turn, (bend(*short), across), (across, *long));
        if low.is_none() && swings(others, FULL, bent) {
            return None;
        }
        let (by, spot) = low.unwrap_or((by, spot));
        let needs = format!(
            "a hexagon key needs {} mm across for {} mm along the axis, then a {} mm arm that swings 60 degrees (ISO 2936)",
            size(*wide),
            size(short - room.tall),
            size(*long)
        );
        Some(Stopped::new(by, spot, room, needs))
    }
}

impl Stopped {
    fn new(by: usize, spot: V3, room: &Room, needs: String) -> Self {
        let away = spot - room.at;
        let gap = (away - room.way * away.dot(room.way)).size();
        Self { by, gap, needs }
    }
}
