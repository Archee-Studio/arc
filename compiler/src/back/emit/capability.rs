use std::fmt;

use crate::back::emit::types::ViewKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArtifactFamily {
    Geometry3D,
    Drawing2D,
    Manufacturing,
    Electronics,
    Robotics,
    Simulation,
    Documentation,
    Executable,
    Interchange,
}

impl ArtifactFamily {
    pub const ALL: [Self; 9] = [
        Self::Geometry3D,
        Self::Drawing2D,
        Self::Manufacturing,
        Self::Electronics,
        Self::Robotics,
        Self::Simulation,
        Self::Documentation,
        Self::Executable,
        Self::Interchange,
    ];

    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Geometry3D => "geometry_3d",
            Self::Drawing2D => "drawing_2d",
            Self::Manufacturing => "manufacturing",
            Self::Electronics => "electronics",
            Self::Robotics => "robotics",
            Self::Simulation => "simulation",
            Self::Documentation => "documentation",
            Self::Executable => "executable",
            Self::Interchange => "interchange",
        }
    }
}

impl fmt::Display for ArtifactFamily {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EmitFormat {
    Air,
    IrSummaryJson,
    BomCsv,
    BomJson,
    DossierMd,
    Typst,
    Latex,
    Wat,
    Wasm,
    Step,
    Iges,
    Stl,
    Obj,
    Glb,
    ThreeMf,
    Ply,
    Svg,
    Dxf,
    Dwg,
    Pdf,
    Png,
    Gcode,
    Gerber,
    Excellon,
    KicadPcb,
    Spice,
    Urdf,
    Sdf,
    Mjcf,
    CalculixInp,
}

impl EmitFormat {
    pub const ALL: [Self; 30] = [
        Self::Air,
        Self::IrSummaryJson,
        Self::BomCsv,
        Self::BomJson,
        Self::DossierMd,
        Self::Typst,
        Self::Latex,
        Self::Wat,
        Self::Wasm,
        Self::Step,
        Self::Iges,
        Self::Stl,
        Self::Obj,
        Self::Glb,
        Self::ThreeMf,
        Self::Ply,
        Self::Svg,
        Self::Dxf,
        Self::Dwg,
        Self::Pdf,
        Self::Png,
        Self::Gcode,
        Self::Gerber,
        Self::Excellon,
        Self::KicadPcb,
        Self::Spice,
        Self::Urdf,
        Self::Sdf,
        Self::Mjcf,
        Self::CalculixInp,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Air => "air",
            Self::IrSummaryJson => "ir_summary_json",
            Self::BomCsv => "bom_csv",
            Self::BomJson => "bom_json",
            Self::DossierMd => "dossier_md",
            Self::Typst => "typst",
            Self::Latex => "latex",
            Self::Wat => "wat",
            Self::Wasm => "wasm",
            Self::Step => "step",
            Self::Iges => "iges",
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Glb => "glb",
            Self::ThreeMf => "3mf",
            Self::Ply => "ply",
            Self::Svg => "svg",
            Self::Dxf => "dxf",
            Self::Dwg => "dwg",
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::Gcode => "gcode",
            Self::Gerber => "gerber",
            Self::Excellon => "excellon",
            Self::KicadPcb => "kicad_pcb",
            Self::Spice => "spice",
            Self::Urdf => "urdf",
            Self::Sdf => "sdf",
            Self::Mjcf => "mjcf",
            Self::CalculixInp => "calculix_inp",
        }
    }

    #[must_use]
    pub const fn view_kind(self) -> Option<ViewKind> {
        match self {
            Self::Air | Self::IrSummaryJson => Some(ViewKind::Ir),
            Self::BomCsv | Self::BomJson => Some(ViewKind::Bom),
            Self::DossierMd | Self::Typst | Self::Latex => Some(ViewKind::Doc),
            Self::Wat | Self::Wasm => Some(ViewKind::Wasm),
            Self::Step | Self::Iges | Self::Stl | Self::Obj | Self::Glb | Self::ThreeMf
            | Self::Ply => Some(ViewKind::Model3d),
            Self::Svg | Self::Dxf | Self::Dwg | Self::Pdf | Self::Png => Some(ViewKind::Draw2d),
            Self::Gcode => Some(ViewKind::Cam),
            Self::Gerber | Self::Excellon | Self::KicadPcb | Self::Spice => Some(ViewKind::Pcb),
            Self::Urdf | Self::Sdf | Self::Mjcf => Some(ViewKind::Robot),
            Self::CalculixInp => None,
        }
    }
}

impl fmt::Display for EmitFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetCapability {
    pub format: EmitFormat,
    pub family: ArtifactFamily,
    pub extension: &'static str,
    pub deterministic_digest: bool,
    pub preserves_si_units: bool,
    pub preserves_topo_ids: bool,
    pub human_readable: bool,
}

const fn cap(
    format: EmitFormat,
    family: ArtifactFamily,
    extension: &'static str,
    deterministic_digest: bool,
    preserves_si_units: bool,
    preserves_topo_ids: bool,
    human_readable: bool,
) -> TargetCapability {
    TargetCapability {
        format,
        family,
        extension,
        deterministic_digest,
        preserves_si_units,
        preserves_topo_ids,
        human_readable,
    }
}

#[must_use]
pub const fn capability_of(format: EmitFormat) -> TargetCapability {
    use ArtifactFamily::{
        Documentation, Drawing2D, Electronics, Executable, Geometry3D, Interchange, Manufacturing,
        Robotics, Simulation,
    };
    use EmitFormat::{
        Air, BomCsv, BomJson, CalculixInp, DossierMd, Dwg, Dxf, Excellon, Gcode, Gerber, Glb, Iges,
        IrSummaryJson, KicadPcb, Latex, Mjcf, Obj, Pdf, Ply, Png, Sdf, Spice, Step, Stl, Svg,
        ThreeMf, Typst, Urdf, Wasm, Wat,
    };
    match format {
        Air => cap(format, Interchange, "air", true, true, true, false),
        IrSummaryJson => cap(format, Interchange, "json", true, true, true, true),
        BomCsv => cap(format, Interchange, "csv", true, false, false, true),
        BomJson => cap(format, Interchange, "json", true, false, false, true),
        DossierMd => cap(format, Documentation, "md", true, true, true, true),
        Typst => cap(format, Documentation, "typ", true, true, false, true),
        Latex => cap(format, Documentation, "tex", true, true, false, true),
        Wat => cap(format, Executable, "wat", true, true, false, true),
        Wasm => cap(format, Executable, "wasm", true, false, false, false),
        Step => cap(format, Geometry3D, "step", true, true, true, true),
        Iges => cap(format, Geometry3D, "igs", true, true, false, true),
        Stl => cap(format, Geometry3D, "stl", true, false, false, false),
        Obj => cap(format, Geometry3D, "obj", true, false, false, true),
        Glb => cap(format, Geometry3D, "glb", true, true, true, false),
        ThreeMf => cap(format, Geometry3D, "3mf", true, true, false, true),
        Ply => cap(format, Geometry3D, "ply", true, false, false, true),
        Svg => cap(format, Drawing2D, "svg", true, true, true, true),
        Dxf => cap(format, Drawing2D, "dxf", true, true, false, true),
        Dwg => cap(format, Drawing2D, "dwg", true, true, false, false),
        Pdf => cap(format, Drawing2D, "pdf", true, false, false, false),
        Png => cap(format, Drawing2D, "png", true, false, false, false),
        Gcode => cap(format, Manufacturing, "gcode", true, false, false, true),
        Gerber => cap(format, Electronics, "gbr", true, false, false, true),
        Excellon => cap(format, Electronics, "drl", true, false, false, true),
        KicadPcb => cap(format, Electronics, "kicad_pcb", true, false, false, true),
        Spice => cap(format, Electronics, "sp", true, true, false, true),
        Urdf => cap(format, Robotics, "urdf", true, true, false, true),
        Sdf => cap(format, Robotics, "sdf", true, true, false, true),
        Mjcf => cap(format, Robotics, "mjcf", true, true, false, true),
        CalculixInp => cap(format, Simulation, "inp", true, true, true, true),
    }
}

#[must_use]
pub fn all_capabilities() -> Vec<TargetCapability> {
    EmitFormat::ALL.into_iter().map(capability_of).collect()
}

#[must_use]
pub fn formats_in_family(family: ArtifactFamily) -> Vec<EmitFormat> {
    EmitFormat::ALL
        .into_iter()
        .filter(|&fmt| capability_of(fmt).family == family)
        .collect()
}

#[must_use]
pub fn deterministic_formats() -> Vec<EmitFormat> {
    EmitFormat::ALL
        .into_iter()
        .filter(|&fmt| capability_of(fmt).deterministic_digest)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        ArtifactFamily, EmitFormat, ViewKind, all_capabilities, capability_of,
        deterministic_formats, formats_in_family,
    };

    fn check(ok: bool, msg: &str) -> Result<(), String> {
        if ok { Ok(()) } else { Err(msg.to_owned()) }
    }

    #[test]
    fn capabilities_and_families_are_complete() -> Result<(), String> {
        let caps = all_capabilities();
        check(caps.len() == EmitFormat::ALL.len(), "caps len")?;
        let mut names = BTreeSet::new();
        for c in caps {
            check(!c.extension.is_empty() && !c.extension.starts_with('.'), "ext")?;
            check(!c.format.as_str().is_empty(), "format name")?;
            check(names.insert(c.format.as_str()), "unique format")?;
        }
        let mut seen = BTreeSet::new();
        let det: BTreeSet<EmitFormat> = deterministic_formats().into_iter().collect();
        for family in ArtifactFamily::ALL {
            check(!family.as_str().is_empty(), "family name")?;
            let fmts = formats_in_family(family);
            check(!fmts.is_empty(), "non-empty family")?;
            for f in fmts {
                let c = capability_of(f);
                check(c.family == family && seen.insert(f), "partition")?;
                check(det.contains(&f) == c.deterministic_digest, "det match")?;
            }
        }
        check(seen.len() == EmitFormat::ALL.len(), "all covered")?;
        let air = capability_of(EmitFormat::Air);
        check(
            air.family == ArtifactFamily::Interchange
                && air.extension == "air"
                && air.preserves_si_units
                && air.preserves_topo_ids
                && !air.human_readable
                && air.format.view_kind() == Some(ViewKind::Ir),
            "air",
        )?;
        let step = capability_of(EmitFormat::Step);
        check(
            step.family == ArtifactFamily::Geometry3D
                && step.preserves_si_units
                && step.preserves_topo_ids
                && step.format.view_kind() == Some(ViewKind::Model3d),
            "step",
        )?;
        check(EmitFormat::ALL.len() == 30, "all len 30")?;
        let dwg = capability_of(EmitFormat::Dwg);
        check(
            dwg.family == ArtifactFamily::Drawing2D
                && dwg.extension == "dwg"
                && dwg.deterministic_digest
                && dwg.preserves_si_units
                && !dwg.preserves_topo_ids
                && !dwg.human_readable
                && dwg.format.as_str() == "dwg"
                && dwg.format.view_kind() == Some(ViewKind::Draw2d),
            "dwg",
        )?;
        check(
            capability_of(EmitFormat::CalculixInp).format.view_kind().is_none(),
            "sim view_kind",
        )?;
        Ok(())
    }
}
