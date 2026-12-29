use std::collections::{BTreeSet, HashMap};

use arc_sys_mem::{Arena, Id, Interner, MemError, SlotKey, SlotMap, SoaScalar, SoaVec3};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn check(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

#[derive(Debug, Clone, PartialEq)]
struct TurbineNode {
    blade_index: u32,
    pressure_pa: f64,
    temperature_k: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct ManifoldValve {
    tag: u32,
    mass_flow_kg_s: f64,
}

#[test]
fn arena_stores_dense_turbopump_nodes_with_typed_ids() -> TestResult {
    let mut nodes: Arena<TurbineNode> = Arena::with_capacity(64);
    let mut valves: Arena<ManifoldValve> = Arena::new();
    let mut ids: BTreeSet<Id<TurbineNode>> = BTreeSet::new();
    let mut by_id: HashMap<Id<TurbineNode>, f64> = HashMap::new();

    for idx in 0_u32..32 {
        let frac = f64::from(idx);
        let pressure_pa = 28_400_000.0 + frac * 125_000.0;
        let id = nodes.alloc(TurbineNode {
            blade_index: idx,
            pressure_pa,
            temperature_k: 90.2 + frac * 0.4,
        })?;
        let _ = ids.insert(id);
        let _ = by_id.insert(id, pressure_pa);
    }

    let valve_id = valves.alloc(ManifoldValve {
        tag: 101,
        mass_flow_kg_s: 42.75,
    })?;
    check(nodes.len() == 32, "expected 32 turbopump nodes")?;
    check(ids.len() == 32, "expected 32 unique ordered ids")?;
    check(valves.len() == 1, "expected 1 manifold valve")?;
    check(
        valve_id.raw() == 0 && valves.get(valve_id).is_some(),
        "expected valve id 0 to resolve",
    )?;

    let first = Id::from_raw(0);
    let Some(mut_node) = nodes.get_mut(first) else {
        return Err("missing node 0".into());
    };
    mut_node.pressure_pa = 29_950_000.0;

    let Some(updated) = nodes.get(first) else {
        return Err("missing updated node 0".into());
    };
    check(
        (updated.pressure_pa - 29_950_000.0).abs() < 1e-6,
        "mutation must persist in dense arena",
    )?;
    check(
        by_id.get(&first).copied() == Some(28_400_000.0),
        "hash map lookup by Id must succeed",
    )?;
    check(
        nodes.get(Id::from_raw(99)).is_none(),
        "out-of-range id must return None",
    )?;
    check(
        nodes.iter().count() == 32,
        "arena iter must yield all 32 dense nodes",
    )?;

    nodes.clear();
    check(nodes.is_empty(), "cleared arena must be empty")
}

#[test]
fn slot_map_enforces_generational_aba_protection() -> TestResult {
    let mut active_nodes: SlotMap<TurbineNode> = SlotMap::with_capacity(8);
    let k0 = active_nodes.insert(TurbineNode {
        blade_index: 1,
        pressure_pa: 19_500_000.0,
        temperature_k: 91.0,
    })?;
    let k1 = active_nodes.insert(TurbineNode {
        blade_index: 2,
        pressure_pa: 20_100_000.0,
        temperature_k: 92.5,
    })?;
    check(active_nodes.len() == 2, "expected 2 live slots")?;
    check(k0.generation() == 1 && k1.generation() == 1, "initial gen must be 1")?;

    let removed = active_nodes.remove(k0);
    check(removed.is_some(), "removing live key must return Some")?;
    check(
        !active_nodes.contains_key(k0),
        "removed key must no longer be live",
    )?;
    check(
        active_nodes.remove(k0).is_none(),
        "double remove of stale key must return None",
    )?;

    let k2 = active_nodes.insert(TurbineNode {
        blade_index: 3,
        pressure_pa: 31_000_000.0,
        temperature_k: 98.4,
    })?;
    check(k2.index() == k0.index(), "vacant slot must be reused")?;
    check(
        k2.generation() == k0.generation() + 1,
        "reused slot must bump generation",
    )?;
    check(
        active_nodes.slot_count() == 2,
        "slot count must remain compact at 2",
    )?;
    check(active_nodes.get(k0).is_none(), "stale ABA key must miss")?;
    check(
        active_nodes.get(SlotKey::from_parts(0, 0)).is_none(),
        "zero-generation key must never match live slot",
    )?;
    check(
        active_nodes.get(k2).map(|n| n.blade_index) == Some(3),
        "new generation key must resolve replacement blade",
    )?;

    active_nodes.clear();
    check(active_nodes.is_empty(), "clear must empty live slots")?;
    check(
        !active_nodes.contains_key(k1) && !active_nodes.contains_key(k2),
        "clear must invalidate every prior generation key",
    )?;
    let k3 = active_nodes.insert(TurbineNode {
        blade_index: 4,
        pressure_pa: 33_200_000.0,
        temperature_k: 101.2,
    })?;
    check(
        active_nodes.get(k2).is_none() && active_nodes.get(k3).is_some(),
        "post-clear reuse must still block prior keys",
    )
}

#[test]
fn interner_deduplicates_in_single_flat_buffer_with_growth() -> TestResult {
    let mut interner = Interner::with_capacity(4, 32);
    let mut names = vec![
        "lox_impeller_hub",
        "inconel_718_volute",
        "pintle_injector_sleeve",
        "cryo_ball_bearing_race",
        "main_shaft_labyrinth_seal",
    ];
    for idx in 0_u32..48 {
        let label = format!("flange_bolt_m8_{idx}");
        let sym_a = interner.intern(&label)?;
        let sym_b = interner.intern(&label)?;
        check(sym_a == sym_b, "duplicate dynamic intern must return same Sym")?;
        check(
            interner.resolve(sym_a) == Some(label.as_str()),
            "resolved string must match interned text",
        )?;
    }

    let mut expected_syms = Vec::new();
    for name in &names {
        expected_syms.push(interner.intern(name)?);
    }
    names.reverse();
    for name in &names {
        let sym = interner.intern(name)?;
        check(
            expected_syms.contains(&sym),
            "reverse-order re-intern must deduplicate",
        )?;
    }

    let Some(first_sym) = expected_syms.first().copied() else {
        return Err("missing expected symbol".into());
    };
    check(
        interner.len() == 53,
        "expected 53 unique aerospace part symbols",
    )?;
    check(
        interner.as_flat_str().len() == interner.byte_len(),
        "flat buffer length must match byte_len",
    )?;
    check(
        interner.resolve_checked(first_sym)? == "lox_impeller_hub",
        "resolve_checked must return exact flat-buffer slice",
    )?;
    check(
        interner.resolve_checked(arc_sys_mem::Sym::from_raw(9999))
            == Err(MemError::InvalidSym { raw: 9999 }),
        "invalid sym must report InvalidSym error",
    )?;

    let utf8_sym = interner.intern("ΔP_turbopump_28MPa")?;
    check(
        interner.resolve(utf8_sym) == Some("ΔP_turbopump_28MPa"),
        "utf-8 multi-byte engineering symbol must round-trip cleanly",
    )
}

#[test]
fn soa_buffers_store_turbopump_mesh_and_reject_mismatched_lengths() -> TestResult {
    let mut vertices = SoaVec3::with_capacity(128);
    let mut nodal_temps = SoaScalar::with_capacity(128);

    for i in 0_u32..128 {
        let theta = f64::from(i) * (std::f64::consts::TAU / 128.0);
        let radius = 0.085;
        let z = f64::from(i % 16) * 0.004;
        vertices.push(radius * theta.cos(), radius * theta.sin(), z);
        nodal_temps.push(90.15 + f64::from(i) * 0.12);
    }

    check(vertices.len() == 128, "expected 128 mesh vertices")?;
    check(nodal_temps.len() == 128, "expected 128 scalar temps")?;
    vertices.set(0, [0.090, 0.0, 0.002])?;
    nodal_temps.set(0, 91.5)?;

    check(
        vertices.get(0) == Some([0.090, 0.0, 0.002]),
        "set vertex must round-trip",
    )?;
    check(
        nodal_temps.get(0) == Some(91.5),
        "set scalar must round-trip",
    )?;
    check(
        vertices.parts().0.len() == 128 && vertices.parts().1.len() == 128,
        "parts slices must share lockstep length",
    )?;

    let mismatch = SoaVec3::from_slices(&[1.0, 2.0], &[3.0], &[4.0, 5.0]);
    check(
        mismatch
            == Err(MemError::SoaLengthMismatch {
                expected: 2,
                found: 1,
            }),
        "mismatched SoA slices must be rejected",
    )
}
