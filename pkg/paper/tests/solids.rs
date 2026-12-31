use std::collections::BTreeMap;
use std::fs;

use arc_cad::mcad::emit_step_solids;
use arc_kernel::mesh::Skin;
use arc_paper::model;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/kits/gearbox/");

fn open_edges(skin: &Skin) -> usize {
    let mut seen: BTreeMap<(usize, usize), i32> = BTreeMap::new();
    for [a, b, c] in &skin.faces {
        for (from, to) in [(*a, *b), (*b, *c), (*c, *a)] {
            let (key, turn) = if from < to { ((from, to), 1) } else { ((to, from), -1) };
            *seen.entry(key).or_default() += turn;
        }
    }
    seen.values().filter(|turns| **turns != 0).count()
}

#[test]
fn every_part_of_the_gearbox_is_closed_and_exports() -> Result<(), String> {
    let read = |file: &str| fs::read_to_string(format!("{KIT}{file}")).ok();
    let skins = model("golden.arcl", &read)
        .and_then(|model| model.skins())
        .map_err(|err| err.to_string())?;
    let open: Vec<&str> = skins
        .iter()
        .filter(|(_, skin)| open_edges(skin) > 0)
        .map(|(path, _)| path.as_str())
        .collect();
    let step = emit_step_solids("golden", &skins).map_err(|err| err.to_string())?;
    let text = String::from_utf8_lossy(&step);
    let solids = text.matches("=MANIFOLD_SOLID_BREP(").count()
        + text.matches("=BREP_WITH_VOIDS(").count()
        + text.matches("=TESSELLATED_SOLID(").count();
    let occurrences = text.matches("=NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count();
    let covered = if skins.len() > 1 { occurrences == skins.len() && solids > 0 } else { solids >= skins.len() };
    if open.is_empty() && covered {
        Ok(())
    } else {
        Err(format!(
            "open: {open:?}; {solids} solids, {occurrences} occurrences for {} parts",
            skins.len()
        ))
    }
}
