use crate::norms::{NormPack, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NormDomain {
    Mechanical,
    Fasteners,
    Drafting,
    PipingPressure,
    Safety,
    Electrical,
    Pcb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NormTopic {
    FitsAndTolerances,
    ToleranceGrades,
    Threads,
    BoltsAndFasteners,
    KeysAndShafts,
    ShaftsAndSplines,
    SpringsAndDrives,
    WeldsAndJoints,
    Gears,
    Bearings,
    MaterialsAndSteel,
    TechnicalDrawings,
    Gdt,
    GdtModifiersAndDatums,
    Piping,
    SealsAndFlanges,
    PressureVessels,
    RobotSafety,
    MachineSafety,
    Emc,
    InsulationCoordination,
    IpEnclosures,
    VoltageAndPower,
    BatteriesAndSensors,
    PcbDesignAndDrc,
    TraceAmpacity,
    PcbFlex,
    PcbHighSpeed,
    PcbAssembly,
    PcbClearanceAndCreepage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandardRef {
    pub pack: NormPack,
    pub code: &'static str,
    pub file: &'static str,
    pub title: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrosswalkEntry {
    pub topic: NormTopic,
    pub domain: NormDomain,
    pub refs: &'static [StandardRef],
}

const ISO: NormPack = NormPack::Iso;
const TCVN: NormPack = NormPack::Tcvn;
const ASME: NormPack = NormPack::Asme;
const IEC: NormPack = NormPack::Iec;
const IPC: NormPack = NormPack::Ipc;

const fn r(
    pack: NormPack,
    code: &'static str,
    file: &'static str,
    title: &'static str,
) -> StandardRef {
    StandardRef {
        pack,
        code,
        file,
        title,
    }
}

const fn e(
    topic: NormTopic,
    domain: NormDomain,
    refs: &'static [StandardRef],
) -> CrosswalkEntry {
    CrosswalkEntry {
        topic,
        domain,
        refs,
    }
}

const ENTRIES: &[CrosswalkEntry] = &[
    e(NormTopic::FitsAndTolerances, NormDomain::Mechanical, &[
        r(ISO, "ISO 286-2", "std/norms/iso/iso.arcl", "ISO limits and fits"),
        r(TCVN, "TCVN 2244", "std/norms/tcvn/tcvn.arcl", "TCVN limits and fits"),
        r(ASME, "ASME B4.1", "std/norms/asme/fits_b4.arcl", "ASME inch preferred limits and fits"),
    ]),
    e(NormTopic::ToleranceGrades, NormDomain::Mechanical, &[
        r(ISO, "ISO 286-1", "std/norms/iso/fits.arcl", "ISO tolerance grades and general tolerances"),
    ]),
    e(NormTopic::Threads, NormDomain::Fasteners, &[
        r(ISO, "ISO 261", "std/norms/iso/fasteners.arcl", "ISO metric screw threads"),
        r(ASME, "ASME B1.1", "std/norms/asme/threads_b1.arcl", "ASME unified inch screw threads"),
    ]),
    e(NormTopic::BoltsAndFasteners, NormDomain::Fasteners, &[
        r(ISO, "ISO 898-1", "std/norms/iso/fasteners.arcl", "ISO mechanical fastener grades"),
        r(ASME, "ASME B18.2.1", "std/norms/asme/threads_b1.arcl", "ASME square and hex bolts"),
    ]),
    e(NormTopic::KeysAndShafts, NormDomain::Mechanical, &[
        r(ISO, "ISO 2491", "std/norms/iso/fasteners.arcl", "ISO parallel keys"),
        r(TCVN, "TCVN 2261", "std/norms/tcvn/drafting_3821.arcl", "TCVN parallel keys"),
        r(ASME, "ASME B17.1", "std/norms/asme/shafts_keys_b17.arcl", "ASME keys and keyseats"),
    ]),
    e(NormTopic::ShaftsAndSplines, NormDomain::Mechanical, &[
        r(ISO, "ISO 4156-1", "std/norms/iso/shafts_splines.arcl", "ISO involute splines"),
        r(ASME, "ASME B106.1M", "std/norms/asme/shafts_keys_b17.arcl", "ASME transmission shafting"),
    ]),
    e(NormTopic::SpringsAndDrives, NormDomain::Mechanical, &[
        r(ISO, "ISO 2162-1", "std/norms/iso/drives_springs.arcl", "ISO springs and mechanical drives"),
        r(ASME, "SAE HS-795", "std/norms/asme/springs_welds.arcl", "SAE helical spring design"),
    ]),
    e(NormTopic::WeldsAndJoints, NormDomain::Fasteners, &[
        r(ISO, "ISO 5817", "std/norms/iso/welds_joints.arcl", "ISO fusion-welded joint quality"),
        r(TCVN, "TCVN 1691", "std/norms/tcvn/welds_castings.arcl", "TCVN welded joints"),
        r(ASME, "AWS D1.1", "std/norms/asme/springs_welds.arcl", "AWS structural welding steel"),
    ]),
    e(NormTopic::Gears, NormDomain::Mechanical, &[
        r(ISO, "ISO 6336-2", "std/norms/iso/gears.arcl", "ISO spur and helical gear rating"),
        r(ASME, "AGMA 2001-D04", "std/norms/asme/bridges.arcl", "AGMA gear tooth rating"),
    ]),
    e(NormTopic::Bearings, NormDomain::Mechanical, &[
        r(ISO, "ISO 281", "std/norms/iso/bearings.arcl", "ISO rolling bearing load ratings"),
    ]),
    e(NormTopic::MaterialsAndSteel, NormDomain::Mechanical, &[
        r(ISO, "ISO 683-1", "std/norms/iso/materials.arcl", "ISO heat-treatable steels"),
        r(TCVN, "TCVN 1766", "std/norms/tcvn/steel_5575.arcl", "TCVN gear and structural steels"),
    ]),
    e(NormTopic::TechnicalDrawings, NormDomain::Drafting, &[
        r(ISO, "ISO 128-20", "std/norms/iso/drafting.arcl", "ISO technical drawing conventions"),
        r(TCVN, "TCVN 3821", "std/norms/tcvn/drafting_3821.arcl", "TCVN technical drawing format"),
        r(ASME, "ASME Y14.3", "std/norms/asme/y14_5_gdt.arcl", "ASME orthographic and pictorial views"),
    ]),
    e(NormTopic::Gdt, NormDomain::Drafting, &[
        r(ISO, "ISO 1101", "std/norms/iso/iso.arcl", "ISO geometrical tolerancing"),
        r(ASME, "ASME Y14.5", "std/norms/asme/y14_5_gdt.arcl", "ASME dimensioning and tolerancing"),
    ]),
    e(NormTopic::GdtModifiersAndDatums, NormDomain::Drafting, &[
        r(ISO, "ISO 2692", "std/norms/iso/gdt.arcl", "ISO GD&T modifiers, datums, and surface finish"),
        r(ASME, "ASME Y14.5-2018", "std/norms/asme/asme.arcl", "ASME Y14.5-2018 and BPVC base rules"),
    ]),
    e(NormTopic::Piping, NormDomain::PipingPressure, &[
        r(ISO, "ISO 4413", "std/norms/iso/fluid_power.arcl", "ISO hydraulic fluid power systems"),
        r(ASME, "ASME B31.3", "std/norms/asme/piping_b31.arcl", "ASME process piping"),
    ]),
    e(NormTopic::SealsAndFlanges, NormDomain::PipingPressure, &[
        r(ISO, "ISO 3601-1", "std/norms/iso/seals_o_rings.arcl", "ISO fluid systems O-ring seals"),
        r(ASME, "ASME B16.5", "std/norms/asme/piping_b31.arcl", "ASME pipe flanges and fittings"),
    ]),
    e(NormTopic::PressureVessels, NormDomain::PipingPressure, &[
        r(TCVN, "QCVN 01:2008", "std/norms/tcvn/qcvn_safety.arcl", "QCVN pressure vessel safety"),
        r(ASME, "ASME BPVC-VIII-1", "std/norms/asme/bpvc_viii.arcl", "ASME boiler and pressure vessel code"),
    ]),
    e(NormTopic::RobotSafety, NormDomain::Safety, &[
        r(ISO, "ISO 10218-1", "std/norms/iso/robotics.arcl", "ISO industrial robot safety"),
        r(TCVN, "TCVN 13700", "std/norms/tcvn/bridges.arcl", "TCVN industrial robot safety"),
        r(ASME, "ANSI/RIA R15.06", "std/norms/asme/bridges.arcl", "ANSI/RIA industrial robot safety"),
    ]),
    e(NormTopic::MachineSafety, NormDomain::Safety, &[
        r(ISO, "ISO 13849-1", "std/norms/iso/robotics_ext.arcl", "ISO safety-related control parts"),
        r(TCVN, "TCVN 4244", "std/norms/tcvn/cranes_conveyors.arcl", "TCVN lifting equipment safety"),
        r(IEC, "IEC 60204-1", "std/norms/iec/machine_safety.arcl", "IEC electrical machine safety"),
    ]),
    e(NormTopic::Emc, NormDomain::Electrical, &[
        r(TCVN, "QCVN 09:2019", "std/norms/tcvn/qcvn_safety.arcl", "QCVN electromagnetic compatibility"),
        r(IEC, "IEC 61000-4-2", "std/norms/iec/emc.arcl", "IEC electromagnetic compatibility"),
    ]),
    e(NormTopic::InsulationCoordination, NormDomain::Electrical, &[
        r(IEC, "IEC 60664-1", "std/norms/iec/insulation.arcl", "IEC insulation coordination"),
        r(IPC, "IPC-2221B", "std/norms/ipc/clearance.arcl", "IPC PCB conductor spacing"),
    ]),
    e(NormTopic::IpEnclosures, NormDomain::Electrical, &[
        r(IEC, "IEC 60529", "std/norms/iec/enclosure_ip.arcl", "IEC enclosure ingress protection"),
    ]),
    e(NormTopic::VoltageAndPower, NormDomain::Electrical, &[
        r(TCVN, "TCVN 7447-4-41", "std/norms/tcvn/electrical_qcvn.arcl", "TCVN low-voltage installations"),
        r(IEC, "IEC 60038", "std/norms/iec/power_motors.arcl", "IEC standard voltages and motors"),
    ]),
    e(NormTopic::BatteriesAndSensors, NormDomain::Electrical, &[
        r(IEC, "IEC 62133-2", "std/norms/iec/batteries_sensors.arcl", "IEC secondary cells and sensors"),
    ]),
    e(NormTopic::PcbDesignAndDrc, NormDomain::Pcb, &[
        r(IPC, "IPC-7351B", "std/norms/ipc/land_patterns.arcl", "IPC land patterns and PCB design"),
    ]),
    e(NormTopic::TraceAmpacity, NormDomain::Pcb, &[
        r(IPC, "IPC-2152", "std/norms/ipc/trace_ampacity.arcl", "IPC trace current-carrying capacity"),
    ]),
    e(NormTopic::PcbFlex, NormDomain::Pcb, &[
        r(IPC, "IPC-2223", "std/norms/ipc/flex_bend.arcl", "IPC flexible board design"),
    ]),
    e(NormTopic::PcbHighSpeed, NormDomain::Pcb, &[
        r(IPC, "IPC-2141A", "std/norms/ipc/high_speed_thermal.arcl", "IPC controlled impedance and thermal"),
    ]),
    e(NormTopic::PcbAssembly, NormDomain::Pcb, &[
        r(IPC, "IPC-A-610H", "std/norms/ipc/assembly_soldering.arcl", "IPC electronic assembly acceptability"),
    ]),
    e(NormTopic::PcbClearanceAndCreepage, NormDomain::Pcb, &[
        r(IPC, "IPC-2221B:2012", "std/norms/ipc/ipc.arcl", "IPC PCB clearance, creepage, and CTI rules"),
    ]),
];

#[must_use]
pub fn all_entries() -> &'static [CrosswalkEntry] {
    ENTRIES
}

#[must_use]
pub fn equivalents(topic: NormTopic) -> &'static [StandardRef] {
    ENTRIES
        .iter()
        .find(|entry| entry.topic == topic)
        .map_or(&[], |entry| entry.refs)
}

#[must_use]
pub fn resolve(topic: NormTopic, pack: NormPack) -> Option<StandardRef> {
    equivalents(topic)
        .iter()
        .copied()
        .find(|standard| standard.pack == pack)
}

#[must_use]
pub fn resolve_source(topic: NormTopic, pack: NormPack) -> Option<(StandardRef, &'static str)> {
    let standard = resolve(topic, pack)?;
    let source = text(standard.file)?;
    Some((standard, source))
}

#[must_use]
pub fn find_by_code(code: &str) -> Option<(NormTopic, StandardRef)> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return None;
    }
    for entry in ENTRIES {
        if let Some(standard) = entry
            .refs
            .iter()
            .copied()
            .find(|standard| standard.code.eq_ignore_ascii_case(trimmed))
        {
            return Some((entry.topic, standard));
        }
    }
    None
}

#[must_use]
pub fn translate_code(code: &str, target_pack: NormPack) -> Option<StandardRef> {
    let (topic, _) = find_by_code(code)?;
    resolve(topic, target_pack)
}

pub fn topics_in_domain(domain: NormDomain) -> impl Iterator<Item = NormTopic> {
    ENTRIES
        .iter()
        .filter(move |entry| entry.domain == domain)
        .map(|entry| entry.topic)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::norms::{FIRST_CLASS_PACKS, NormPack, all, text};

    use super::{
        ASME, IEC, IPC, ISO, NormDomain, NormTopic, TCVN, all_entries, equivalents, find_by_code,
        resolve, resolve_source, topics_in_domain, translate_code,
    };

    #[test]
    fn every_ref_exists_in_shelf_and_matches_pack_dir() {
        let mut seen_topics = HashSet::new();
        let mut seen_codes = HashSet::new();
        for entry in all_entries() {
            assert!(!entry.refs.is_empty());
            assert!(seen_topics.insert(entry.topic));
            let mut seen_packs = HashSet::new();
            for standard in entry.refs {
                assert!(seen_packs.insert(standard.pack));
                assert!(seen_codes.insert(standard.code.to_ascii_lowercase()));
                assert!(text(standard.file).is_some(), "missing file {}", standard.file);
                let expected_prefix = format!("{}/", standard.pack.dir());
                assert!(
                    standard.file.starts_with(&expected_prefix),
                    "file {} outside {}",
                    standard.file,
                    expected_prefix
                );
                let source = resolve_source(entry.topic, standard.pack);
                assert_eq!(source.map(|(found, _)| found), Some(*standard));
            }
        }
    }

    #[test]
    fn all_first_class_packs_and_domains_are_represented() {
        for pack in FIRST_CLASS_PACKS {
            let present = all_entries()
                .iter()
                .flat_map(|entry| entry.refs.iter())
                .any(|standard| standard.pack == pack);
            assert!(present, "pack {} missing from crosswalk", pack.code());
        }

        let domains = [
            NormDomain::Mechanical,
            NormDomain::Fasteners,
            NormDomain::Drafting,
            NormDomain::PipingPressure,
            NormDomain::Safety,
            NormDomain::Electrical,
            NormDomain::Pcb,
        ];
        let mut total_topics = 0usize;
        for domain in domains {
            let count = topics_in_domain(domain).count();
            assert!(count > 0);
            total_topics += count;
        }
        assert_eq!(total_topics, all_entries().len());
    }

    #[test]
    fn bidirectional_cross_standard_translation_works() {
        let pairs = [
            ("ISO 286-2", TCVN, "TCVN 2244"),
            ("tcvn 2244", ASME, "ASME B4.1"),
            ("  asme b4.1  ", ISO, "ISO 286-2"),
            ("ISO 261", ASME, "ASME B1.1"),
            ("ASME B1.1", ISO, "ISO 261"),
            ("ISO 2491", TCVN, "TCVN 2261"),
            ("TCVN 2261", ASME, "ASME B17.1"),
            ("ASME B17.1", ISO, "ISO 2491"),
            ("ISO 128-20", TCVN, "TCVN 3821"),
            ("TCVN 3821", ASME, "ASME Y14.3"),
            ("ASME Y14.3", ISO, "ISO 128-20"),
            ("ISO 1101", ASME, "ASME Y14.5"),
            ("ASME Y14.5", ISO, "ISO 1101"),
            ("ISO 10218-1", TCVN, "TCVN 13700"),
            ("TCVN 13700", ASME, "ANSI/RIA R15.06"),
            ("IEC 60664-1", IPC, "IPC-2221B"),
            ("ipc-2221b", IEC, "IEC 60664-1"),
            ("IEC 61000-4-2", TCVN, "QCVN 09:2019"),
            ("QCVN 09:2019", IEC, "IEC 61000-4-2"),
        ];
        for (source_code, target_pack, expected_code) in pairs {
            let translated = translate_code(source_code, target_pack);
            assert_eq!(
                translated.map(|standard| standard.code),
                Some(expected_code),
                "failed translating {source_code} to {}",
                target_pack.code()
            );
        }
    }

    #[test]
    fn find_resolve_and_missing_queries_behave_cleanly() {
        let found = find_by_code("  iso 286-2 ");
        assert_eq!(found.map(|(topic, _)| topic), Some(NormTopic::FitsAndTolerances));
        assert_eq!(
            resolve(NormTopic::FitsAndTolerances, TCVN).map(|s| s.code),
            Some("TCVN 2244")
        );
        assert_eq!(equivalents(NormTopic::FitsAndTolerances).len(), 3);
        assert_eq!(find_by_code(""), None);
        assert_eq!(find_by_code("   "), None);
        assert_eq!(find_by_code("UNKNOWN 999"), None);
        assert_eq!(translate_code("UNKNOWN 999", NormPack::Iso), None);
        assert_eq!(resolve(NormTopic::TraceAmpacity, ISO), None);
        assert_eq!(translate_code("IPC-2152", ASME), None);
        assert_eq!(resolve_source(NormTopic::TraceAmpacity, ISO), None);
    }

    #[test]
    fn every_non_package_shelf_file_is_mapped_in_crosswalk() {
        let mapped: HashSet<&str> = all_entries()
            .iter()
            .flat_map(|entry| entry.refs.iter())
            .map(|standard| standard.file)
            .collect();
        for &(path, _) in all() {
            if path.ends_with("/package.arcl") {
                continue;
            }
            assert!(
                mapped.contains(path),
                "norm file missing from crosswalk: {path}"
            );
        }
    }
}
