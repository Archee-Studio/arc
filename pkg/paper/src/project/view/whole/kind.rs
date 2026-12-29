use crate::lower::{Node, Value};

use crate::project::view::whole::owed::Owed;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Part,
    Casting,
    Turned,
    WormWheel,
    Bevel,
    Toothed,
    Worm,
    Group,
    Assembly,
}

impl Kind {
    const STATED: [Self; 7] = [
        Self::Part,
        Self::Casting,
        Self::Turned,
        Self::WormWheel,
        Self::Bevel,
        Self::Toothed,
        Self::Worm,
    ];

    const fn word(self) -> &'static str {
        match self {
            Self::Part => "part",
            Self::Casting => "cast",
            Self::Turned => "turned",
            Self::WormWheel => "worm wheel",
            Self::Bevel => "bevel",
            Self::Toothed => "toothed",
            Self::Worm => "worm",
            Self::Group => "group",
            Self::Assembly => "assembly",
        }
    }

    pub(crate) fn stated(node: &Node) -> Option<Self> {
        let word = node.hint("cad", "kind").and_then(Value::text)?;
        Self::STATED.into_iter().find(|kind| kind.word() == word)
    }

    pub(crate) fn of(root: &Node, bodies: usize) -> Self {
        if bodies > 1 {
            return if crate::project::view::whole::drive::drive(root) {
                Self::Assembly
            } else {
                Self::Group
            };
        }
        let built = || root.walk().filter_map(Self::stated).max();
        Self::stated(root).or_else(built).unwrap_or(Self::Part)
    }

    pub(crate) fn seat(self, root: &Node) -> Option<&Node> {
        root.walk().find(|node| Self::stated(node) == Some(self))
    }

    pub(crate) const fn owes(self) -> &'static [Owed] {
        use Owed::{
            Accuracy, Cast, Finish, General, Heat, Limits, Material, Medium, Number, Requirements,
            Seats, Shafts, Sheets, Teeth,
        };
        match self {
            Self::Part => &[Material, Seats, Limits, Finish, General, Number],
            Self::Casting => &[Material, Cast, Seats, Limits, Finish, General, Number],
            Self::Turned => &[Material, Heat, Seats, Limits, Finish, General, Number],
            Self::WormWheel => &[
                Teeth, Accuracy, Material, Seats, Limits, Finish, General, Number,
            ],
            Self::Bevel | Self::Toothed | Self::Worm => &[
                Teeth, Accuracy, Material, Heat, Seats, Limits, Finish, General, Number,
            ],
            Self::Group => &[Number, Sheets],
            Self::Assembly => &[Shafts, Requirements, Medium, Number, Sheets],
        }
    }
}
