#[cfg(feature = "coordinator")]
mod coordinator;
#[cfg(feature = "dom")]
mod dom;
mod gauge;
#[cfg(feature = "ops")]
pub mod ops;
#[cfg(feature = "snapshot")]
mod snapshot;
#[cfg(feature = "wire")]
mod wire;

#[cfg(feature = "coordinator")]
pub use coordinator::{
    Answer, Batch, CannotSave, CatchUp, Change, Coordinator, CoordinatorError, Decision, Draft,
    Drawing, Edit, Entry, Key, Name, Receipt, Record, Refusal, Revision, Stored, Verdict, Work,
    Writer,
};
#[cfg(feature = "dom")]
pub use dom::{
    ALL, Ask, Diff, DomError, Snapshot, diff, folded, quoted, snapshot, strays, written,
};
pub use gauge::{
    ALIGNED, ANGULAR, Ask as GaugeAsk, CORNER, DIAMETER, Form, Gauge, LEADER, LINEAR, Move, RADIUS,
    Redrawn, Refusal as GaugeRefusal, Sweep, TOLERANCE, plain_post, redraw, relabel, renumber,
    signed,
};
#[cfg(feature = "snapshot")]
pub use snapshot::{SnapshotError, fastest, open_snapshot, to_snapshot};

pub const SCENE_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub enum Color {
    Index(i16),
    Rgb([u8; 3]),
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Look {
    pub handle: String,
    pub layer: u32,
    pub color: Option<Color>,
    pub linetype: Option<String>,
    pub lineweight: Option<i16>,
    pub stretch: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Attrib {
    pub tag: String,
    pub text: String,
    pub at: [f64; 2],
    pub height: f64,
    pub rotation: f64,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub enum Run {
    Text {
        text: String,
        height: f64,
    },
    Stack {
        upper: String,
        lower: String,
        kind: char,
        height: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Lettering {
    pub multi: bool,
    pub at: [f64; 2],
    pub height: f64,
    pub rotation: f64,
    pub text: String,
    pub anchor: Option<u8>,
    pub width: Option<f64>,
    pub factor: f64,
    pub oblique: f64,
    pub runs: Option<Vec<Vec<Run>>>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Fill {
    pub loops: Vec<Vec<f64>>,
    pub solid: bool,
    pub pattern: Option<String>,
    pub angle: f64,
    pub scale: f64,
    pub lines: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Placed {
    pub block: String,
    pub at: [f64; 2],
    pub scale: [f64; 2],
    pub rotation: f64,
    pub attribs: Vec<Attrib>,
    pub array: Option<[f64; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Curve {
    pub control: Vec<f64>,
    pub fit: Vec<f64>,
    pub degree: i32,
    pub knots: Vec<f64>,
    pub weights: Vec<f64>,
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub enum Mark {
    Line([f64; 4]),
    Poly {
        points: Vec<f64>,
        bulges: Vec<f64>,
        closed: bool,
    },
    Circle {
        centre: [f64; 2],
        radius: f64,
    },
    Arc {
        centre: [f64; 2],
        radius: f64,
        angles: [f64; 2],
    },
    Ellipse {
        centre: [f64; 2],
        major: [f64; 2],
        ratio: f64,
        params: Option<[f64; 2]>,
    },
    Spline(Curve),
    Text(Lettering),
    Dimension {
        block: String,
        measurement: Option<f64>,
        kind: u8,
        text: Option<String>,
        gauge: Option<Box<gauge::Gauge>>,
    },
    Hatch(Fill),
    Insert(Placed),
    Point([f64; 2]),
    Solid(Vec<f64>),
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Item {
    pub id: u64,
    pub look: Look,
    pub mark: Mark,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Layer {
    pub name: String,
    pub color: Color,
    pub linetype: String,
    pub lineweight: Option<i16>,
    pub off: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Block {
    pub name: String,
    pub base: Option<[f64; 2]>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Viewport {
    pub centre: [f64; 2],
    pub width: f64,
    pub height: f64,
    pub view: [f64; 2],
    pub view_height: f64,
    pub twist: f64,
    pub frozen: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct PartGroup {
    pub key: String,
    pub name: String,
    pub annotates: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Label {
    pub name: String,
    pub about: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Sheet {
    pub units: String,
    pub layout: String,
    pub views: Vec<String>,
    pub extents: [f64; 4],
    pub layers: Vec<Layer>,
    pub blocks: Vec<Block>,
    pub items: Vec<Item>,
    pub model: Option<Vec<Item>>,
    pub viewports: Vec<Viewport>,
    pub parts: Vec<(String, Vec<u32>)>,
    pub groups: Vec<PartGroup>,
    pub group_of: Vec<Option<u32>>,
    pub linetypes: Vec<(String, Vec<f64>)>,
    pub paper_dashes: bool,
    pub bundles: Vec<Vec<String>>,
    pub labels: Vec<Label>,
    pub skipped: Vec<(String, u32)>,
    pub next_id: u64,
}

impl Sheet {
    pub fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    pub fn entities(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .chain(self.model.iter().flatten())
            .chain(self.blocks.iter().flat_map(|block| &block.items))
    }
}
