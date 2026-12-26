#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HatchClass {
    Steel,
    Aluminum,
    Copper,
    Elastomer,
    Composite,
    Concrete,
    Glass,
}

impl HatchClass {
    #[must_use]
    pub fn for_material(material: &str) -> Self {
        let m = material.trim().to_ascii_lowercase();
        let hit = |ks: &str| {
            ks.split(',').any(|k| {
                if k.len() >= 4 {
                    m.contains(k)
                } else {
                    m.split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|t| t == k)
                }
            })
        };
        if hit("bronze,brass,copper,cu,phosphor") {
            Self::Copper
        } else if hit(
            "rubber,elast,nitrile,nbr,viton,epdm,ptfe,plastic,nylon,pom,peek,abs,silicone",
        ) {
            Self::Elastomer
        } else if hit("insul,wood,timber,cork,felt,gasket,compos,cfrp,gfrp,foam") {
            Self::Composite
        } else if hit("concrete,cement,masonry,stone") {
            Self::Concrete
        } else if hit("glass,quartz,ceramic") {
            Self::Glass
        } else if hit("alum,al,6061,7075,light alloy,magnes,titan") {
            Self::Aluminum
        } else {
            Self::Steel
        }
    }

    #[must_use]
    pub const fn pattern(self) -> &'static str {
        match self {
            Self::Steel => "ANSI31",
            Self::Aluminum => "ANSI32",
            Self::Copper => "ANSI33",
            Self::Elastomer => "ANSI37",
            Self::Composite => "ANSI38",
            Self::Concrete => "AR-CONC",
            Self::Glass => "ANSI36",
        }
    }
}

#[must_use]
pub fn hatch_pattern_for(material: &str) -> &'static str {
    HatchClass::for_material(material).pattern()
}
