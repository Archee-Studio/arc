use std::sync::LazyLock;

use crate::error::DriveError;

pub fn explain_code(code: &str) -> Result<&'static str, DriveError> {
    match code {
        "ARC-L002" => Ok("ARC-L002 UnsettledAssumption\nAn `assumed` origin is acceptable during exploration but blocked under `--strict-release` and `--strict-assumptions`.\nFix: replace `per assumed(\"...\")` with `per given(\"...\")`, `per measured(\"...\")`, or a dated `per` citation, or run `arc check --fix --binding NAME --origin ORIGIN`."),
        "ARC-L003" => Ok("ARC-L003 UndatedNormCitation\nNormative `per` citations must include an explicit edition year (first-class packs: ISO, TCVN, ASME, IEC).\nFix: run `arc check --fix --body ISO --code 286-2 --edition 2010` (or ASME, TCVN, IEC)."),
        "ARC-L004" => Ok("ARC-L004 UnusedPrivateBinding\nA local `let` binding is never referenced in its enclosing scope.\nFix: remove the binding, prefix it with `_`, or use it in a `require` or a port."),
        "ARC-L005" => Ok("ARC-L005 DuplicateConnection\nThe same port pair is connected more than once inside a part.\nFix: keep a single `join a, b` statement."),
        "ARC-L006" => Ok("ARC-L006 UnconstrainedSolveVar\nA field without a value is an unknown, and no `require` names it.\nFix: add the `require` that determines it, or give the field a value."),
        "ARC-L007" => Ok("ARC-L007 EmptyInvariantBlock\nA rule or test has no assertion.\nFix: add at least one `require`."),
        "ARC-L008" => Ok("ARC-L008 MagicFloatApprox\nA floating-point literal has 10+ fractional digits matching `pi` or a small repeating rational (`k/3`, `k/6`, `k/7`, `k/9`).\nFix: replace the literal with `pi` or the exact rational expression (for example `10 / 3` or `2 / 3`)."),
        other => Err(DriveError::Usage(format!("unknown diagnostic code `{other}` (expected ARC-L002..ARC-L008)"))),
    }
}

const START: &str = "\
Arc turns an .arcl file into a drawing, a solid and checks.

Start with a complete part you can copy:
  arc guide part      one part with its drawing, and the inputs of every shape, join and view

Then:
  arc check part.arcl
  arc build part.arcl --release --emit png,pdf,step -o out
  arc test part.arcl

More:
  arc guide syntax    the language: words, rules, unknowns, tests, layers, packages
  arc guide units     quantities, tolerances and fits
  arc guide per       where a number comes from
  arc guide cli       commands, exit codes, agent tools
  arc guide formats   files Arc writes and reads
  arc guide known     what is wrong or incomplete
  arc guide full      the agent skill
";

const LANGUAGE: &str = include_str!("../../../docs/language.md");
const FLANGE: &str = include_str!("../../../examples/flange.arcl");

static PART: LazyLock<String> = LazyLock::new(|| {
    let from = LANGUAGE.find("## Shapes").unwrap_or_default();
    let rules = LANGUAGE.get(from..).unwrap_or(LANGUAGE);
    let rules = rules.split("## Packages").next().unwrap_or(rules);
    format!("{FLANGE}\n{rules}")
});
const CLI: &str = include_str!("../../../docs/cli.md");
const FORMATS: &str = include_str!("../../../docs/formats.md");
const KNOWN: &str = include_str!("../../../docs/known.md");

const SYNTAX: &str = concat!(
    include_str!("../../../docs/language.md"),
    "\n## Formatting\n\n",
    "`arc fmt` writes one entry per line, newline-separated (Option B), without trailing commas.\n",
    "`bore#anchor` names a face or an axis by its TopoId, which survives a change of size.\n",
);

const UNITS: &str = "\
Quantities:   40 mm, 28 MPa, 42 kg/s, 3351 rad/s, 90.19 K, 2450 Nm, 30 deg
Units:        m/s, kg/s, W/m^2, m^(1/2)
Ranges:       38..46 kg/s, 2 mm..=12 mm
Tolerances:   40 mm +- 0.05 mm, 40 mm (+0.05 mm / -0.02 mm)
Fits:         40 mm @ H7, 40 mm @ H7/k6 per \"ISO 286-2:2010#Table-1\"
Own unit:     type SpringRate = 1 N / 1 mm

Types: Length, Area, Angle, Mass, Force, Pressure, Stress, Power, Temp, MassFlow, AngularVelocity,
Ratio, Count, Text, Bool, List<T>.

Every dimension is exact, and the radian counts: torque (Nm) is energy (J) per radian.
  tip speed     0.5 * d * omega / (1 rad)
  shaft shear   16 * t * (1 rad) / (pi * d^3)
Temperatures in degC can be subtracted, not added.
";

const PER: &str = "\
Where a number comes from. `per` follows a value, a rule or a declaration.

  per given(\"customer, rev 4\")            an input from outside
  per measured(\"rig 12\", n: 5)            a measurement
  per assumed(\"until the first test\")     a guess (ARC-L002)
  per \"ISO 286-2:2010#Table-1\"            a clause of a standard, with its year (ARC-L003)

Standards in std/norms: ISO, TCVN, ASME, IEC. Others such as DIN, EN and NASA-STD can be cited too.

`arc check --strict-release` and `arc test --strict-assumptions` refuse guesses and citations without a year.
Add a year:       arc check FILE --fix --body ISO --code 286-2 --edition 2010
Settle a guess:   arc check FILE --fix --binding NAME --origin ORIGIN
";

pub fn guide_topic(topic: Option<&str>) -> Result<&'static str, DriveError> {
    match topic.unwrap_or("list") {
        "list" => Ok(START),
        "part" => Ok(PART.as_str()),
        "syntax" => Ok(SYNTAX),
        "units" => Ok(UNITS),
        "per" => Ok(PER),
        "cli" => Ok(CLI),
        "formats" => Ok(FORMATS),
        "known" => Ok(KNOWN),
        other => Err(DriveError::Usage(format!("unknown guide topic `{other}` (run `arc guide list`)"))),
    }
}
