use std::fs;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use acadrust::entities::{Circle, EntityType};
use acadrust::{CadDocument, DxfWriter, Vector3};

const LIMIT: Duration = Duration::from_secs(30);

fn spot(name: &str) -> String {
    let path = crate::place::own(module_path!()).join(format!("large_{name}"));
    path.to_str().unwrap().to_owned()
}

fn drawing(huge: &str) -> String {
    let mut doc = CadDocument::new();
    let circle =
        |x: f64| EntityType::Circle(Circle::from_center_radius(Vector3::new(x, 0.0, 0.0), 5.0));
    doc.add_entity(circle(0.0)).unwrap();
    let last = doc.add_entity(circle(40.0)).unwrap();
    let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    let text = text.replace("\r\n", "\n");
    let objects = text.find("\nOBJECTS\n").unwrap();
    let end = objects + text[objects..].find("\n  0\nENDSEC\n").unwrap() + 1;
    let keys: String = (1..400)
        .map(|at| format!("331\n{:X}\n  5\n5{at:012X}\n", last.value()))
        .collect();
    let order =
        format!("  0\nSORTENTSTABLE\n  5\n{huge}\n330\n0\n100\nAcDbSortentsTable\n330\n0\n{keys}");
    format!("{}{order}{}", &text[..end], &text[end..])
}

fn change(name: &str, text: &str, act: &str) -> (bool, String, String) {
    let [file, edit, out] = ["dxf", "arql", "out.dxf"].map(|end| spot(&format!("{name}.{end}")));
    fs::write(&file, text).unwrap();
    fs::write(&edit, format!("arc 0.1.0\n\nchange it {{\n  {act}\n}}\n")).unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["render", &file, "--change", &edit, "-o", &out])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while run.try_wait().unwrap().is_none() {
        if start.elapsed() > LIMIT {
            run.kill().unwrap();
            panic!("{name} took longer than {LIMIT:?}");
        }
        sleep(Duration::from_millis(20));
    }
    let done = run.wait_with_output().unwrap();
    let said = String::from_utf8(done.stderr).unwrap();
    let made = fs::read_to_string(&out).unwrap_or_default();
    (done.status.success(), said, made)
}

#[test]
fn sort_keys_and_high_handles_cost_no_time_and_keep_every_other_line() {
    let move_one = "for c in circle\n  where c.x > 30 mm\n  move c { by = [1 mm, 2 mm] }";
    for (name, huge) in [("keys", "9F0"), ("high", "5000000000C07")] {
        let text = drawing(huge);
        let (good, said, made) = change(name, &text, move_one);
        assert!(good, "{said}");
        let (old, new): (Vec<&str>, Vec<&str>) = (text.lines().collect(), made.lines().collect());
        assert_eq!(old.len(), new.len());
        let differ = old.iter().zip(&new).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 2, "{name}");
        let (good, said, made) = change(
            &format!("{name}_add"),
            &text,
            "add circle { at = [80 mm, 0 mm], d = 6 mm }",
        );
        assert!(good, "{said}");
        let next = format!("{:X}", u64::from_str_radix(huge, 16).unwrap() + 1);
        assert!(made.lines().any(|line| line == next), "{name} {next}");
    }
}
