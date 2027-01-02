#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    pub setting: &'static str,
    pub ending: &'static str,
    pub(crate) engine: &'static str,
    pub(crate) binary: bool,
}

const fn dwg(setting: &'static str, engine: &'static str) -> Release {
    Release {
        setting,
        ending: "dwg",
        engine,
        binary: true,
    }
}

const fn dxf(setting: &'static str, engine: &'static str, binary: bool) -> Release {
    Release {
        setting,
        ending: "dxf",
        engine,
        binary,
    }
}

impl Release {
    pub const DWG: Self = dwg("r2018", "dwg-ac32");
    pub const DXF: Self = dxf("text", "dxf", false);
    pub(crate) const ALL: [Self; 9] = [
        Self::DWG,
        dwg("r2013", "dwg-ac27"),
        dwg("r2010", "dwg-ac24"),
        dwg("r2007", "dwg-ac21"),
        dwg("r2004", "dwg-ac18"),
        dwg("r2000", "dwg-ac15"),
        Self::DXF,
        dxf("binary", "dxf-binary", true),
        dxf("r12", "dxf-r12", false),
    ];

    #[must_use]
    pub fn is_dwg(self) -> bool {
        self.ending == Self::DWG.ending
    }

    #[must_use]
    pub fn of(ending: &str, setting: Option<&str>) -> Option<Self> {
        let mut same = Self::ALL.into_iter().filter(|row| row.ending == ending);
        match setting {
            None => same.next(),
            Some(setting) => same.find(|row| row.setting == setting),
        }
    }
}
