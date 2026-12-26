use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::infer::StandardId;
use super::ref_id::StandardRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandardDomain {
    Drafting,
    Lines,
    Projection,
    Fits,
    GenTol,
    Gdt,
    Roughness,
    Threads,
    Gears,
    Bearings,
    Fasteners,
    Keys,
    Seals,
    Couplings,
    Springs,
    Materials,
    Welding,
    HeatTreatment,
}

static DOMAIN_ALIASES: LazyLock<BTreeMap<&'static str, StandardDomain>> = LazyLock::new(|| {
    include_str!("domain_aliases.tsv")
        .lines()
        .filter_map(|line| {
            let (alias, code) = line.split_once('\t')?;
            let domain = StandardDomain::ALL
                .into_iter()
                .find(|entry| entry.code() == code)?;
            Some((alias, domain))
        })
        .collect()
});

impl StandardDomain {
    pub const ALL: [Self; 18] = [
        Self::Drafting,
        Self::Lines,
        Self::Projection,
        Self::Fits,
        Self::GenTol,
        Self::Gdt,
        Self::Roughness,
        Self::Threads,
        Self::Gears,
        Self::Bearings,
        Self::Fasteners,
        Self::Keys,
        Self::Seals,
        Self::Couplings,
        Self::Springs,
        Self::Materials,
        Self::Welding,
        Self::HeatTreatment,
    ];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Drafting => "drafting",
            Self::Lines => "lines",
            Self::Projection => "projection",
            Self::Fits => "fits",
            Self::GenTol => "gen_tol",
            Self::Gdt => "gdt",
            Self::Roughness => "roughness",
            Self::Threads => "threads",
            Self::Gears => "gears",
            Self::Bearings => "bearings",
            Self::Fasteners => "fasteners",
            Self::Keys => "keys",
            Self::Seals => "seals",
            Self::Couplings => "couplings",
            Self::Springs => "springs",
            Self::Materials => "materials",
            Self::Welding => "welding",
            Self::HeatTreatment => "heat_treatment",
        }
    }

    #[must_use]
    pub const fn ics_prefix(self) -> &'static str {
        match self {
            Self::Drafting | Self::Lines | Self::Projection => "01.100",
            Self::Fits | Self::GenTol | Self::Gdt | Self::Roughness => "17.040",
            Self::Threads => "21.040",
            Self::Fasteners => "21.060",
            Self::Bearings => "21.100",
            Self::Keys | Self::Couplings => "21.120",
            Self::Seals => "21.140",
            Self::Springs => "21.160",
            Self::Gears => "21.200",
            Self::Welding => "25.160",
            Self::Materials => "77.080",
            Self::HeatTreatment => "77.020",
        }
    }

    #[must_use]
    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Drafting => "Drafting & sheets",
            Self::Lines => "Line conventions",
            Self::Projection => "Projection & views",
            Self::Fits => "Limits & fits",
            Self::GenTol => "General tolerances",
            Self::Gdt => "Geometric tolerancing (GD&T)",
            Self::Roughness => "Surface texture & roughness",
            Self::Threads => "Screw threads",
            Self::Gears => "Gears & basic racks",
            Self::Bearings => "Rolling bearings",
            Self::Fasteners => "Fasteners",
            Self::Keys => "Keys & keyways",
            Self::Seals => "Rotary seals & O-rings",
            Self::Couplings => "Couplings & splines",
            Self::Springs => "Springs",
            Self::Materials => "Engineering materials",
            Self::Welding => "Welding",
            Self::HeatTreatment => "Heat treatment",
        }
    }

    #[must_use]
    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::Drafting => "Bản vẽ và khổ giấy",
            Self::Lines => "Quy ước nét vẽ",
            Self::Projection => "Hình chiếu và mặt cắt",
            Self::Fits => "Dung sai và lắp ghép",
            Self::GenTol => "Dung sai chung",
            Self::Gdt => "Dung sai hình học (GD&T)",
            Self::Roughness => "Nhám bề mặt",
            Self::Threads => "Ren",
            Self::Gears => "Bánh răng và thanh răng cơ sở",
            Self::Bearings => "Ổ lăn",
            Self::Fasteners => "Chi tiết kẹp chặt",
            Self::Keys => "Then và rãnh then",
            Self::Seals => "Phớt chắn dầu và vòng đệm",
            Self::Couplings => "Khớp nối và then hoa",
            Self::Springs => "Lò xo",
            Self::Materials => "Vật liệu cơ khí",
            Self::Welding => "Hàn",
            Self::HeatTreatment => "Nhiệt luyện",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase().replace('-', "_");
        DOMAIN_ALIASES.get(norm.as_str()).copied()
    }
}

impl fmt::Display for StandardDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ProfileMode {
    Iso,
    TcvnModern,
    TcvnLegacy,
    Din,
    Asme,
    Jis,
    Gb,
    Gost,
    Bs,
    Is,
    Ks,
    Nf,
}

impl ProfileMode {
    pub const ALL: [Self; 12] = [
        Self::Iso,
        Self::TcvnModern,
        Self::TcvnLegacy,
        Self::Din,
        Self::Asme,
        Self::Jis,
        Self::Gb,
        Self::Gost,
        Self::Bs,
        Self::Is,
        Self::Ks,
        Self::Nf,
    ];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::TcvnModern => "TCVN",
            Self::TcvnLegacy => "TCVN_LEGACY",
            Self::Din => "DIN",
            Self::Asme => "ASME",
            Self::Jis => "JIS",
            Self::Gb => "GB",
            Self::Gost => "GOST",
            Self::Bs => "BS",
            Self::Is => "IS",
            Self::Ks => "KS",
            Self::Nf => "NF",
        }
    }

    #[must_use]
    pub const fn standard_id(self) -> StandardId {
        match self {
            Self::Iso => StandardId::Iso,
            Self::TcvnModern | Self::TcvnLegacy => StandardId::Tcvn,
            Self::Din => StandardId::Din,
            Self::Asme => StandardId::Asme,
            Self::Jis => StandardId::Jis,
            Self::Gb => StandardId::Gb,
            Self::Gost => StandardId::Gost,
            Self::Bs => StandardId::Bs,
            Self::Is => StandardId::Is,
            Self::Ks => StandardId::Ks,
            Self::Nf => StandardId::Nf,
        }
    }

    #[must_use]
    pub const fn from_standard_id(id: StandardId) -> Self {
        match id {
            StandardId::Iso => Self::Iso,
            StandardId::Tcvn => Self::TcvnModern,
            StandardId::Din => Self::Din,
            StandardId::Asme => Self::Asme,
            StandardId::Jis => Self::Jis,
            StandardId::Gb => Self::Gb,
            StandardId::Gost => Self::Gost,
            StandardId::Bs => Self::Bs,
            StandardId::Is => Self::Is,
            StandardId::Ks => Self::Ks,
            StandardId::Nf => Self::Nf,
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "TCVN_LEGACY" | "TCVN-LEGACY" | "TCVN LEGACY" => Some(Self::TcvnLegacy),
            "TCVN_MODERN" | "TCVN-MODERN" => Some(Self::TcvnModern),
            other => StandardId::parse(other).map(Self::from_standard_id),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainProfile {
    pub mode: ProfileMode,
    pub refs: BTreeMap<StandardDomain, StandardRef>,
}

const ISO_MAP: [(StandardDomain, &str); 18] = [
    (StandardDomain::Drafting, "ISO 5457:1999"),
    (StandardDomain::Lines, "ISO 128-20:1996"),
    (StandardDomain::Projection, "ISO 128-30:2001"),
    (StandardDomain::Fits, "ISO 286-1:2010"),
    (StandardDomain::GenTol, "ISO 2768-1:1989"),
    (StandardDomain::Gdt, "ISO 1101:2017"),
    (StandardDomain::Roughness, "ISO 1302:2002"),
    (StandardDomain::Threads, "ISO 261:1998"),
    (StandardDomain::Gears, "ISO 53:1998"),
    (StandardDomain::Bearings, "ISO 15:2017"),
    (StandardDomain::Fasteners, "ISO 4014:2011"),
    (StandardDomain::Keys, "ISO 773:1969"),
    (StandardDomain::Seals, "ISO 6194-1:2007"),
    (StandardDomain::Couplings, "ISO 14691:2008"),
    (StandardDomain::Springs, "ISO 10243:2010"),
    (StandardDomain::Materials, "ISO 185:2019"),
    (StandardDomain::Welding, "ISO 2553:2019"),
    (StandardDomain::HeatTreatment, "ISO 4885:2018"),
];

const OVERRIDES: [(ProfileMode, &[(StandardDomain, &str)]); 11] = [
    (
        ProfileMode::TcvnModern,
        &[
            (StandardDomain::Drafting, "TCVN 7285:2003"),
            (StandardDomain::Lines, "TCVN 8-20:2002"),
            (StandardDomain::Projection, "TCVN 8-30:2003"),
            (StandardDomain::Fits, "TCVN 2244:1999"),
            (StandardDomain::GenTol, "TCVN 2263-1:2007"),
            (StandardDomain::Gdt, "TCVN 5906:2007"),
            (StandardDomain::Roughness, "TCVN 5707:2007"),
            (StandardDomain::Gears, "TCVN 7585:2006"),
            (StandardDomain::Fasteners, "TCVN 10866:2015"),
            (StandardDomain::Materials, "TCVN 1659:2008"),
        ],
    ),
    (
        ProfileMode::TcvnLegacy,
        &[
            (StandardDomain::Drafting, "TCVN 3821:1983"),
            (StandardDomain::Lines, "TCVN 8-20:2002"),
            (StandardDomain::Projection, "TCVN 8-30:2003"),
            (StandardDomain::Fits, "TCVN 2244:1999"),
            (StandardDomain::GenTol, "TCVN 3886:1984"),
            (StandardDomain::Roughness, "TCVN 5707:1993"),
            (StandardDomain::Threads, "TCVN 2248-77"),
            (StandardDomain::Gears, "TCVN 2258-77"),
            (StandardDomain::Fasteners, "TCVN 189:1985"),
            (StandardDomain::Keys, "TCVN 4216:1986"),
            (StandardDomain::Materials, "TCVN 1659-75"),
        ],
    ),
    (
        ProfileMode::Din,
        &[
            (StandardDomain::Drafting, "DIN EN ISO 5457"),
            (StandardDomain::Lines, "DIN ISO 128-20"),
            (StandardDomain::Projection, "DIN ISO 128-30"),
            (StandardDomain::Fits, "DIN ISO 286-1"),
            (StandardDomain::GenTol, "DIN ISO 2768-1"),
            (StandardDomain::Gdt, "DIN EN ISO 1101"),
            (StandardDomain::Roughness, "DIN EN ISO 1302"),
            (StandardDomain::Threads, "DIN 13-1"),
            (StandardDomain::Gears, "DIN 867"),
            (StandardDomain::Bearings, "DIN 625-1"),
            (StandardDomain::Fasteners, "DIN EN ISO 4014"),
            (StandardDomain::Keys, "DIN 6885-1"),
            (StandardDomain::Seals, "DIN 3760"),
            (StandardDomain::Springs, "DIN 2095"),
            (StandardDomain::Materials, "DIN EN 1561"),
        ],
    ),
    (
        ProfileMode::Asme,
        &[
            (StandardDomain::Drafting, "ASME Y14.1-2020"),
            (StandardDomain::Lines, "ASME Y14.2-2014"),
            (StandardDomain::Projection, "ASME Y14.3-2020"),
            (StandardDomain::Fits, "ASME B4.2-1978"),
            (StandardDomain::Gdt, "ASME Y14.5-2018"),
            (StandardDomain::Roughness, "ASME B46.1-2019"),
            (StandardDomain::Threads, "ASME B1.1-2019"),
            (StandardDomain::Fasteners, "ASME B18.2.1-2012"),
            (StandardDomain::Keys, "ASME B17.1-1967"),
            (StandardDomain::Couplings, "ASME B92.1-1996"),
        ],
    ),
    (
        ProfileMode::Jis,
        &[
            (StandardDomain::Drafting, "JIS B 0001:2019"),
            (StandardDomain::Lines, "JIS Z 8312:1999"),
            (StandardDomain::Projection, "JIS Z 8316:1999"),
            (StandardDomain::Fits, "JIS B 0401-1:2016"),
            (StandardDomain::GenTol, "JIS B 0405:1991"),
            (StandardDomain::Gdt, "JIS B 0021:1998"),
            (StandardDomain::Roughness, "JIS B 0031:2003"),
            (StandardDomain::Threads, "JIS B 0205-2:2001"),
            (StandardDomain::Gears, "JIS B 1701-1:2012"),
            (StandardDomain::Bearings, "JIS B 1512:2011"),
            (StandardDomain::Fasteners, "JIS B 1180:2014"),
            (StandardDomain::Keys, "JIS B 1301:1996"),
            (StandardDomain::Seals, "JIS B 2402-1:2013"),
            (StandardDomain::Materials, "JIS G 5501:1995"),
        ],
    ),
    (
        ProfileMode::Gb,
        &[
            (StandardDomain::Drafting, "GB/T 14689:2008"),
            (StandardDomain::Lines, "GB/T 17450:1998"),
            (StandardDomain::Projection, "GB/T 17451:1998"),
            (StandardDomain::Fits, "GB/T 1800.1:2020"),
            (StandardDomain::GenTol, "GB/T 1804:2000"),
            (StandardDomain::Gdt, "GB/T 1182:2018"),
            (StandardDomain::Roughness, "GB/T 131:2006"),
            (StandardDomain::Threads, "GB/T 193:2003"),
            (StandardDomain::Gears, "GB/T 1356:2001"),
            (StandardDomain::Bearings, "GB/T 273.3:2020"),
            (StandardDomain::Fasteners, "GB/T 5782:2016"),
            (StandardDomain::Keys, "GB/T 1096:2003"),
            (StandardDomain::Seals, "GB/T 13871.1:2007"),
            (StandardDomain::Materials, "GB/T 9439:2010"),
        ],
    ),
    (
        ProfileMode::Gost,
        &[
            (StandardDomain::Drafting, "GOST 2.301-68"),
            (StandardDomain::Lines, "GOST 2.303-68"),
            (StandardDomain::Projection, "GOST 2.305-2008"),
            (StandardDomain::Fits, "GOST 25346-2013"),
            (StandardDomain::GenTol, "GOST 30893.1-2002"),
            (StandardDomain::Gdt, "GOST 2.308-2011"),
            (StandardDomain::Roughness, "GOST 2.309-73"),
            (StandardDomain::Threads, "GOST 24705-2004"),
            (StandardDomain::Gears, "GOST 13755-2015"),
            (StandardDomain::Fasteners, "GOST 7798-70"),
            (StandardDomain::Keys, "GOST 23360-78"),
            (StandardDomain::Seals, "GOST 8752-79"),
            (StandardDomain::Materials, "GOST 1412-85"),
        ],
    ),
    (
        ProfileMode::Bs,
        &[
            (StandardDomain::Drafting, "BS 8888:2020"),
            (StandardDomain::Fits, "BS EN ISO 286-1"),
            (StandardDomain::GenTol, "BS EN ISO 2768-1"),
            (StandardDomain::Gdt, "BS EN ISO 1101"),
            (StandardDomain::Threads, "BS 3643-1:2007"),
            (StandardDomain::Fasteners, "BS EN ISO 4014"),
            (StandardDomain::Keys, "BS 4235-1:1972"),
            (StandardDomain::Materials, "BS EN 1561"),
        ],
    ),
    (
        ProfileMode::Is,
        &[
            (StandardDomain::Drafting, "IS 10711:2001"),
            (StandardDomain::Fits, "IS 919-1:2014"),
            (StandardDomain::GenTol, "IS 2102-1:1993"),
            (StandardDomain::Gdt, "IS 8000-1:1985"),
            (StandardDomain::Threads, "IS 4218-1:2001"),
            (StandardDomain::Fasteners, "IS 1364-1:2018"),
            (StandardDomain::Keys, "IS 2048:1983"),
            (StandardDomain::Materials, "IS 210:2009"),
        ],
    ),
    (
        ProfileMode::Ks,
        &[
            (StandardDomain::Drafting, "KS B 0001:2019"),
            (StandardDomain::Fits, "KS B 0401:2016"),
            (StandardDomain::GenTol, "KS B 0412:2015"),
            (StandardDomain::Gdt, "KS B 0608:2014"),
            (StandardDomain::Threads, "KS B 0201:2017"),
            (StandardDomain::Fasteners, "KS B 1002:2016"),
            (StandardDomain::Keys, "KS B 1311:2016"),
            (StandardDomain::Materials, "KS D 4301:2015"),
        ],
    ),
    (
        ProfileMode::Nf,
        &[
            (StandardDomain::Drafting, "NF E 04-502"),
            (StandardDomain::Fits, "NF E 02-100"),
            (StandardDomain::GenTol, "NF EN ISO 2768-1"),
            (StandardDomain::Gdt, "NF EN ISO 1101"),
            (StandardDomain::Threads, "NF E 03-001"),
            (StandardDomain::Fasteners, "NF EN ISO 4014"),
            (StandardDomain::Keys, "NF E 22-175"),
            (StandardDomain::Materials, "NF EN 1561"),
        ],
    ),
];

fn build_profiles() -> BTreeMap<ProfileMode, DomainProfile> {
    let mut base_refs = BTreeMap::new();
    for (domain, raw) in ISO_MAP {
        if let Ok(parsed) = StandardRef::parse(raw) {
            base_refs.insert(domain, parsed);
        }
    }
    let mut out = BTreeMap::new();
    out.insert(
        ProfileMode::Iso,
        DomainProfile {
            mode: ProfileMode::Iso,
            refs: base_refs.clone(),
        },
    );
    for (mode, entries) in OVERRIDES {
        let mut refs = base_refs.clone();
        for &(domain, raw) in entries {
            if let Ok(parsed) = StandardRef::parse(raw) {
                refs.insert(domain, parsed);
            }
        }
        out.insert(mode, DomainProfile { mode, refs });
    }
    out
}

static PROFILES: LazyLock<BTreeMap<ProfileMode, DomainProfile>> = LazyLock::new(build_profiles);

impl DomainProfile {
    #[must_use]
    pub fn for_mode(mode: ProfileMode) -> Option<&'static Self> {
        PROFILES.get(&mode)
    }

    #[must_use]
    pub fn for_standard(id: StandardId) -> Option<&'static Self> {
        Self::for_mode(ProfileMode::from_standard_id(id))
    }

    #[must_use]
    pub fn get(&self, domain: StandardDomain) -> Option<&StandardRef> {
        self.refs.get(&domain)
    }
}
