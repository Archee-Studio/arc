use std::fmt::Write as _;

pub(crate) struct Part {
    pub text: String,
    pub kind: &'static str,
}

struct Dice(u64);

impl Dice {
    fn new(seed: usize) -> Self {
        let mut own =
            Self(0x9E37_79B9_7F4A_7C15 ^ ((u64::try_from(seed).unwrap() + 1) * 0x2545_F491));
        for _ in 0..8 {
            own.roll(7);
        }
        own
    }

    fn roll(&mut self, most: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from(self.0 % u64::try_from(most.max(1)).unwrap()).unwrap()
    }

    fn from(&mut self, low: i32, high: i32) -> i32 {
        low + self.roll(high - low + 1)
    }

    fn chance(&mut self, percent: i32) -> bool {
        self.roll(100) < percent
    }
}

struct Draft {
    dice: Dice,
    text: String,
    size: [i32; 3],
    count: usize,
    seen: [bool; 3],
    taken: Vec<[[i32; 2]; 3]>,
}

const fn place(axis: usize, length: i32, at: i32) -> i32 {
    if axis == 0 { at } else { at + length / 2 }
}

impl Draft {
    fn clear(
        &mut self,
        axis: usize,
        face: &str,
        [at, across]: [i32; 2],
        [wide, high, deep]: [i32; 3],
    ) -> bool {
        let high_end = matches!(face, "body.end" | "body.back" | "body.top");
        let reach = self.size[axis];
        let across = if matches!(face, "body.start" | "body.back" | "body.bottom") {
            -across
        } else {
            across
        };
        let along = if high_end {
            [reach / 2 - deep, reach / 2]
        } else {
            [-reach / 2, deep - reach / 2]
        };
        let (a, b) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let mut own = [[0; 2]; 3];
        own[axis] = along;
        own[a] = [at - wide / 2 - 1, at + wide / 2 + 1];
        own[b] = [across - high / 2 - 1, across + high / 2 + 1];
        let free = self.taken.iter().all(|old| {
            (0..3).any(|slot| own[slot][1] <= old[slot][0] || old[slot][1] <= own[slot][0])
        });
        if free {
            self.taken.push(own);
        }
        free
    }

    fn line(&mut self, text: &str) {
        writeln!(self.text, "  {text}").unwrap();
    }

    fn name(&mut self) -> String {
        self.count += 1;
        format!("f{}", self.count)
    }

    fn face(&mut self) -> (usize, &'static str, [i32; 3]) {
        let [x, y, z] = self.size;
        match self.dice.roll(6) {
            0 => (0, "body.end", [y, z, x]),
            1 => (0, "body.start", [y, z, x]),
            2 => (1, "body.front", [x, z, y]),
            3 => (1, "body.back", [x, z, y]),
            4 => (2, "body.bottom", [x, y, z]),
            _ => (2, "body.top", [x, y, z]),
        }
    }

    fn hole(&mut self) {
        let (axis, face, [a, b, deep]) = self.face();
        let r = self.dice.from(2, (a.min(b) / 4).min(9));
        let at = self.dice.from(r + 2 - a / 2, a / 2 - r - 2);
        let across = self.dice.from(r + 2 - b / 2, b / 2 - r - 2);
        let through = self.dice.chance(60);
        let depth = if through {
            deep
        } else {
            self.dice.from(deep / 4, 3 * deep / 4).max(2)
        };
        let wide = r + 2;
        if !self.clear(axis, face, [at, across], [2 * wide, 2 * wide, depth]) {
            return;
        }
        let at = place(axis, a, at);
        let name = self.name();
        self.line(&format!(
            "{name} = hole {{ d = {} mm, depth = {depth} mm }}",
            2 * r
        ));
        self.line(&format!(
            "join {name} in {face} {{ at = {at} mm, across = {across} mm }}"
        ));
        self.seen[axis] = true;
        if through && self.dice.chance(30) {
            let name = self.name();
            let wide = r + self.dice.from(1, 2);
            self.line(&format!(
                "{name} = hole {{ d = {} mm, depth = {} mm }}",
                2 * wide,
                (deep / 4).max(2)
            ));
            self.line(&format!(
                "join {name} in {face} {{ at = {at} mm, across = {across} mm }}"
            ));
        }
    }

    fn pocket(&mut self) {
        let (axis, face, [a, b, deep]) = self.face();
        let wide = self.dice.from(4, a / 2);
        let high = self.dice.from(4, b / 2);
        let at = self.dice.from(-a / 2 + wide / 2 + 2, a / 2 - wide / 2 - 2);
        let across = self.dice.from(-b / 2 + high / 2 + 2, b / 2 - high / 2 - 2);
        let depth = if self.dice.chance(30) {
            deep
        } else {
            self.dice.from(2, deep / 2)
        };
        if !self.clear(axis, face, [at, across], [wide, high, depth]) {
            return;
        }
        let at = place(axis, a, at);
        let least = wide.min(high);
        let round = match self.dice.roll(3) {
            0 => String::new(),
            1 => format!(", round = {} mm", (least / 4).max(1)),
            _ => format!(", round = {} mm", least / 2 - 1),
        };
        let name = self.name();
        if !round.is_empty() {
            self.seen[axis] = true;
        }
        self.line(&format!(
            "{name} = block {{ cut = true, length = {depth} mm, width = {wide} mm, height = {high} mm{round} }}"
        ));
        self.line(&format!(
            "join {name} in {face} {{ at = {at} mm, across = {across} mm }}"
        ));
    }

    fn slot(&mut self) {
        let (axis, face, [a, b, deep]) = self.face();
        let r = self.dice.from(2, (a.min(b) / 5).clamp(2, 6));
        let run = self.dice.from(3, (a - 2 * r - 6).clamp(3, 30));
        let at = self
            .dice
            .from(-a / 2 + r + 2, (a / 2 - run - r - 2).max(-a / 2 + r + 2));
        let across = self.dice.from(-b / 2 + r + 2, b / 2 - r - 2);
        let depth = if self.dice.chance(50) {
            deep
        } else {
            (deep / 3).max(2)
        };
        if !self.clear(
            axis,
            face,
            [at + run / 2, across],
            [run + 2 * r + 1, 2 * r, depth],
        ) {
            return;
        }
        let at = place(axis, a, at);
        let name = self.name();
        self.line(&format!(
            "{name} = slot {{ width = {} mm, length = {run} mm, depth = {depth} mm }}",
            2 * r
        ));
        self.line(&format!(
            "join {name} in {face} {{ at = {at} mm, across = {across} mm }}"
        ));
        self.seen[axis] = true;
    }

    fn step(&mut self) {
        let [x, y, z] = self.size;
        let name = self.name();
        let deep = self.dice.from(3, z / 2);
        let (wide, high, at, across) = match self.dice.roll(4) {
            0 => {
                let w = self.dice.from(4, x / 2);
                (w, y, (x - w) / 2, 0)
            }
            1 => {
                let w = self.dice.from(4, y / 2);
                (x, w, 0, -(y - w) / 2)
            }
            2 => {
                let (w, h) = (self.dice.from(4, x / 2), self.dice.from(4, y / 2));
                (w, h, -(x - w) / 2, (y - h) / 2)
            }
            _ => {
                let w = self.dice.from(4, y / 3);
                (x, w, 0, self.dice.from(-y / 6, y / 6))
            }
        };
        self.line(&format!(
            "{name} = block {{ cut = true, length = {deep} mm, width = {wide} mm, height = {high} mm }}"
        ));
        let at = place(2, x, at);
        self.line(&format!(
            "join {name} in body.top {{ at = {at} mm, across = {across} mm }}"
        ));
    }

    fn boss(&mut self) {
        let (axis, face, [a, b, _]) = self.face();
        let high = self.dice.from(3, 15);
        let name = self.name();
        if self.dice.chance(60) {
            let r = self.dice.from(4, (a.min(b) / 3).max(4));
            let at = self
                .dice
                .from(-(a / 2 - r - 1).max(0), (a / 2 - r - 1).max(0));
            let across = self
                .dice
                .from(-(b / 2 - r - 1).max(0), (b / 2 - r - 1).max(0));
            let at = place(axis, a, at);
            self.line(&format!(
                "{name} = cylinder {{ d = {} mm, length = {high} mm }}",
                2 * r
            ));
            self.line(&format!(
                "join {name} on {face} {{ at = {at} mm, across = {across} mm }}"
            ));
            self.seen[axis] = true;
            return;
        }
        let wide = self.dice.from(4, a / 2);
        let tall = self.dice.from(4, b / 2);
        let at = self.dice.from(-(a - wide) / 2, (a - wide) / 2);
        let at = place(axis, a, at);
        self.line(&format!(
            "{name} = block {{ length = {high} mm, width = {wide} mm, height = {tall} mm }}"
        ));
        self.line(&format!("join {name} on {face} {{ at = {at} mm }}"));
    }

    fn rib(&mut self) {
        let [x, y, z] = self.size;
        let name = self.name();
        let wall = self.dice.from(4, 10);
        let high = self.dice.from(15, 40);
        let thin = self.dice.from(3, (x / 4).max(3));
        let reach = self.dice.from(8, (y - wall - 2).max(8));
        let up = self.dice.from(8, high);
        self.line(&format!(
            "{name} = block {{ length = {high} mm, width = {x} mm, height = {wall} mm }}"
        ));
        self.line(&format!(
            "join {name} on body.top {{ at = {} mm, across = {} mm }}",
            x / 2,
            (y - wall) / 2
        ));
        self.taken
            .push([[-x / 2, x / 2], [-y / 2, y / 2], [z / 4, z]]);
        let web = self.name();
        self.line(&format!(
            "{web} = extrude {{ length = {thin} mm, outline = [[{} mm, {} mm], [{} mm, {} mm], [{} mm, {} mm]] }}",
            y / 2 - wall, z / 2, y / 2 - wall, z / 2 + up, y / 2 - wall - reach, z / 2
        ));
        self.line(&format!(
            "join {web} on body {{ at = {} mm }}",
            self_mid(x, thin)
        ));
        self.seen[0] = true;
    }
}

fn self_mid(x: i32, thin: i32) -> i32 {
    (x - thin) / 2
}

fn outline(draft: &mut Draft) -> String {
    let [_, y, z] = draft.size;
    let dice = &mut draft.dice;
    let (a, b) = (dice.from(8, y / 2), dice.from(6, z / 2));
    let (c, d) = (dice.from(y / 2 + 4, y - 2), dice.from(b + 3, z - 2));
    let r = dice.from(1, 4);
    let points: Vec<(i32, i32, i32)> = match dice.roll(5) {
        0 => vec![
            (0, 0, 0),
            (y, 0, 0),
            (y, b, 0),
            (a, b, 0),
            (a, z, 0),
            (0, z, 0),
        ],
        1 => vec![
            (0, 0, 0),
            (y, 0, 0),
            (y, b, 0),
            (c, b, 0),
            (c, d, 0),
            (a, d, 0),
            (a, z, 0),
            (0, z, 0),
        ],
        2 => vec![
            (0, 0, r),
            (y, 0, r),
            (y, b, 0),
            (a, b, r),
            (a, z, r),
            (0, z, r),
        ],
        3 => vec![(0, 0, 0), (y, 0, 0), (y, b, 0), (a, z, 0), (0, z, 0)],
        _ => vec![
            (0, 0, r),
            (y, 0, 0),
            (y, z - b, 0),
            (y - b, z, 0),
            (0, z, r),
        ],
    };
    let rows: Vec<String> = points
        .into_iter()
        .map(|(p, q, r)| {
            let (p, q) = (p - y / 2, q - z / 2);
            if r > 0 {
                format!("[{p} mm, {q} mm, {r} mm]")
            } else {
                format!("[{p} mm, {q} mm]")
            }
        })
        .collect();
    rows.join(", ")
}

fn turned(seed: usize, mut dice: Dice) -> Part {
    let count = dice.from(2, 4);
    let mut text = String::new();
    let mut chain = Vec::new();
    let mut whole = 0;
    let mut last = 0;
    for index in 0..count {
        let mut d = 2 * dice.from(8, 30);
        if d == last {
            d += 4;
        }
        last = d;
        let length = dice.from(6, 40);
        whole += length;
        writeln!(
            text,
            "  s{index} = cylinder {{ d = {d} mm, length = {length} mm }}"
        )
        .unwrap();
        chain.push(format!("s{index}"));
    }
    writeln!(text, "  join {}", chain.join(", ")).unwrap();
    if dice.chance(60) {
        let d = 2 * dice.from(2, 6);
        let depth = if dice.chance(50) { whole } else { whole / 2 };
        writeln!(text, "  bore = hole {{ d = {d} mm, depth = {depth} mm }}").unwrap();
        writeln!(text, "  join bore in s0.start").unwrap();
    }
    let sign = if seed.is_multiple_of(2) {
        "first"
    } else {
        "third"
    };
    Part {
        kind: "turned",
        text: format!(
            "arc 0.1.0\n\nuse std/hole\n\npart p {{\n{text}  cad = {{ views = [\"front\", \"left\"], projection = \"{sign}\" }}\n}}\n"
        ),
    }
}

pub(crate) fn part(seed: usize) -> Part {
    let mut dice = Dice::new(seed);
    if seed % 10 == 9 {
        return turned(seed, dice);
    }
    let size = [0, 1, 2].map(|_| 2 * dice.from(12, 50));
    let mut draft = Draft {
        dice,
        text: String::new(),
        size,
        count: 0,
        seen: [false; 3],
        taken: Vec::new(),
    };
    let [x, y, z] = size;
    let kind = match seed % 10 {
        0..=3 => "block",
        4..=6 => "profile",
        7 => "ribbed",
        _ => "bossed",
    };
    if kind == "profile" {
        let outline = outline(&mut draft);
        draft.line(&format!(
            "body = extrude {{ length = {x} mm, outline = [{outline}] }}"
        ));
        draft.seen[0] = true;
        for _ in 0..draft.dice.roll(4) {
            let r = draft.dice.from(2, 4);
            let name = draft.name();
            let deep = if draft.dice.chance(60) { x } else { x / 2 };
            let (at, across) = (
                draft.dice.from(r + 2 - y / 2, -2),
                draft.dice.from(r + 2 - z / 2, -2),
            );
            draft.line(&format!(
                "{name} = hole {{ d = {} mm, depth = {deep} mm }}",
                2 * r
            ));
            draft.line(&format!(
                "join {name} in body.end {{ at = {at} mm, across = {across} mm }}"
            ));
        }
        if draft.dice.chance(50) {
            let name = draft.name();
            let r = draft.dice.from(2, 4);
            let at = draft.dice.from(r + 2, x - r - 2);
            let across = y / 2 + draft.dice.from(r + 1, y / 2 - r - 4);
            draft.line(&format!(
                "{name} = hole {{ d = {} mm, depth = {z} mm }}",
                2 * r
            ));
            draft.line(&format!(
                "join {name} in body.side1 {{ at = {at} mm, across = {across} mm }}"
            ));
            draft.seen[2] = true;
        }
    } else {
        draft.line(&format!(
            "body = block {{ length = {x} mm, width = {y} mm, height = {z} mm }}"
        ));
        match kind {
            "ribbed" => draft.rib(),
            "bossed" => draft.boss(),
            _ => {}
        }
        for _ in 0..draft.dice.from(1, 4) {
            match draft.dice.roll(5) {
                0 | 1 => draft.hole(),
                2 => draft.pocket(),
                3 => draft.slot(),
                _ if kind != "ribbed" => draft.step(),
                _ => draft.hole(),
            }
        }
    }
    let mut seen = draft.seen;
    seen[1] = true;
    while seen.iter().filter(|one| **one).count() < 2 {
        let slot = usize::try_from(draft.dice.roll(3)).unwrap();
        seen[slot] = true;
    }
    if draft.dice.chance(50) {
        seen = [true; 3];
    }
    let mut views = Vec::new();
    for (held, name) in seen.into_iter().zip(["\"left\"", "\"front\"", "\"top\""]) {
        if held {
            views.push(name);
        }
    }
    views.sort_by_key(|name| match *name {
        "\"front\"" => 0,
        "\"top\"" => 1,
        _ => 2,
    });
    let sign = match draft.dice.roll(10) {
        0 => String::new(),
        1..=5 => ", projection = \"first\"".to_owned(),
        _ => ", projection = \"third\"".to_owned(),
    };
    Part {
        kind,
        text: format!(
            "arc 0.1.0\n\nuse std/hole\n\npart p {{\n{}  cad = {{ views = [{}]{sign} }}\n}}\n",
            draft.text,
            views.join(", ")
        ),
    }
}
