use serde_json::{Value, json};

use super::studio::{close, scene_of};
use super::suite::{SUITE, fixture, num, real_op};

fn turned(want: &Value, got: Option<&Value>, tolerance: f64) -> bool {
    let flat = |own: &Value| match own {
        Value::Array(all) => all.iter().filter_map(Value::as_f64).collect::<Vec<_>>(),
        own => own.as_f64().into_iter().collect(),
    };
    let held = got.map_or_else(|| vec![0.0], flat);
    flat(want).iter().zip(&held).all(|(a, b)| {
        let gap = (a - b).rem_euclid(360.0);
        gap <= tolerance || 360.0 - gap <= tolerance
    })
}

fn run(case: &Value, tolerance: f64) -> Result<(), String> {
    let name = case["name"].as_str().unwrap();
    let (bytes, handles, names) = fixture(case);
    let ops: Vec<_> = case["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| real_op(&json!({ "op": op }), &handles))
        .collect();
    let edited =
        arc::sheet_edit(&bytes, "dxf", None, &ops).map_err(|err| format!("{name}: {err}"))?;
    if !edited.dropped.is_empty() || usize::try_from(edited.applied) != Ok(ops.len()) {
        return Err(format!("{name}: {:?}", edited.dropped));
    }
    let scene = scene_of(&edited.bytes);
    let items = scene["e"].as_array().unwrap();
    let expected = case["expect"].as_array().unwrap();
    if items.len() != expected.len() {
        return Err(format!("{name}: {} are drawn", items.len()));
    }
    for want in expected {
        let label = want["h"].as_str().unwrap();
        let real = edited
            .handle_map
            .get(label)
            .or_else(|| handles.get(label))
            .ok_or_else(|| format!("{name}: {label} has no handle"))?;
        let got = items
            .iter()
            .find(|item| item["h"] == json!(real))
            .ok_or_else(|| format!("{name}: {label} is not drawn"))?;
        for (key, wanted) in want.as_object().unwrap() {
            let right = match key.as_str() {
                "h" => true,
                "l" => {
                    let index = |own: &Value| usize::try_from(own.as_u64().unwrap()).unwrap();
                    scene["l"][index(&got["l"])]["n"] == json!(names[index(wanted)])
                }
                "a" | "ro" => turned(wanted, got.get(key), tolerance),
                _ => close(wanted, got.get(key), tolerance),
            };
            if !right {
                return Err(format!(
                    "{name}: {label} {key} is {:?}, not {wanted}",
                    got.get(key)
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn every_studio_batch_lands_as_one_edit() {
    let suite: Value = serde_json::from_str(SUITE).unwrap();
    let tolerance = num(&suite["tolerance"]);
    let batches = suite["batches"].as_array().unwrap();
    let wrong: Vec<String> = batches
        .iter()
        .filter_map(|case| run(case, tolerance).err())
        .collect();
    assert!(batches.len() >= 3);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
