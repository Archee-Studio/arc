use arc_solid::{Body, Box3, V3};

const RAYS: u32 = 36;
const NEAR: f64 = 0.05;
const LEAST: u32 = 2;
const SLACK: f64 = 0.1;
const SURE: f64 = 1.5;

type Span = (f64, f64);

#[derive(Clone, Copy, Debug)]
pub(super) struct Room {
    pub(super) ahead: f64,
    pub(super) behind: f64,
    hits: [u32; 2],
}

impl Default for Room {
    fn default() -> Self {
        Self {
            ahead: f64::INFINITY,
            behind: f64::INFINITY,
            hits: [0; 2],
        }
    }
}

impl Room {
    const fn swapped(self) -> Self {
        Self {
            ahead: self.behind,
            behind: self.ahead,
            hits: self.hits,
        }
    }

    fn meet(&mut self, ours: &[Span], theirs: &[Span]) {
        let (mut ahead, mut behind) = (f64::INFINITY, f64::INFINITY);
        for (low, high) in ours {
            for (start, end) in theirs {
                if *start >= high - NEAR {
                    ahead = ahead.min((start - high).max(0.0));
                } else if *end <= low + NEAR {
                    behind = behind.min((low - end).max(0.0));
                }
            }
        }
        for (gap, slot, count) in [(ahead, &mut self.ahead, 0), (behind, &mut self.behind, 1)] {
            if gap.is_finite() {
                *slot = slot.min(gap);
                if let Some(hits) = self.hits.get_mut(count) {
                    *hits += 1;
                }
            }
        }
    }

    fn settled(mut self) -> Self {
        let [ahead, behind] = self.hits;
        if ahead < LEAST {
            self.ahead = f64::INFINITY;
        }
        if behind < LEAST {
            self.behind = f64::INFINITY;
        }
        self
    }
}

struct Deep {
    long: f64,
    ours: Vec<Span>,
    theirs: Vec<Span>,
}

fn reach(span: &Box3, way: V3) -> Span {
    span.corners()
        .iter()
        .map(|corner| corner.dot(way))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        })
}

fn shared(a: &Box3, b: &Box3, way: V3) -> Option<Span> {
    let ((al, ah), (bl, bh)) = (reach(a, way), reach(b, way));
    let (low, high) = (al.max(bl), ah.min(bh));
    (high - low > NEAR).then_some((low, high))
}

fn common(ours: &[Span], theirs: &[Span]) -> f64 {
    let pairs = ours
        .iter()
        .flat_map(|(a, b)| theirs.iter().map(move |(c, d)| b.min(*d) - a.max(*c)));
    pairs.fold(0.0, f64::max)
}

fn outside(ours: &[Span], theirs: &[Span]) -> Vec<Span> {
    let mut left = ours.to_vec();
    for (start, end) in theirs {
        left = left
            .into_iter()
            .flat_map(|(low, high)| [(low, high.min(*start)), (low.max(*end), high)])
            .filter(|(low, high)| high - low > NEAR)
            .collect();
    }
    left
}

fn cast(a: &Body, b: &Body, way: V3) -> (Room, Vec<Deep>) {
    let (mut room, mut deep) = (Room::default(), Vec::new());
    let (Some(ours), Some(theirs)) = (a.bounds(), b.bounds()) else {
        return (room, deep);
    };
    let u = way.normal();
    let v = way.cross(u);
    let (Some(across), Some(along)) = (shared(&ours, &theirs, u), shared(&ours, &theirs, v)) else {
        return (room, deep);
    };
    let start = reach(&ours.joined(&theirs), way).0 - 1.0;
    let at = |(low, high): Span, step: u32| {
        low + (high - low) * (f64::from(step) + 0.5) / f64::from(RAYS)
    };
    let mut mine = Vec::new();
    let mut other = Vec::new();
    for i in 0..RAYS {
        let u_pos = u * at(across, i);
        for j in 0..RAYS {
            let from = way * start + u_pos + v * at(along, j);
            if !ours.hit(from, way) || !theirs.hit(from, way) {
                continue;
            }
            a.spans_into(from, way, &mut mine);
            if mine.is_empty() {
                continue;
            }
            b.spans_into(from, way, &mut other);
            if other.is_empty() {
                continue;
            }
            let long = common(&mine, &other);
            if long > NEAR {
                deep.push(Deep {
                    long,
                    ours: mine.clone(),
                    theirs: other.clone(),
                });
            } else {
                room.meet(&mine, &other);
            }
        }
    }
    (room, deep)
}

pub(super) fn rooms(a: &Body, b: &Body, ways: &[V3]) -> Vec<Room> {
    let seen: Vec<(Room, Vec<Deep>)> = ways.iter().map(|way| cast(a, b, *way)).collect();
    let most = |deep: &[Deep]| deep.iter().map(|one| one.long).fold(0.0, f64::max);
    let depth = seen
        .iter()
        .map(|(_, deep)| most(deep))
        .filter(|long| *long > 0.0)
        .fold(f64::INFINITY, f64::min);
    let limit = depth * SURE + SLACK;
    let rooms = seen.into_iter().map(|(mut room, deep)| {
        for ray in deep.iter().filter(|ray| ray.long <= limit) {
            let (ours, theirs) = (
                outside(&ray.ours, &ray.theirs),
                outside(&ray.theirs, &ray.ours),
            );
            room.meet(&ours, &theirs);
        }
        room.settled()
    });
    rooms.collect()
}

pub(super) fn table(bodies: &[Body], ways: &[V3]) -> Vec<Vec<Room>> {
    let count = bodies.len();
    let pairs: Vec<(usize, usize)> = (0..count)
        .flat_map(|i| (i + 1..count).map(move |j| (i, j)))
        .collect();
    let found: Vec<(usize, usize, Vec<Room>)> = crate::pool::map_lpt(
        &pairs,
        |&(i, j)| {
            bodies.get(i).map_or(0, |b| b.leaves.len())
                + bodies.get(j).map_or(0, |b| b.leaves.len())
        },
        |&(i, j)| {
            let (Some(a), Some(b)) = (bodies.get(i), bodies.get(j)) else {
                return None;
            };
            Some((i, j, rooms(a, b, ways)))
        },
    )
    .into_iter()
    .flatten()
    .collect();
    let mut table = vec![vec![Room::default(); count * count]; ways.len()];
    for (i, j, rooms) in found {
        for (grid, room) in table.iter_mut().zip(rooms) {
            if let Some(slot) = grid.get_mut(i * count + j) {
                *slot = room;
            }
            if let Some(slot) = grid.get_mut(j * count + i) {
                *slot = room.swapped();
            }
        }
    }
    table
}
