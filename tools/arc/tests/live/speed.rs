use std::time::{Duration, Instant};

use arc_geom::sheet::Decision;
use serde_json::json;

use crate::drawings::{drawing, hex, read, shown};
use crate::host::{Host, batch, person};

const ROUNDS: u64 = 15;

fn middle(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[test]
#[ignore = "a measurement, run by hand"]
fn one_small_batch_on_the_largest_example() {
    for ext in ["dxf", "dwg"] {
        let bytes = drawing("gearbox", ext);
        let doc = read(&bytes, ext);
        let line = shown(&doc)
            .into_iter()
            .find(|own| matches!(own, acadrust::entities::EntityType::Line(_)))
            .map(hex)
            .unwrap();
        let opened = Instant::now();
        let mut host = Host::new(bytes.clone(), ext);
        let opened = opened.elapsed();
        let (mut decided, mut committed, mut alone) = (Vec::new(), Vec::new(), Vec::new());
        for at in 0..ROUNDS {
            let shift = json!([{"id": "m", "author": "user", "kind": "move",
                "handles": [line], "params": {"dx": 1, "dy": 0}}]);
            let sent = batch(&person("p"), &format!("k{at}"), at, shift.clone());
            let start = Instant::now();
            let Decision::Store(record) = host.log.decide(&sent).unwrap() else {
                panic!("nothing was decided");
            };
            decided.push(start.elapsed());
            let start = Instant::now();
            host.log.commit(*record).unwrap();
            committed.push(start.elapsed());
            let start = Instant::now();
            arc::sheet_edit(&bytes, ext, None, &crate::host::ops(shift)).unwrap();
            alone.push(start.elapsed());
        }
        println!(
            "gearbox.{ext}: {} bytes, {} entities, open {opened:?}, decide {:?}, commit {:?}, sheet_edit {:?}",
            bytes.len(),
            doc.entity_count(),
            middle(decided),
            middle(committed),
            middle(alone)
        );
    }
}
