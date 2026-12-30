use acadrust::DxfVersion;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    pub setting: &'static str,
    pub ending: &'static str,
    pub(crate) engine: &'static str,
    pub(crate) version: DxfVersion,
    pub(crate) binary: bool,
}

const fn dwg(setting: &'static str, engine: &'static str, version: DxfVersion) -> Release {
    Release {
        setting,
        ending: "dwg",
        engine,
        version,
        binary: true,
    }
}

const fn dxf(
    setting: &'static str,
    engine: &'static str,
    version: DxfVersion,
    binary: bool,
) -> Release {
    Release {
        setting,
        ending: "dxf",
        engine,
        version,
        binary,
    }
}

impl Release {
    pub const DWG: Self = dwg("r2018", "dwg-ac32", DxfVersion::AC1032);
    pub const DXF: Self = dxf("text", "dxf", DxfVersion::AC1032, false);
    pub(crate) const ALL: [Self; 9] = [
        Self::DWG,
        dwg("r2013", "dwg-ac27", DxfVersion::AC1027),
        dwg("r2010", "dwg-ac24", DxfVersion::AC1024),
        dwg("r2007", "dwg-ac21", DxfVersion::AC1021),
        dwg("r2004", "dwg-ac18", DxfVersion::AC1018),
        dwg("r2000", "dwg-ac15", DxfVersion::AC1015),
        Self::DXF,
        dxf("binary", "dxf-binary", DxfVersion::AC1032, true),
        dxf("r12", "dxf-r12", DxfVersion::AC1009, false),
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
