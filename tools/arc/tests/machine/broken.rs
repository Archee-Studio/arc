use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

const TURBOPUMP: &str = "examples/turbopump";
const HUMANOID: &str = "examples/humanoid";
const DRIVE: &str = "std/templates/drive";

struct Slip {
    name: &'static str,
    machine: &'static str,
    file: &'static str,
    from: &'static str,
    to: &'static str,
    told: &'static [&'static str],
}

const SLIPS: [Slip; 12] = [
    Slip {
        name: "bolt_hole_out_of_the_flange",
        machine: TURBOPUMP,
        file: "parts/shaft.arcl",
        from: "join bolts in flange.end { across = circle / 2,",
        to: "join bolts in flange.end { across = flange_d / 2 - 2 mm,",
        told: &["turbopump.shaft.bolts.bore breaks out of turbopump.shaft"],
    },
    Slip {
        name: "pin_a_millimetre_thin",
        machine: TURBOPUMP,
        file: "turbopump.arcl",
        from: "pins = pin { d = sums.pin_d,",
        to: "pins = pin { d = sums.pin_d - 1 mm,",
        told: &["turbopump.pins", "is loose in turbopump."],
    },
    Slip {
        name: "wheel_half_as_thick_as_its_bolts",
        machine: TURBOPUMP,
        file: "turbopump.arcl",
        from: "screws = bolted { size = sums.bolt, grip = sums.flange_width + sums.wheel_width }",
        to: "screws = bolted { size = sums.bolt, grip = sums.flange_width }",
        told: &["turbopump.screws"],
    },
    Slip {
        name: "bolt_too_short_for_its_nut",
        machine: TURBOPUMP,
        file: "turbopump.arcl",
        from: "screws = bolted { size = sums.bolt, grip = sums.flange_width + sums.wheel_width }\n  join screws in wheel.disc.end { across = sums.circle / 2, count = sums.places, lift = screws.head }",
        to: "screws = bolt { size = sums.bolt, length = 40 mm }\n  lock = nut { size = sums.bolt }\n  join screws in wheel.disc.end { across = sums.circle / 2, count = sums.places, lift = screws.table.head }\n  join lock on shaft.flange.start { across = sums.circle / 2, count = sums.places }",
        told: &["turbopump.lock", "is on no thread"],
    },
    Slip {
        name: "screw_too_short",
        machine: HUMANOID,
        file: "humanoid.arcl",
        from: "near = socket_screw { size = sums.screw, length = hold.length }",
        to: "near = socket_screw { size = sums.screw, length = 10 mm }",
        told: &[
            "humanoid.near",
            "holds in humanoid.shoulder by only 2 mm of thread",
        ],
    },
    Slip {
        name: "ring_tapped_for_another_screw",
        machine: HUMANOID,
        file: "parts/ring.arcl",
        from: "holes = tapped_hole { size = screw,",
        to: "holes = tapped_hole { size = \"M6\",",
        told: &["does not fit the thread of its hole in humanoid."],
    },
    Slip {
        name: "tapped_hole_through_the_ring",
        machine: HUMANOID,
        file: "parts/ring.arcl",
        from: "thread = thread }\n",
        to: "thread = thread, depth = width + 6 mm }\n",
        told: &["this blind hole comes out at the far side"],
    },
    Slip {
        name: "flange_hole_at_the_rim",
        machine: HUMANOID,
        file: "parts/link.arcl",
        from: "join near in shoulder.start { across = circle / 2,",
        to: "join near in shoulder.start { across = flange_d / 2,",
        told: &["humanoid.link.near.bore breaks out of humanoid.link"],
    },
    Slip {
        name: "thin_wall_at_the_rim",
        machine: HUMANOID,
        file: "parts/link.arcl",
        from: "join near in shoulder.start { across = circle / 2,",
        to: "join near in shoulder.start { across = (flange_d - screw_hole) / 2 - 0.05 mm,",
        told: &["only 0.05 mm of wall is left beside this hole"],
    },
    Slip {
        name: "pinion_bored_too_wide",
        machine: DRIVE,
        file: "drive.arcl",
        from: "bore = input.one_bore,",
        to: "bore = input.one_bore + 1 mm,",
        told: &["drive.pinion", "is loose on drive.input.shaft"],
    },
    Slip {
        name: "wheel_bored_too_wide",
        machine: DRIVE,
        file: "drive.arcl",
        from: "bore = output.one_bore,",
        to: "bore = output.one_bore + 0.2 mm,",
        told: &["drive.large", "is loose on drive.output.shaft"],
    },
    Slip {
        name: "shaft_pushed_into_its_seat",
        machine: DRIVE,
        file: "drive.arcl",
        from: "join output.shaft.back on box.base.bore_two { at = output.start }",
        to: "join output.shaft.back on box.base.bore_two { at = output.start + 6 mm }",
        told: &["drive.output", "same place"],
    },
];

fn copied(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let next = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copied(&entry.path(), &next);
        } else {
            fs::copy(entry.path(), next).unwrap();
        }
    }
}

fn placed(name: &str, machine: &str) -> PathBuf {
    let folder = crate::place::own(module_path!()).join(name);
    let _old = fs::remove_dir_all(&folder);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    copied(&root.join(machine), &folder);
    folder
}

fn slipped(slip: &Slip) -> (bool, String) {
    let folder = placed(slip.name, slip.machine);
    let file = folder.join(slip.file);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(slip.from), "{}: no such line", slip.name);
    fs::write(&file, text.replacen(slip.from, slip.to, 1)).unwrap();
    verified(&folder)
}

fn verified(folder: &Path) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["verify", "--full"])
        .arg(folder)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.success(), text)
}

fn noted(slip: &Slip) -> bool {
    slip.name.starts_with("tapped_hole")
}

#[test]
fn one_mistake_in_a_real_machine_is_found_and_named() {
    thread::scope(|scope| {
        for slip in &SLIPS {
            scope.spawn(move || {
                let (pass, text) = slipped(slip);
                assert_eq!(pass, noted(slip), "{}\n{text}", slip.name);
                for told in slip.told {
                    assert!(text.contains(told), "{}: {told}\n{text}", slip.name);
                }
            });
        }
    });
}

#[test]
fn the_same_machines_pass_without_the_mistake() {
    thread::scope(|scope| {
        for machine in [TURBOPUMP, HUMANOID, DRIVE] {
            scope.spawn(move || {
                let (pass, text) = verified(&placed(&machine.replace('/', "_"), machine));
                assert!(pass, "{machine}\n{text}");
                for word in ["is loose", "on no thread", "breaks out", "of wall is left"] {
                    assert!(!text.contains(word), "{machine}: {word}\n{text}");
                }
            });
        }
    });
}

#[test]
fn a_motor_in_front_of_the_drive_is_no_loose_screw() {
    let motor = Slip {
        name: "motor_before_the_input",
        machine: DRIVE,
        file: "drive.arcl",
        from: "  join pinion on input.shaft.one",
        to: "  motor = foot_motor { frame = \"100L\" }\n  join motor.shaft on input.shaft.back_end { at = -70 mm, flip = true }\n  join pinion on input.shaft.one",
        told: &[],
    };
    let (pass, text) = slipped(&motor);
    assert!(pass, "{text}");
    assert!(!text.contains("rests on nothing"), "{text}");
    assert!(!text.contains("on no thread"), "{text}");
}
