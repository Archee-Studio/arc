from __future__ import annotations

import math
import xml.etree.ElementTree as ET
from typing import Any

from arc_sdk.errors import ArcBackendUnavailableError

MUJOCO_MAX_TIMESTEP_S = 0.1


def _record_name(target: set[str], kind: str, name: str) -> None:
    if not name.strip():
        raise ValueError(f"empty {kind} name")
    if name in target:
        raise ValueError(f"duplicate {kind} name '{name}'")
    target.add(name)


def _check_ref(target: set[str], kind: str, name: str, context: str) -> None:
    if name not in target:
        raise ValueError(f"{context} references unknown {kind} '{name}'")


def _iter_with_parents(root: ET.Element) -> list[tuple[ET.Element, tuple[str, ...]]]:
    items: list[tuple[ET.Element, tuple[str, ...]]] = []
    stack: list[tuple[ET.Element, tuple[str, ...]]] = [(root, ())]
    while stack:
        elem, ancestors = stack.pop()
        items.append((elem, ancestors))
        child_ancestors = ancestors + (elem.tag,)
        for child in reversed(list(elem)):
            stack.append((child, child_ancestors))
    return items


def preflight_mjcf(xml: str) -> dict[str, Any]:
    if not isinstance(xml, str) or not xml.strip():
        raise ValueError("empty mjcf document")
    try:
        root = ET.fromstring(xml)
    except ET.ParseError as exc:
        raise ValueError(f"malformed mjcf xml: {exc}") from exc
    if root.tag != "mujoco":
        raise ValueError(f"root element must be <mujoco>, got <{root.tag}>")

    model_name = root.attrib.get("model")
    has_worldbody = False
    timestep_s: float | None = None
    body_count = 0
    joint_count = 0
    site_count = 0
    tendon_count = 0
    actuator_count = 0
    geom_count = 0

    bodies: set[str] = set()
    joints: set[str] = set()
    sites: set[str] = set()
    tendons: set[str] = set()
    actuators: set[str] = set()

    entries = _iter_with_parents(root)
    for elem, ancestors in entries:
        parent = ancestors[-1] if ancestors else None
        in_tendon = "tendon" in ancestors
        in_actuator = "actuator" in ancestors
        in_equality = "equality" in ancestors
        tag = elem.tag
        name = elem.attrib.get("name")

        if tag == "worldbody" and parent == "mujoco":
            has_worldbody = True
        elif tag == "option" and parent == "mujoco":
            ts_raw = elem.attrib.get("timestep")
            if ts_raw is not None:
                try:
                    ts = float(ts_raw)
                except ValueError as exc:
                    raise ValueError(f"invalid <option timestep='{ts_raw}'>") from exc
                if not math.isfinite(ts) or ts <= 0.0 or ts > MUJOCO_MAX_TIMESTEP_S:
                    raise ValueError(
                        f"invalid timestep {ts}: must be in (0, {MUJOCO_MAX_TIMESTEP_S}]"
                    )
                timestep_s = ts
        elif tag == "body":
            body_count += 1
            if name is not None:
                _record_name(bodies, "body", name)
        elif tag == "joint" and not in_tendon and not in_equality:
            joint_count += 1
            if name is not None:
                _record_name(joints, "joint", name)
        elif tag == "site" and not in_tendon and not in_equality:
            site_count += 1
            if name is not None:
                _record_name(sites, "site", name)
        elif tag == "geom" and not in_tendon:
            geom_count += 1
        elif tag in ("spatial", "fixed") and in_tendon and parent == "tendon":
            tendon_count += 1
            if name is not None:
                _record_name(tendons, "tendon", name)
        elif in_actuator and parent == "actuator":
            actuator_count += 1
            if name is not None:
                _record_name(actuators, "actuator", name)

    if not has_worldbody:
        raise ValueError("missing required <worldbody> section")

    for elem, ancestors in entries:
        parent = ancestors[-1] if ancestors else None
        in_tendon = "tendon" in ancestors
        in_actuator = "actuator" in ancestors
        in_equality = "equality" in ancestors
        tag = elem.tag

        if in_equality and parent == "equality":
            ctx = f"<equality><{tag}>"
            for attr in ("site1", "site2"):
                ref = elem.attrib.get(attr)
                if ref is not None:
                    _check_ref(sites, "site", ref, ctx)
            for attr in ("joint1", "joint2"):
                ref = elem.attrib.get(attr)
                if ref is not None:
                    _check_ref(joints, "joint", ref, ctx)
            for attr in ("tendon1", "tendon2"):
                ref = elem.attrib.get(attr)
                if ref is not None:
                    _check_ref(tendons, "tendon", ref, ctx)
            for attr in ("body1", "body2"):
                ref = elem.attrib.get(attr)
                if ref is not None and ref != "world":
                    _check_ref(bodies, "body", ref, ctx)

        if in_tendon:
            if tag == "site" and "site" in elem.attrib:
                _check_ref(sites, "site", elem.attrib["site"], "<tendon><site>")
            if tag == "joint" and "joint" in elem.attrib:
                _check_ref(joints, "joint", elem.attrib["joint"], "<tendon><joint>")

        if in_actuator and parent == "actuator":
            ctx = f"<actuator><{tag}>"
            if "joint" in elem.attrib:
                _check_ref(joints, "joint", elem.attrib["joint"], ctx)
            if "tendon" in elem.attrib:
                _check_ref(tendons, "tendon", elem.attrib["tendon"], ctx)
            for attr in ("site", "cranksite"):
                ref = elem.attrib.get(attr)
                if ref is not None:
                    _check_ref(sites, "site", ref, ctx)

    return {
        "model_name": model_name,
        "timestep_s": timestep_s,
        "body_count": body_count,
        "joint_count": joint_count,
        "site_count": site_count,
        "tendon_count": tendon_count,
        "actuator_count": actuator_count,
        "geom_count": geom_count,
        "body_names": sorted(bodies),
        "joint_names": sorted(joints),
        "site_names": sorted(sites),
        "tendon_names": sorted(tendons),
        "actuator_names": sorted(actuators),
    }


def step_mujoco(
    mjcf_xml: str,
    steps: int = 500,
    ctrl: list[float] | None = None,
    max_torque_nm: float | None = None,
) -> dict[str, Any]:
    if steps <= 0:
        raise ValueError("steps must be > 0")
    preflight = preflight_mjcf(mjcf_xml)
    ctrl_values = list(ctrl) if ctrl is not None else []
    for val in ctrl_values:
        if not math.isfinite(float(val)):
            raise ValueError("ctrl contains non-finite value")
    if len(ctrl_values) > preflight["actuator_count"]:
        raise ValueError(
            f"provided {len(ctrl_values)} control targets for "
            f"{preflight['actuator_count']} actuator(s)"
        )
    if max_torque_nm is not None and (not math.isfinite(max_torque_nm) or max_torque_nm < 0.0):
        raise ValueError("max_torque_nm must be finite and >= 0")

    try:
        import mujoco
    except ImportError as exc:
        raise ArcBackendUnavailableError(
            "mujoco is not installed; install arc-sdk[mujoco] or run `pip install mujoco`"
        ) from exc

    model = mujoco.MjModel.from_xml_string(mjcf_xml)
    data = mujoco.MjData(model)
    limit_nu = min(len(ctrl_values), int(model.nu))
    for i in range(limit_nu):
        data.ctrl[i] = float(ctrl_values[i])

    stable = True
    max_abs_torque_nm = 0.0
    max_contact_force_n = 0.0
    max_penetration_m = 0.0
    try:
        import numpy as np

        wrench: Any = np.zeros(6, dtype=np.float64)
    except ImportError:
        import array

        wrench = array.array("d", [0.0] * 6)
    executed_steps = 0

    for _ in range(steps):
        mujoco.mj_step(model, data)
        executed_steps += 1
        for val in data.qpos:
            if not math.isfinite(float(val)):
                stable = False
        for val in data.qvel:
            if not math.isfinite(float(val)):
                stable = False
        for val in data.qfrc_actuator:
            fval = float(val)
            if not math.isfinite(fval):
                stable = False
            else:
                max_abs_torque_nm = max(max_abs_torque_nm, abs(fval))
        if not stable:
            break
        for ci in range(int(data.ncon)):
            contact = data.contact[ci]
            pen = max(0.0, -float(contact.dist))
            max_penetration_m = max(max_penetration_m, pen)
            mujoco.mj_contactForce(model, data, ci, wrench)
            fn = math.hypot(wrench[0], wrench[1], wrench[2])
            if math.isfinite(fn):
                max_contact_force_n = max(max_contact_force_n, fn)

    final_qpos = [float(v) for v in data.qpos]
    site_positions: dict[str, list[float]] = {}
    for sname in preflight["site_names"]:
        sid = mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_SITE, sname)
        if sid >= 0:
            pos = data.site_xpos[sid]
            site_positions[sname] = [float(pos[0]), float(pos[1]), float(pos[2])]

    violations: list[str] = []
    if not stable:
        violations.append("simulation became unstable (non-finite state)")
    if max_torque_nm is not None and max_abs_torque_nm > max_torque_nm:
        violations.append(
            f"peak joint torque {max_abs_torque_nm:.4f} Nm exceeds limit {max_torque_nm:.4f} Nm"
        )
    if any(not math.isfinite(v) for v in final_qpos):
        violations.append("final_qpos contains non-finite value")

    return {
        "steps": executed_steps,
        "sim_time_s": float(data.time),
        "stable": stable,
        "max_abs_torque_nm": max_abs_torque_nm,
        "max_contact_force_n": max_contact_force_n,
        "max_penetration_m": max_penetration_m,
        "final_qpos": final_qpos,
        "site_positions": site_positions,
        "passed": len(violations) == 0,
        "violations": violations,
    }
