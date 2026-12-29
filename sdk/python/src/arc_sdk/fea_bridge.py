from __future__ import annotations

import math
from typing import Any

REQUIRED_INP_KEYWORDS: tuple[str, ...] = (
    "*NODE",
    "*ELEMENT",
    "*MATERIAL",
    "*ELASTIC",
    "*BOUNDARY",
    "*STEP",
    "*STATIC",
    "*END STEP",
)

LOAD_KEYWORDS: tuple[str, ...] = ("*CLOAD", "*DLOAD", "*DSLOAD")

LINEAR_STATIC_NOT_CHECKED: tuple[str, ...] = (
    "fatigue (cyclic S-N life)",
    "thermal expansion and steady-state heat transfer",
    "linear and nonlinear buckling",
    "post-yield plasticity",
    "nonlinear contact and bolt preload",
)


def _parse_finite(raw: str, label: str) -> float:
    text = raw.strip()
    normalized = text.replace("D", "E").replace("d", "E")
    try:
        value = float(normalized)
    except ValueError as exc:
        raise ValueError(f"invalid float '{text}' in {label}") from exc
    if not math.isfinite(value):
        raise ValueError(f"non-finite float '{text}' in {label}")
    return value


def _split_csv(line: str) -> list[str]:
    return [part.strip() for part in line.split(",") if part.strip()]


def _parse_keyword(line: str) -> str:
    return " ".join(line.split(",", 1)[0].strip().upper().split())


def preflight_calculix_inp(inp_text: str) -> dict[str, Any]:
    if not isinstance(inp_text, str):
        raise ValueError("inp_text must be a string")

    issues: list[str] = []
    if not inp_text.strip():
        return {
            "valid": False,
            "node_count": 0,
            "element_count": 0,
            "load_count": 0,
            "boundary_count": 0,
            "material_count": 0,
            "keywords": [],
            "issues": ["empty calculix input deck"],
        }

    seen: set[str] = set()
    node_count = element_count = load_count = boundary_count = material_count = elastic_rows = 0
    step_depth = 0
    section: str | None = None

    for lineno, raw_line in enumerate(inp_text.splitlines(), start=1):
        line = raw_line.strip()
        if not line or line.startswith("**"):
            continue
        if line.startswith("*"):
            kw = _parse_keyword(line)
            seen.add(kw)
            section = kw
            if kw == "*MATERIAL":
                material_count += 1
                if "NAME=" not in line.upper():
                    issues.append(f"line {lineno}: *MATERIAL missing NAME parameter")
            elif kw == "*STEP":
                if step_depth > 0:
                    issues.append(f"line {lineno}: nested *STEP before *END STEP")
                step_depth += 1
            elif kw == "*STATIC" and step_depth == 0:
                issues.append(f"line {lineno}: *STATIC outside *STEP block")
            elif kw == "*END STEP":
                if step_depth == 0:
                    issues.append(f"line {lineno}: *END STEP without matching *STEP")
                else:
                    step_depth -= 1
            continue

        if section == "*NODE":
            parts = _split_csv(line)
            if len(parts) < 4:
                issues.append(f"line {lineno}: *NODE entry needs id and 3 coordinates")
                continue
            try:
                if int(parts[0]) < 1:
                    raise ValueError("node id must be >= 1")
                for coord in parts[1:4]:
                    _parse_finite(coord, f"*NODE line {lineno}")
            except ValueError as exc:
                issues.append(f"line {lineno}: {exc}")
                continue
            node_count += 1
        elif section == "*ELEMENT":
            parts = _split_csv(line)
            if len(parts) < 2:
                issues.append(f"line {lineno}: *ELEMENT entry needs id and node list")
                continue
            try:
                if any(int(tok) < 1 for tok in parts):
                    raise ValueError("element and node ids must be >= 1")
            except ValueError as exc:
                issues.append(f"line {lineno}: invalid *ELEMENT entry: {exc}")
                continue
            element_count += 1
        elif section == "*ELASTIC":
            parts = _split_csv(line)
            if len(parts) < 2:
                issues.append(f"line {lineno}: *ELASTIC entry needs modulus and Poisson ratio")
                continue
            try:
                youngs = _parse_finite(parts[0], f"*ELASTIC line {lineno}")
                poisson = _parse_finite(parts[1], f"*ELASTIC line {lineno}")
            except ValueError as exc:
                issues.append(f"line {lineno}: {exc}")
                continue
            if youngs <= 0.0:
                issues.append(f"line {lineno}: *ELASTIC Young's modulus must be > 0")
            if poisson < 0.0 or poisson >= 0.5:
                issues.append(f"line {lineno}: *ELASTIC Poisson ratio must be in [0, 0.5)")
            elastic_rows += 1
        elif section == "*BOUNDARY":
            boundary_count += 1
        elif section in LOAD_KEYWORDS:
            load_count += 1

    if step_depth > 0:
        issues.append("unclosed *STEP block (missing *END STEP)")
    issues.extend(f"missing required keyword {kw}" for kw in REQUIRED_INP_KEYWORDS if kw not in seen)
    for kw, count, msg in (
        ("*NODE", node_count, "*NODE section has no nodes"),
        ("*ELEMENT", element_count, "*ELEMENT section has no elements"),
        ("*ELASTIC", elastic_rows, "*ELASTIC section has no properties"),
        ("*BOUNDARY", boundary_count, "*BOUNDARY section has no constraints"),
    ):
        if kw in seen and count == 0:
            issues.append(msg)

    return {
        "valid": not issues,
        "node_count": node_count,
        "element_count": element_count,
        "load_count": load_count,
        "boundary_count": boundary_count,
        "material_count": material_count,
        "keywords": sorted(seen),
        "issues": issues,
    }


def _parse_node_id(raw: str, block_name: str) -> int:
    try:
        node_id = int(raw.strip())
    except ValueError as exc:
        raise ValueError(f"invalid node id '{raw.strip()}' in {block_name}") from exc
    if node_id < 1:
        raise ValueError(f"node id must be >= 1 in {block_name}")
    return node_id


def _parse_frd_line(line: str, count: int, block_name: str) -> tuple[int, tuple[float, ...]]:
    if not line.startswith(" -1"):
        raise ValueError(f"bad {block_name} row '{line}'")
    rest = line[3:]
    tokens = rest.split()
    if len(tokens) == count + 1:
        return _parse_node_id(tokens[0], block_name), tuple(
            _parse_finite(tok, block_name) for tok in tokens[1:]
        )
    if len(rest) < 10 + 12 * count:
        raise ValueError(f"truncated {block_name} row '{line}'")
    node_id = _parse_node_id(rest[0:10], block_name)
    values = tuple(
        _parse_finite(rest[10 + 12 * i : 22 + 12 * i], block_name) for i in range(count)
    )
    return node_id, values


def _von_mises(sxx: float, syy: float, szz: float, sxy: float, syz: float, sxz: float) -> float:
    d1, d2, d3 = sxx - syy, syy - szz, szz - sxx
    inner = 0.5 * (d1 * d1 + d2 * d2 + d3 * d3) + 3.0 * (sxy * sxy + syz * syz + sxz * sxz)
    return math.sqrt(max(0.0, inner))


def parse_calculix_frd(frd_text: str, yield_strength_mpa: float) -> dict[str, Any]:
    if not isinstance(frd_text, str) or not frd_text.strip():
        raise ValueError("empty frd output")
    if (
        isinstance(yield_strength_mpa, bool)
        or not isinstance(yield_strength_mpa, (int, float))
        or not math.isfinite(float(yield_strength_mpa))
        or float(yield_strength_mpa) <= 0.0
    ):
        raise ValueError("yield_strength_mpa must be finite and > 0")
    yield_mpa = float(yield_strength_mpa)

    block: str | None = None
    saw_disp = saw_stress = False
    disp_map: dict[int, tuple[float, ...]] = {}
    stress_map: dict[int, tuple[float, ...]] = {}

    for line in frd_text.splitlines():
        trimmed = line.strip()
        if trimmed.startswith("-4"):
            parts = trimmed.split()
            name = parts[1].upper() if len(parts) > 1 else ""
            if name == "DISP":
                block, saw_disp = "DISP", True
            elif name == "STRESS":
                block, saw_stress = "STRESS", True
            else:
                block = None
        elif trimmed.startswith("-3") or trimmed == "9999":
            block = None
        elif line.startswith(" -1") and block == "DISP":
            node_id, vec = _parse_frd_line(line, 3, "DISP")
            disp_map[node_id] = vec
        elif line.startswith(" -1") and block == "STRESS":
            node_id, tensor = _parse_frd_line(line, 6, "STRESS")
            stress_map[node_id] = tensor

    if not saw_disp:
        raise ValueError("missing DISP block in frd output")
    if not saw_stress:
        raise ValueError("missing STRESS block in frd output")
    if not disp_map:
        raise ValueError("DISP block contains no nodal values")
    if not stress_map:
        raise ValueError("STRESS block contains no nodal values")

    max_deflection_m = max(math.hypot(*u) for u in disp_map.values())
    peak_von_mises_pa = max(_von_mises(*s) for s in stress_map.values())
    max_deflection_mm = max_deflection_m * 1e3
    peak_von_mises_mpa = peak_von_mises_pa * 1e-6
    safety_factor = yield_mpa / peak_von_mises_mpa if peak_von_mises_mpa > 0.0 else math.inf

    return {
        "max_deflection_m": max_deflection_m,
        "max_deflection_mm": max_deflection_mm,
        "peak_von_mises_pa": peak_von_mises_pa,
        "peak_von_mises_mpa": peak_von_mises_mpa,
        "safety_factor": safety_factor,
        "passed_yield": peak_von_mises_mpa <= yield_mpa,
        "disp_node_count": len(disp_map),
        "stress_node_count": len(stress_map),
        "not_checked": list(LINEAR_STATIC_NOT_CHECKED),
    }
