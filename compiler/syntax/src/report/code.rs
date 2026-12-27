use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticCode {
    pub code: &'static str,
    pub category: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub example: &'static str,
    pub fix: &'static str,
}

pub const CODES: &[DiagnosticCode] = &[
    DiagnosticCode {
        code: "E0101",
        category: "syntax",
        title: "unexpected token",
        summary: "The parser encountered a token that cannot appear at this position.",
        example: "part p { x = + }",
        fix: "Remove or replace the unexpected token to match Arc syntax.",
    },
    DiagnosticCode {
        code: "E0102",
        category: "syntax",
        title: "missing delimiter or token",
        summary: "An expected token such as `}`, `)`, `,`, or `=` was missing.",
        example: "part p { x = (1 + 2 }",
        fix: "Insert the missing delimiter or token named in the message.",
    },
    DiagnosticCode {
        code: "E0103",
        category: "syntax",
        title: "invalid header or version",
        summary: "The file header is missing or declares an unsupported Arc version.",
        example: "part p { }",
        fix: "Start the file with `arc 0.1.0` or another supported version header.",
    },
    DiagnosticCode {
        code: "E0104",
        category: "syntax",
        title: "malformed literal or expression",
        summary: "A number, text literal, or expression could not be parsed cleanly.",
        example: "x = \"unterminated",
        fix: "Close quotes, fix numeric formatting, or simplify the expression.",
    },
    DiagnosticCode {
        code: "E0105",
        category: "syntax",
        title: "duplicate declaration",
        summary: "A name, key, or parameter was declared more than once in the same scope.",
        example: "part p { in d = 1 mm\n  let d = 2 mm }",
        fix: "Keep a single declaration for each name in the part or record.",
    },
    DiagnosticCode {
        code: "E0106",
        category: "syntax",
        title: "import or file error",
        summary: "An imported module or source file could not be found or loaded.",
        example: "use missing/part",
        fix: "Check the file path and module name, or remove the unused import.",
    },
    DiagnosticCode {
        code: "E0201",
        category: "units",
        title: "incompatible units",
        summary: "An operation combined quantities whose physical dimensions do not match.",
        example: "x = 10 mm + 5 kg",
        fix: "Convert or adjust operands so both sides share the same physical dimension.",
    },
    DiagnosticCode {
        code: "E0202",
        category: "units",
        title: "unknown unit",
        summary: "A unit suffix is not recognized by the Arc unit system.",
        example: "x = 12 widget",
        fix: "Use a standard unit name such as `mm`, `m`, `N`, `Nm`, `kg`, `deg`, or `rpm`.",
    },
    DiagnosticCode {
        code: "E0203",
        category: "units",
        title: "invalid unit conversion",
        summary: "A requested unit conversion cannot be applied to this value or dimension.",
        example: "x = (10 mm) as deg",
        fix: "Convert only between units with matching physical dimensions.",
    },
    DiagnosticCode {
        code: "E0204",
        category: "units",
        title: "division by zero or invalid math",
        summary: "An arithmetic expression divided by zero or produced a non-finite value.",
        example: "x = 10 mm / 0",
        fix: "Guard the divisor or adjust inputs so the expression stays finite.",
    },
    DiagnosticCode {
        code: "E0301",
        category: "names",
        title: "unknown name",
        summary: "An identifier or field path could not be resolved in the current scope.",
        example: "part p { y = missing_x }",
        fix: "Define the name in this part or fix the spelling to match an existing field.",
    },
    DiagnosticCode {
        code: "E0302",
        category: "names",
        title: "missing required input or field",
        summary: "A part, solid, or record requires a field that was not supplied.",
        example: "c = cylinder { d = 10 mm }",
        fix: "Provide the missing input or field with a value of the expected kind.",
    },
    DiagnosticCode {
        code: "E0303",
        category: "types",
        title: "type or value mismatch",
        summary: "A value did not have the expected type, kind, or allowed range.",
        example: "c = cylinder { d = \"ten\", length = 5 mm }",
        fix: "Supply a value matching the expected type or unit kind.",
    },
    DiagnosticCode {
        code: "E0304",
        category: "names",
        title: "circular dependency",
        summary: "A chain of definitions depends on itself and cannot be evaluated.",
        example: "part p { a = b\n  b = a }",
        fix: "Break the cycle by giving at least one binding an independent value.",
    },
    DiagnosticCode {
        code: "E0305",
        category: "types",
        title: "invalid call or argument count",
        summary: "A function call received the wrong number or kind of arguments.",
        example: "x = min()",
        fix: "Pass the arguments required by the function signature.",
    },
    DiagnosticCode {
        code: "E0306",
        category: "names",
        title: "unknown record field",
        summary: "A record or part instance does not contain the referenced field.",
        example: "x = item.unknown_field",
        fix: "Use one of the fields declared on that record or part.",
    },
    DiagnosticCode {
        code: "E0307",
        category: "types",
        title: "sealed variable cannot be changed",
        summary: "A binding declared with `seal` is immutable and rejects overrides and optimizer swaps.",
        example: "part p { seal a_w = 315 mm }\npart top { x = p { a_w = 320 mm } }",
        fix: "Remove the override or swap, or change `seal` to `in` if the parameter should vary.",
    },
    DiagnosticCode {
        code: "E0401",
        category: "geometry",
        title: "join or placement error",
        summary: "A join statement could not place, host, or align the referenced parts.",
        example: "join a on b.missing_face",
        fix: "Reference an existing face and provide unambiguous placement constraints.",
    },
    DiagnosticCode {
        code: "E0402",
        category: "geometry",
        title: "solid build error",
        summary: "A solid primitive or boolean operation failed to construct valid geometry.",
        example: "c = cylinder { d = -1 mm, length = 5 mm }",
        fix: "Ensure all geometric dimensions are positive and profiles are valid.",
    },
    DiagnosticCode {
        code: "E0403",
        category: "geometry",
        title: "clash or interference",
        summary: "Two solid bodies occupy the same space without an allowed overlap.",
        example: "join a on b.top { sunk = true }",
        fix: "Adjust positions or sizes so parts clear each other, or mark intentional overlaps.",
    },
    DiagnosticCode {
        code: "E0404",
        category: "geometry",
        title: "cut misses target",
        summary: "A cutting body does not intersect any solid material.",
        example: "join hole in plate.top { depth = 0 mm }",
        fix: "Move or deepen the cut so it enters the target solid face.",
    },
    DiagnosticCode {
        code: "E0405",
        category: "geometry",
        title: "assembly cannot be put together",
        summary: "No unobstructed path exists to install or remove a part in the assembly.",
        example: "trapped ring between two fixed shoulders",
        fix: "Widen the access opening, shift the stopping shoulder, or mark flexible parts.",
    },
    DiagnosticCode {
        code: "E0501",
        category: "checks",
        title: "check failed",
        summary: "A design `check` expression evaluated to false.",
        example: "check clearance > 1 mm",
        fix: "Adjust the design inputs or revise the check limit with a clear rationale.",
    },
    DiagnosticCode {
        code: "E0502",
        category: "checks",
        title: "check must be boolean",
        summary: "A `check` expression produced a non-boolean value.",
        example: "check d",
        fix: "Write a comparison or boolean expression such as `d > 10 mm`.",
    },
    DiagnosticCode {
        code: "E0503",
        category: "checks",
        title: "rule failed",
        summary: "A `.arql` specification rule evaluated to false or matched nothing.",
        example: "rule r { for c in cylinder check c.d > 0 mm }",
        fix: "Satisfy the rule constraint or update the rule selector.",
    },
    DiagnosticCode {
        code: "E0504",
        category: "checks",
        title: "formal proof failed",
        summary: "A formal proof found a counterexample or refuted a check bound.",
        example: "tolerance corner violates check limit",
        fix: "Tighten tolerances or adjust the design margin so all corners hold.",
    },
    DiagnosticCode {
        code: "E0505",
        category: "checks",
        title: "incomplete verification",
        summary: "Strict verification rejected unchecked items or missing tests.",
        example: "ARC1001 incomplete verification (1 unchecked)",
        fix: "Add checks or rules and resolve all unchecked items, or omit `--strict`.",
    },
    DiagnosticCode {
        code: "W0101",
        category: "lint",
        title: "untranslated check message",
        summary: "A check message has no translation in the sheet's language.",
        example: "check a > 0, \"raw prose\"",
        fix: "Translate the message, use a structured snake_case label, or pass `--no-i18n-warn`.",
    },
    DiagnosticCode {
        code: "W0102",
        category: "lint",
        title: "dead or tautological check",
        summary: "A check is always true regardless of design inputs.",
        example: "check x == x",
        fix: "Compare a design variable or computed value against a distinct limit.",
    },
    DiagnosticCode {
        code: "W0103",
        category: "lint",
        title: "unused input parameter",
        summary: "An input parameter is declared on a part but never referenced.",
        example: "part p { in unused = 1 mm }",
        fix: "Use the input in a binding, join, or check, or prefix it with `_` / remove it.",
    },
    DiagnosticCode {
        code: "W0104",
        category: "lint",
        title: "skipped checks",
        summary: "Checks in a part were skipped because it was never instantiated or has count 0.",
        example: "join child on host.top { count = 0 }",
        fix: "Ensure the part is instantiated with `count >= 1` so its checks run.",
    },
    DiagnosticCode {
        code: "W0105",
        category: "lint",
        title: "deprecated field or syntax",
        summary: "A deprecated field or hint was used and should be migrated.",
        example: "cad = { oil = ... }",
        fix: "Run `arc verify FILE --fix` or update to the current field name.",
    },
    DiagnosticCode {
        code: "W0106",
        category: "lint",
        title: "request read as a result",
        summary: "A value asked of a part is read back where the part chose another.",
        example: "shaft = shaft_plan { end_d = 30 mm, ... }  bore = shaft.end_d",
        fix: "Read the chosen value, here `shaft.sized.end_d`.",
    },
    DiagnosticCode {
        code: "ARC1001",
        category: "verify",
        title: "verification left items unchecked",
        summary: "`--strict` saw items that Arc did not check, listed under `not checked`.",
        example: "arc verify part.arcl --strict",
        fix: "Close each line of `not checked`, or leave out `--strict` on purpose.",
    },
    DiagnosticCode {
        code: "ARC1002",
        category: "migration",
        title: "unknown or old key in a model block",
        summary: "A key in `cad`, `cae`, `cfd`, `dfm`, `cam` or `mesh` is unknown, or an old field such as `cad.oil` is used under `--deny-deprecated`.",
        example: "cad = { oil = true }",
        fix: "Run `arc verify FILE --fix`, or write the current key: `cad.medium = [{ kind = \"oil\", ... }]`.",
    },
    DiagnosticCode {
        code: "ARC1003",
        category: "migration",
        title: "duplicate model block or key",
        summary: "A part holds two `cad` blocks, a key twice, an old and a new key together, or a key with no safe rewrite.",
        example: "cad = { ... }  cad = { ... }",
        fix: "Keep one `cad = { ... }` per part, each key once.",
    },
    DiagnosticCode {
        code: "ARC1004",
        category: "migration",
        title: "migration changed the model",
        summary: "A migration changed the model or the drawing, or did not settle after repeated runs.",
        example: "arc migrate part.arcl",
        fix: "Undo the migration and upgrade by hand.",
    },
    DiagnosticCode {
        code: "ARC1005",
        category: "migration",
        title: "file changed during migration",
        summary: "A file changed while a migration ran, or the file is a symbolic link.",
        example: "arc migrate link.arcl",
        fix: "Stop other writers and use a regular file.",
    },
    DiagnosticCode {
        code: "ARC1006",
        category: "language",
        title: "language entry is missing or incompatible",
        summary: "`arc language` found metadata that is missing or does not fit the release it is compared with.",
        example: "arc language --json",
        fix: "Regenerate that entry.",
    },
    DiagnosticCode {
        code: "ARC1007",
        category: "syntax",
        title: "no version header or no upgrade path",
        summary: "The file has no `arc X.Y.Z` header, or no upgrade path leads from its version to this one.",
        example: "part p { }",
        fix: "Make line 1 `arc 0.1.0`, or the version the file was written for.",
    },
];

#[must_use]
pub fn lookup_code(code: &str) -> Option<&'static DiagnosticCode> {
    let trimmed = code.trim();
    CODES
        .iter()
        .find(|entry| entry.code.eq_ignore_ascii_case(trimmed))
}

const CLASSIFY_RULES: &[(&[&str], &str)] = &[
    (&["goes round in a circle", "cycle"], "E0304"),
    (&["is sealed", "sealed variable"], "E0307"),
    (&["a check needs true or false", "check must be"], "E0502"),
    (&["arc1001", "incomplete verification"], "E0505"),
    (&["formal proof refuted", "counterexample"], "E0504"),
    (&["rule matched nothing", "rule failed"], "E0503"),
    (&["unknown unit", "no unit"], "E0202"),
    (
        &["divide by zero", "division by zero", "not finite"],
        "E0204",
    ),
    (&["given twice", "already defined", "duplicate"], "E0105"),
    (
        &[
            "no file",
            "cannot find file",
            "cannot read",
            "unknown module",
            "import",
        ],
        "E0106",
    ),
    (&["arc header", "arc1007", "unsupported version"], "E0103"),
    (&["expected "], "E0102"),
    (&["unexpected "], "E0101"),
    (
        &["unterminated", "bad number", "invalid syntax", "malformed"],
        "E0104",
    ),
    (
        &[
            "unknown name",
            "not defined",
            "undefined",
            "no part named",
            "no such ",
        ],
        "E0301",
    ),
    (&["this record has no "], "E0306"),
    (
        &["has no value", " needs `", "has no `", "missing "],
        "E0302",
    ),
    (&["argument"], "E0305"),
    (&["clash", "same place near"], "E0403"),
    (&["removes nothing", "does not reach the material"], "E0404"),
    (&["no way in for", "cannot be put together"], "E0405"),
    (&["join", "face", "stacked", "stands with", "host"], "E0401"),
    (
        &["solid", "shape", "radius", "diameter", "extrude"],
        "E0402",
    ),
    (&["got ", "cannot spread", "must be "], "E0303"),
];

const NOTE_RULES: &[(&[&str], &str)] = &[
    (&["has no wording in the sheet's language"], "W0101"),
    (&["dead check", "tautological check"], "W0102"),
    (&["not the one chosen"], "W0106"),
    (&["unused parameter"], "W0103"),
    (&["silently skipped", "0 were evaluated"], "W0104"),
    (&["deprecated", "arc1002"], "W0105"),
];

fn matches_any(lower: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|needle| lower.contains(needle))
}

#[must_use]
pub fn classify_code(message: &str) -> Option<&'static str> {
    let lower = message.to_ascii_lowercase();
    if lower.contains("unit")
        || lower.contains("dimension")
        || lower.contains("cannot add")
        || lower.contains("cannot subtract")
        || lower.contains("cannot compare")
    {
        if matches_any(&lower, &["unknown unit", "no unit"]) {
            return Some("E0202");
        }
        if lower.contains("convert") {
            return Some("E0203");
        }
        return Some("E0201");
    }
    if lower.contains("has no `") && lower.contains("item ") {
        return Some("E0306");
    }
    if lower.contains("takes ") && lower.contains("arg") {
        return Some("E0305");
    }
    if let Some((_, code)) = CLASSIFY_RULES
        .iter()
        .find(|(patterns, _)| matches_any(&lower, patterns))
    {
        return Some(code);
    }
    (lower.contains("check") && lower.contains("fail")).then_some("E0501")
}

#[must_use]
pub fn classify_note(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    NOTE_RULES
        .iter()
        .find(|(patterns, _)| matches_any(&lower, patterns))
        .map_or("W0105", |(_, code)| code)
}

#[must_use]
pub fn extract_chain(message: &str) -> Vec<String> {
    let Some((_, tail)) = message.split_once("circle: ") else {
        return Vec::new();
    };
    tail.split(" -> ")
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .map(str::to_owned)
        .collect()
}
