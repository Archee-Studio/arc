#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::collections::BTreeMap;
use std::error::Error;

use arc_compiler::eval::{EvalConfig, EvalError, EvaluatedPart, eval_program};

type Outcome = Result<(), Box<dyn Error>>;

fn build(body: &str) -> Result<EvaluatedPart, EvalError> {
    let text = format!("part Pin() {{ long = 3 mm }}\npart Top(knob: Bool = false) {{\n    body = Pin()\n{body}\n}}\n");
    let files: BTreeMap<&str, String> = BTreeMap::from([("kit/main.arcl", text)]);
    let read = |path: &str| files.get(path).cloned();
    eval_program("kit/main.arcl", "Top", &[], &read, &EvalConfig::default())
}

fn said(body: &str) -> Result<String, Box<dyn Error>> {
    match build(body) {
        Err(error) => Ok(error.to_string()),
        Ok(_) => Err("it built".into()),
    }
}

#[test]
fn a_part_left_out_by_its_condition_has_no_row() -> Outcome {
    let part = build("    top = if knob { Pin() }")?;
    assert!(part.absent.contains(&"top".to_owned()));
    assert!(!part.order.contains(&"top".to_owned()));
    assert!(part.order.contains(&"body".to_owned()));
    Ok(())
}

#[test]
fn a_part_that_is_there_keeps_its_row() -> Outcome {
    let part = build("    top = if !knob { Pin() }")?;
    assert!(part.absent.is_empty());
    assert!(part.order.contains(&"top".to_owned()));
    Ok(())
}

#[test]
fn a_join_that_moves_an_absent_part_is_dropped() -> Outcome {
    let part = build("    top = if knob { Pin() }\n    join top on body.side")?;
    assert!(part.absent.contains(&"top".to_owned()));
    assert!(!part.order.contains(&"top".to_owned()));
    Ok(())
}

#[test]
fn a_join_on_an_absent_part_names_the_condition() -> Outcome {
    let message = said("    top = if knob { Pin() }\n    cap = Pin()\n    join cap on top.side")?;
    assert_eq!(
        message,
        "`top` is absent because `knob` is false; join it only `when knob`, or give `top` an `else`"
    );
    Ok(())
}

#[test]
fn a_join_on_an_absent_part_may_wait_for_the_same_condition() -> Outcome {
    let part = build("    top = if knob { Pin() }\n    cap = Pin()\n    join cap on top.side { when = knob }")?;
    assert!(part.absent.contains(&"top".to_owned()));
    Ok(())
}

#[test]
fn a_rule_that_reads_an_absent_part_gets_a_fix() -> Outcome {
    let message = said("    top = if knob { Pin() }\n    require top.long > 1 mm")?;
    assert_eq!(
        message,
        "`top` is absent because `knob` is false; read `long` of it only `if knob`, or give `top` an `else`"
    );
    Ok(())
}

#[test]
fn a_cut_left_out_has_no_row() -> Outcome {
    let part = build("    hole = cut(if knob { Pin() })")?;
    assert!(part.absent.contains(&"hole".to_owned()));
    assert!(!part.order.contains(&"hole".to_owned()));
    Ok(())
}

#[test]
fn a_list_skips_the_parts_left_out() -> Outcome {
    let part = build("    row = [Pin(), if knob { Pin() }, Pin()]")?;
    let Some(arc_compiler::eval::Value::List(items)) = part.fields.get("row") else {
        return Err("no list".into());
    };
    assert_eq!(items.len(), 2);
    Ok(())
}
