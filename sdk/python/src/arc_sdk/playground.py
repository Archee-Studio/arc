from __future__ import annotations

import json
import math
import os
import tempfile
import urllib.error
import urllib.request
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from arc_sdk.errors import ArcError

LOOPBACK_HOST = "127.0.0.1"


def _require_non_empty_str(value: object, label: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"{label} must be a non-empty string")
    return value


def _require_str(value: object, label: str) -> str:
    if not isinstance(value, str):
        raise ValueError(f"{label} must be a string")
    return value


def _require_finite_float(value: object, label: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{label} must be a finite number")
    result = float(value)
    if not math.isfinite(result):
        raise ValueError(f"{label} must be a finite number")
    return result


def _validate_port(port: int) -> int:
    if isinstance(port, bool) or not isinstance(port, int) or port < 1 or port > 65535:
        raise ValueError("port must be an integer in [1, 65535]")
    return port


def _validate_timeout(timeout_s: float) -> float:
    timeout = _require_finite_float(timeout_s, "timeout_s")
    if timeout <= 0.0:
        raise ValueError("timeout_s must be greater than zero")
    return timeout


def _validate_str_map(raw: Mapping[str, str] | None, label: str) -> dict[str, str] | None:
    if raw is None:
        return None
    if not isinstance(raw, Mapping):
        raise ValueError(f"{label} must be a mapping of strings")
    out: dict[str, str] = {}
    for key, val in raw.items():
        out[_require_non_empty_str(key, f"{label} key")] = _require_str(val, f"{label}.{key}")
    return out


@dataclass(frozen=True, slots=True)
class KnobDef:
    input: str
    name: str
    from_val: float
    to_val: float
    at: float
    unit: str = ""
    step: float | None = None
    turns: bool = False

    def __post_init__(self) -> None:
        _require_non_empty_str(self.input, "knob.input")
        _require_non_empty_str(self.name, "knob.name")
        _require_str(self.unit, "knob.unit")
        if not isinstance(self.turns, bool):
            raise ValueError("knob.turns must be a bool")
        lo = _require_finite_float(self.from_val, f"knob.{self.input}.from_val")
        hi = _require_finite_float(self.to_val, f"knob.{self.input}.to_val")
        at = _require_finite_float(self.at, f"knob.{self.input}.at")
        if lo > hi:
            raise ValueError(f"knob '{self.input}' has from_val ({lo}) > to_val ({hi})")
        if at < lo or at > hi:
            raise ValueError(f"knob '{self.input}' has at ({at}) outside [{lo}, {hi}]")
        if self.step is not None:
            step_val = _require_finite_float(self.step, f"knob.{self.input}.step")
            if step_val <= 0.0:
                raise ValueError(f"knob '{self.input}' step must be positive")
            object.__setattr__(self, "step", step_val)
        object.__setattr__(self, "from_val", lo)
        object.__setattr__(self, "to_val", hi)
        object.__setattr__(self, "at", at)

    def to_dict(self) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "input": self.input,
            "name": self.name,
            "unit": self.unit,
            "from": self.from_val,
            "to": self.to_val,
            "at": self.at,
            "turns": self.turns,
        }
        if self.step is not None:
            payload["step"] = self.step
        return payload


@dataclass(frozen=True, slots=True)
class MetricRule:
    input: str
    name: str
    at: float
    power: float
    most: float
    unit: str = ""
    hot: str = ""

    def __post_init__(self) -> None:
        _require_non_empty_str(self.input, "rule.input")
        _require_non_empty_str(self.name, "rule.name")
        _require_str(self.unit, "rule.unit")
        _require_str(self.hot, "rule.hot")
        at = _require_finite_float(self.at, f"rule.{self.input}.at")
        power = _require_finite_float(self.power, f"rule.{self.input}.power")
        most = _require_finite_float(self.most, f"rule.{self.input}.most")
        object.__setattr__(self, "at", at)
        object.__setattr__(self, "power", power)
        object.__setattr__(self, "most", most)

    def to_dict(self) -> dict[str, Any]:
        return {
            "input": self.input,
            "name": self.name,
            "at": self.at,
            "power": self.power,
            "most": self.most,
            "unit": self.unit,
            "hot": self.hot,
        }


def write_knobs_file(
    path: str | Path,
    spec_id: str,
    name: str,
    knobs: Sequence[KnobDef],
    rules: Sequence[MetricRule] = (),
    *,
    file: str | None = None,
    glb: str | None = None,
    holds: str | None = None,
    hot: Mapping[str, str] | None = None,
    made: Mapping[str, str] | None = None,
) -> Path:
    target = Path(path)
    spec_id_clean = _require_non_empty_str(spec_id, "spec_id")
    name_clean = _require_non_empty_str(name, "name")

    seen_inputs: set[str] = set()
    knob_dicts: list[dict[str, Any]] = []
    for knob in knobs:
        if not isinstance(knob, KnobDef):
            raise ValueError("knobs must contain KnobDef instances")
        if knob.input in seen_inputs:
            raise ValueError(f"duplicate knob input '{knob.input}'")
        seen_inputs.add(knob.input)
        knob_dicts.append(knob.to_dict())

    rule_dicts: list[dict[str, Any]] = []
    for rule in rules:
        if not isinstance(rule, MetricRule):
            raise ValueError("rules must contain MetricRule instances")
        rule_dicts.append(rule.to_dict())

    payload: dict[str, Any] = {
        "id": spec_id_clean,
        "name": name_clean,
        "knobs": knob_dicts,
    }
    if rule_dicts:
        payload["rules"] = rule_dicts
    for key, val in (("file", file), ("glb", glb), ("holds", holds)):
        if val is not None:
            payload[key] = _require_str(val, key)
    hot_map = _validate_str_map(hot, "hot")
    if hot_map is not None:
        payload["hot"] = hot_map
    made_map = _validate_str_map(made, "made")
    if made_map is not None:
        payload["made"] = made_map

    encoded = json.dumps(payload, indent=2, allow_nan=False) + "\n"
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp_path: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w",
            encoding="utf-8",
            dir=target.parent,
            prefix=f".{target.name}.",
            suffix=".tmp",
            delete=False,
        ) as handle:
            tmp_path = handle.name
            handle.write(encoded)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp_path, target)
        tmp_path = None
    finally:
        if tmp_path is not None:
            try:
                os.unlink(tmp_path)
            except OSError:
                pass
    return target


def check_playground_health(port: int = 4173, timeout_s: float = 2.0) -> bool:
    port_num = _validate_port(port)
    timeout = _validate_timeout(timeout_s)
    url = f"http://{LOOPBACK_HOST}:{port_num}/health"
    req = urllib.request.Request(url, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            if resp.status != 200:
                return False
            data = json.loads(resp.read().decode("utf-8"))
            return isinstance(data, dict) and data.get("ok") is True
    except urllib.error.HTTPError as exc:
        exc.close()
        return False
    except (OSError, ValueError, urllib.error.URLError):
        return False


def post_playground_check(
    spec_id: str,
    values: Mapping[str, float],
    port: int = 4173,
    *,
    full: bool = False,
    timeout_s: float = 10.0,
) -> dict[str, Any]:
    spec_id_clean = _require_non_empty_str(spec_id, "spec_id")
    port_num = _validate_port(port)
    timeout = _validate_timeout(timeout_s)
    if not isinstance(values, Mapping):
        raise ValueError("values must be a mapping of parameter names to finite numbers")
    if not isinstance(full, bool):
        raise ValueError("full must be a bool")

    clean_values: dict[str, float] = {}
    for key, val in values.items():
        param_name = _require_non_empty_str(key, "values key")
        clean_values[param_name] = _require_finite_float(val, f"values.{param_name}")

    route = "/full" if full else "/check"
    url = f"http://{LOOPBACK_HOST}:{port_num}{route}"
    body = json.dumps(
        {"id": spec_id_clean, "values": clean_values},
        allow_nan=False,
    ).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=body,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read().decode("utf-8")
    except urllib.error.HTTPError as exc:
        try:
            detail = exc.read().decode("utf-8", errors="replace").strip()
        finally:
            exc.close()
        raise ArcError(f"playground {route} failed with HTTP {exc.code}: {detail}") from exc
    except (OSError, urllib.error.URLError) as exc:
        raise ArcError(f"playground {route} request failed: {exc}") from exc

    try:
        parsed = json.loads(raw)
    except ValueError as exc:
        raise ArcError(f"playground {route} returned invalid JSON: {exc}") from exc
    if not isinstance(parsed, dict):
        raise ArcError(f"playground {route} returned non-object JSON payload")
    return parsed
