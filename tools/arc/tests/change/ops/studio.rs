use acadrust::entities::EntityType;
use acadrust::{CadDocument, DxfReader, Vector3};
use serde_json::{Value, json};

use super::suite::{SUITE, fixture, num, nums, real_op};

fn measure(want: &Value, kind: &str) -> f64 {
    if let Some(known) = want.get("m") {
        return num(known);
    }
    let p = nums(&want["p"]);
    let at = nums(&want["at"]);
    let (dx, dy) = (p[2] - p[0], p[3] - p[1]);
    match kind {
        "radius" => dx.hypot(dy),
        "diameter" => 2.0 * dx.hypot(dy),
        "aligned" => dx.hypot(dy),
        _ => {
            let (mx, my) = (f64::midpoint(p[0], p[2]), f64::midpoint(p[1], p[3]));
            if (at[1] - my).abs() >= (at[0] - mx).abs() {
                dx.abs()
            } else {
                dy.abs()
            }
        }
    }
}

fn strokes(doc: &CadDocument, block: &str) -> Vec<(String, Vec<f64>)> {
    let handles = &doc.block_records.get(block).unwrap().entity_handles;
    handles
        .iter()
        .filter_map(|handle| match doc.get_entity(*handle)? {
            EntityType::Line(own) => Some((
                "L".to_owned(),
                vec![own.start.x, own.start.y, own.end.x, own.end.y],
            )),
            EntityType::Arc(own) => {
                let start = own.start_angle.to_degrees().rem_euclid(360.0);
                let sweep = (own.end_angle - own.start_angle).to_degrees();
                Some((
                    "A".to_owned(),
                    vec![
                        own.center.x,
                        own.center.y,
                        own.radius,
                        start,
                        sweep.rem_euclid(360.0),
                    ],
                ))
            }
            EntityType::Text(own) => {
                let at = own.alignment_point.unwrap_or(own.insertion_point);
                Some((
                    own.value.clone(),
                    vec![at.x, at.y, own.height, own.rotation.to_degrees()],
                ))
            }
            _ => None,
        })
        .collect()
}

fn pictured(doc: &CadDocument, block: &str, wanted: &Value) -> Result<(), String> {
    let held = strokes(doc, block);
    let wanted = wanted.as_array().unwrap();
    if held.len() != wanted.len() {
        return Err(format!("{} strokes, not {}", held.len(), wanted.len()));
    }
    for own in wanted {
        let (name, at) = (own[0].as_str().unwrap(), nums(&own[1]));
        let near = |got: &[f64]| got.iter().zip(&at).all(|(a, b)| (a - b).abs() <= 1e-6);
        if !held.iter().any(|(own, got)| own == name && near(got)) {
            return Err(format!("no stroke {own} among {held:?}"));
        }
    }
    Ok(())
}

fn sized_right(
    doc: &CadDocument,
    real: &str,
    want: &Value,
    kind: &str,
    got: &Value,
) -> Result<(), String> {
    let handle = acadrust::Handle::new(u64::from_str_radix(real, 16).unwrap());
    let Some(EntityType::Dimension(size)) = doc.get_entity(handle) else {
        return Err(format!("{real} is not a dimension"));
    };
    let p = nums(&want["p"]);
    let point = |at: Vector3, x: f64, y: f64| (at.x - x).abs() <= 1e-6 && (at.y - y).abs() <= 1e-6;
    let placed = match size.as_ref() {
        acadrust::entities::Dimension::Linear(own) => {
            point(own.first_point, p[0], p[1]) && point(own.second_point, p[2], p[3])
        }
        acadrust::entities::Dimension::Aligned(own) => {
            point(own.first_point, p[0], p[1]) && point(own.second_point, p[2], p[3])
        }
        acadrust::entities::Dimension::Radius(own) => {
            point(own.angle_vertex, p[0], p[1]) && point(own.definition_point, p[2], p[3])
        }
        acadrust::entities::Dimension::Angular3Pt(own) => {
            point(own.angle_vertex, p[0], p[1])
                && point(own.first_point, p[2], p[3])
                && point(own.second_point, p[4], p[5])
        }
        acadrust::entities::Dimension::Diameter(own) => point(own.angle_vertex, p[2], p[3]),
        _ => false,
    };
    if !placed {
        return Err(format!("{real} is measured between other points"));
    }
    let value = measure(want, kind);
    if (size.base().actual_measurement - value).abs() > 1e-6 {
        return Err(format!(
            "{real} measures {}, not {value}",
            size.base().actual_measurement
        ));
    }
    let block = &size.base().block_name;
    if let Some(wanted) = want.get("pic") {
        pictured(doc, block, wanted)?;
    }
    let words = doc
        .block_records
        .get(block)
        .into_iter()
        .flat_map(|record| record.entity_handles.iter())
        .filter_map(|handle| match doc.get_entity(*handle) {
            Some(EntityType::Text(text)) => Some(text.value.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let shown = if kind == "angular" {
        value.to_degrees()
    } else {
        value
    };
    let shown = format!("{shown:.2}");
    let shown = shown
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",");
    if !words
        .iter()
        .any(|word| word.trim_end_matches('°').ends_with(&shown))
    {
        return Err(format!("{real} shows {words:?}, not {shown}"));
    }
    if got["t"] != json!("D") {
        return Err(format!("{real} is drawn as {}", got["t"]));
    }
    Ok(())
}

pub(super) fn close(want: &Value, got: Option<&Value>, tolerance: f64) -> bool {
    match (want, got) {
        (Value::Number(want), Some(got)) => got
            .as_f64()
            .is_some_and(|got| (got - want.as_f64().unwrap()).abs() <= tolerance),
        (Value::Array(want), Some(Value::Array(got))) => {
            want.len() == got.len()
                && want
                    .iter()
                    .zip(got)
                    .all(|(want, got)| close(want, Some(got), tolerance))
        }
        (Value::Bool(true), Some(got)) => got == &json!(true),
        (want, got) => got == Some(want),
    }
}

pub(super) fn scene_of(bytes: &[u8]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("edited.dxf");
    std::fs::write(&path, bytes).unwrap();
    let sheet = arc_drawing::scene(&path, None).unwrap().unwrap();
    serde_json::to_value(&sheet).unwrap()
}

fn parted(scene: &Value, got: &Value, wanted: &Value, tolerance: f64) -> Result<(), String> {
    let blocks = scene["b"].as_array().unwrap();
    let block = blocks
        .iter()
        .find(|block| block["n"] == got["bk"])
        .ok_or("has no picture")?;
    let held: Value = block["e"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| json!([item["t"], item["p"]]))
        .collect();
    if close(wanted, Some(&held), tolerance) {
        Ok(())
    } else {
        Err(format!("is drawn as {held}, not {wanted}"))
    }
}

fn layer_names(case: &Value, names: &[String]) -> Vec<String> {
    let params = &case["op"]["params"];
    names
        .iter()
        .map(|name| {
            if case["op"]["kind"] == "layer"
                && params["action"] == "rename"
                && params["name"].as_str() == Some(name)
            {
                params["new_name"].as_str().unwrap().to_owned()
            } else {
                name.clone()
            }
        })
        .collect()
}

fn checked(case: &Value, tolerance: f64) -> Result<(), String> {
    let name = case["name"].as_str().unwrap();
    let (bytes, handles, names) = fixture(case);
    let op = real_op(case, &handles);
    let edited =
        arc::sheet_edit(&bytes, "dxf", None, &[op]).map_err(|err| format!("{name}: {err}"))?;
    if !edited.dropped.is_empty() || edited.applied != 1 {
        return Err(format!("{name}: {:?}", edited.dropped));
    }
    let still = name.contains("changes nothing");
    if (edited.bytes == bytes) != still {
        return Err(format!(
            "{name}: the drawing changed {}",
            if still { "" } else { "not" }
        ));
    }
    let doc = DxfReader::from_reader(std::io::Cursor::new(edited.bytes.clone()))
        .and_then(DxfReader::read)
        .unwrap();
    let drawn = doc.entities().next().is_some();
    let scene = if drawn {
        scene_of(&edited.bytes)
    } else {
        json!({"l": [], "e": []})
    };
    let layers = scene["l"].as_array().unwrap();
    let items: Vec<&Value> = ["e", "m"]
        .iter()
        .filter_map(|key| scene.get(*key).and_then(Value::as_array))
        .flatten()
        .collect();
    let after = layer_names(case, &names);
    for want in case["expect"].as_array().unwrap() {
        if let Some(layer) = want.get("layer") {
            let own = doc
                .layers
                .get(layer.as_str().unwrap())
                .ok_or_else(|| format!("{name}: no layer {layer}"))?;
            let got = json!({
                "c": own.color.index().map_or(7, i64::from),
                "lt": own.line_type,
                "lw": own.line_weight.value(),
                "k": own.flags.locked,
                "f": own.flags.frozen,
            });
            for key in ["c", "lt", "lw", "k", "f"] {
                let wanted = want.get(key).cloned().unwrap_or(Value::Null);
                let held = got.get(key).cloned().unwrap_or(Value::Null);
                if wanted != held && !(wanted.is_null() && held == json!(false)) {
                    return Err(format!("{name}: layer {key} {held} is not {wanted}"));
                }
            }
            continue;
        }
        if let Some(current) = want.get("clayer") {
            if doc.header.current_layer_name != current.as_str().unwrap() {
                return Err(format!(
                    "{name}: current layer {}",
                    doc.header.current_layer_name
                ));
            }
            continue;
        }
        let label = want["h"].as_str().unwrap();
        let real = edited
            .handle_map
            .get(label)
            .or_else(|| handles.get(label))
            .ok_or_else(|| format!("{name}: {label} has no handle"))?;
        let got = items.iter().find(|item| item["h"] == json!(real)).copied();
        if want.get("deleted") == Some(&json!(true)) {
            if got.is_some() {
                return Err(format!("{name}: {label} is still drawn"));
            }
            continue;
        }
        let got = got.ok_or_else(|| format!("{name}: {label} ({real}) is not drawn"))?;
        let size = want["t"] == json!("D") && want.get("parts").is_none();
        if size {
            let kind = case["op"]["params"]["items"][0]["dm"].as_str().unwrap();
            sized_right(&doc, real, want, kind, got).map_err(|err| format!("{name}: {err}"))?;
        }
        for (key, wanted) in want.as_object().unwrap() {
            match key.as_str() {
                "h" | "pic" => {}
                "parts" => parted(&scene, got, wanted, tolerance)
                    .map_err(|err| format!("{name}: {label} {err}"))?,
                "p" | "at" | "t" | "m" if size => {}
                "l" => {
                    let index = usize::try_from(wanted.as_u64().unwrap()).unwrap();
                    let held = usize::try_from(got["l"].as_u64().unwrap()).unwrap();
                    if layers[held]["n"] != json!(after[index]) {
                        return Err(format!("{name}: {label} sits on {}", layers[held]["n"]));
                    }
                }
                _ if !close(wanted, got.get(key), tolerance) => {
                    return Err(format!(
                        "{name}: {label} {key} is {:?}, not {wanted}",
                        got.get(key)
                    ));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

#[test]
fn every_studio_action_lands_in_the_drawing_as_the_studio_shows_it() {
    let suite: Value = serde_json::from_str(SUITE).unwrap();
    let tolerance = num(&suite["tolerance"]);
    let cases = suite["cases"].as_array().unwrap();
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|case| checked(case, tolerance).err())
        .collect();
    assert_eq!(cases.len(), 61);
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}
