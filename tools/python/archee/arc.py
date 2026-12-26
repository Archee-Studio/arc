from __future__ import annotations

import json
import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import TYPE_CHECKING, Any, Literal

import numpy as np
from numpy.typing import ArrayLike, NDArray

from . import _native
from ._native import ArcError as ArcError

if TYPE_CHECKING:
    from ezdxf.document import Drawing as EzdxfDrawing
    from polars import DataFrame
    from pint import Quantity


class RowError(ArcError):
    def __init__(self, index: int, message: str) -> None:
        self.index = index
        self.detail = message
        super().__init__(f"row {index}: {message}")


type File = str | Path
type Rules = File | Sequence[File]
type Format = Literal[
    "dxf",
    "dwg",
    "svg",
    "png",
    "pdf",
    "step",
    "stl",
    "glb",
    "gltf",
    "urdf",
    "mjcf",
    "typ",
]
type DrawingKind = Literal["dxf", "dwg"]
type Input = tuple[float, str]
type Column = tuple[ArrayLike, str]


@dataclass(frozen=True, slots=True)
class Hit:
    name: str
    form: str
    place: str = ""
    note: str = ""


@dataclass(frozen=True, slots=True)
class Problem:
    file: str
    line: int
    at: str
    message: str
    fix: str


@dataclass(frozen=True, slots=True)
class Verification:
    passed: bool
    unchecked: int
    problems: tuple[Problem, ...]
    json: str = field(repr=False)


@dataclass(frozen=True, slots=True, eq=False)
class Series:
    path: str
    unit: str
    values: NDArray[np.float64]

    @property
    def label(self) -> str:
        return f"{self.path} [{self.unit}]" if self.unit else self.path


@dataclass(frozen=True, slots=True)
class Diagnostic:
    code: str
    cause: str
    severity: str
    file: str
    line: int
    at: str
    message: str
    fix: str


@dataclass(frozen=True, slots=True, eq=False)
class Batch:
    passed: NDArray[np.bool_]
    unchecked: NDArray[np.int64]
    inputs: tuple[Series, ...]
    outputs: tuple[Series, ...]
    errors: tuple[str | None, ...] = ()

    @property
    def feasible(self) -> NDArray[np.bool_]:
        return np.asarray([err is None for err in self.errors], dtype=np.bool_)

    def to_polars(self) -> DataFrame:
        import polars as pl

        columns: dict[str, Any] = {
            "passed": self.passed,
            "unchecked": self.unchecked,
        }
        if self.errors:
            columns["error"] = list(self.errors)
        for prefix, series in (("in", self.inputs), ("out", self.outputs)):
            for column in series:
                columns[f"{prefix}.{column.label}"] = column.values
        return pl.DataFrame(columns)


def pint_unit(unit: str) -> str:
    torque = {"Nmm": "(N*mm)", "Nm": "(N*m)", "kNm": "(kN*m)"}
    return (
        re.sub(
            r"[A-Za-z]+",
            lambda token: torque.get(token[0], token[0]),
            unit.strip(),
        )
        or "dimensionless"
    )


def from_pint(quantity: Quantity, unit: str) -> Column:
    return quantity.to(pint_unit(unit)).magnitude, unit


def _column(path: str, column: Column) -> Series:
    values, unit = column
    if np.ma.isMaskedArray(values) and np.any(np.ma.getmaskarray(values)):
        raise ArcError(f"{path} contains masked values")
    if hasattr(values, "units"):
        raise ArcError(f"use from_pint for {path}")
    raw = np.asarray(values)
    if raw.dtype.kind not in "iuf" or raw.ndim > 1 or not raw.size:
        raise ArcError(f"{path} requires a real scalar or nonempty vector")
    if not isinstance(unit, str) or (unit and not unit.strip()):
        raise ArcError(f"invalid unit for {path}")
    numbers = np.asarray(raw, dtype=np.float64)
    if not np.isfinite(numbers).all():
        raise ArcError(f"non-finite value for {path}")
    if raw.dtype.kind in "iu" and raw.dtype.itemsize >= 8:
        ceiling = float(int(np.iinfo(raw.dtype).max) + 1)
        if np.any(numbers >= ceiling) or not np.array_equal(
            numbers.astype(raw.dtype), raw
        ):
            raise ArcError(f"{path} loses integer precision in float64")
    if isinstance(values, (list, tuple)) and raw.dtype.kind == "f":
        for item in values:
            if isinstance(item, (int, np.integer)) and int(item) != int(float(item)):
                raise ArcError(f"{path} loses integer precision in float64")
    return Series(path, unit, numbers)


@dataclass(frozen=True, slots=True)
class Design:
    file: Path
    rules: tuple[str, ...]
    part: str | None
    _project: _native.Project = field(repr=False)
    _model: _native.Model = field(repr=False)
    _params: tuple[_native.Input, ...] = field(repr=False)

    def value(self, path: str, unit: str = "") -> float:
        return self._model.value(path, unit)

    def with_params(self, **params: Input) -> Design:
        chosen = {name: (value, unit) for name, value, unit in self._params}
        chosen.update(params)
        inputs: list[_native.Input] = []
        for path, item in chosen.items():
            column = _column(path, item)
            if column.values.ndim:
                raise ArcError(f"use evaluate_batch for {path}")
            inputs.append((path, float(column.values), column.unit))
        model = self._project.solve(inputs)
        return Design(
            self.file, self.rules, self.part, self._project, model, tuple(inputs)
        )

    def verify(self) -> Verification:
        return _verification(self._model)

    def diagnostics(self) -> dict[str, Any]:
        return json.loads(self._model.diagnostics())

    def bom(self) -> dict[str, Any]:
        return json.loads(self._model.bom())

    def mass_properties(self) -> dict[str, Any]:
        return json.loads(self._model.mass_properties())

    def clashes(self) -> list[dict[str, Any]]:
        return json.loads(self._model.clashes())

    def prove(self) -> list[dict[str, Any]]:
        return json.loads(self._model.prove())

    def evaluate_batch(
        self,
        inputs: Mapping[str, Column],
        *,
        outputs: Mapping[str, str] | None = None,
        strict: bool = True,
    ) -> Batch:
        if not inputs:
            raise ArcError("supply at least one input")
        columns = tuple(_column(path, value) for path, value in inputs.items())
        size = max(c.values.size for c in columns)
        if any(c.values.size not in (1, size) for c in columns):
            raise ArcError("input vectors must have equal lengths or one element")
        series = tuple(
            Series(c.path, c.unit, np.frombuffer(c.values.tobytes(), dtype=np.float64))
            for c in columns
        )
        fixed = [entry for entry in self._params if entry[0] not in inputs]
        requested = list((outputs or {}).items())
        try:
            passed, unchecked, samples, errors = self._project.batch(
                fixed, [(c.path, c.values, c.unit) for c in series], requested, strict
            )
        except _native.RowFailure as failure:
            raise RowError(*failure.args) from failure
        return Batch(
            np.frombuffer(passed, dtype=np.bool_),
            np.frombuffer(unchecked, dtype=np.int64),
            tuple(
                Series(c.path, c.unit, np.broadcast_to(c.values, (size,)))
                for c in series
            ),
            tuple(
                Series(path, unit, np.frombuffer(data, dtype=np.float64))
                for (path, unit), data in zip(requested, samples, strict=True)
            ),
            tuple(errors),
        )

    def render(self, to: Format = "dxf") -> bytes:
        return bytes(self._model.render(to))

    def dxf(self) -> EzdxfDrawing:
        import ezdxf

        return ezdxf.read(StringIO(self.render().decode("utf-8"), newline=None))

    def report_pdf(self) -> bytes:
        import typst

        return typst.compile(self.render("typ"))


def _drawing_kind(data: bytes, kind: str | None = None) -> DrawingKind:
    if kind is not None:
        normalized = kind.strip().lower().lstrip(".")
        if normalized in ("dxf", "dwg"):
            return normalized
        raise ArcError(f"unknown drawing kind {kind!r}; expected 'dxf' or 'dwg'")
    if data.startswith(b"%PDF"):
        raise ArcError("expected a DXF or DWG drawing, got PDF data")
    if data.startswith(b"AC10"):
        return "dwg"
    return "dxf"


def _decode_dxf(data: bytes) -> str:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return data.decode("latin-1")


@dataclass(frozen=True, slots=True)
class Drawing:
    _data: bytes = field(repr=False)
    kind: DrawingKind

    @classmethod
    def open(cls, path: File) -> Drawing:
        target = Path(path)
        data = target.read_bytes()
        suffix = target.suffix.lower().lstrip(".")
        kind = suffix if suffix in ("dxf", "dwg") else None
        return cls(data, _drawing_kind(data, kind))

    @classmethod
    def from_bytes(
        cls, data: bytes | bytearray | memoryview, kind: DrawingKind | None = None
    ) -> Drawing:
        raw = bytes(data)
        return cls(raw, _drawing_kind(raw, kind))

    @classmethod
    def from_ezdxf(cls, ezdoc: EzdxfDrawing) -> Drawing:
        stream = StringIO()
        ezdoc.write(stream)
        return cls(stream.getvalue().encode("utf-8"), "dxf")

    def to_dxf_bytes(self) -> bytes:
        if self.kind == "dxf":
            return self._data
        return bytes(_native.dwg_to_dxf(self._data))

    def to_dwg_bytes(self) -> bytes:
        if self.kind == "dwg":
            return self._data
        return bytes(_native.dxf_to_dwg(self._data))

    def save(self, path: File) -> Path:
        target = Path(path)
        suffix = target.suffix.lower()
        if suffix == ".dxf":
            payload = self.to_dxf_bytes()
        elif suffix == ".dwg":
            payload = self.to_dwg_bytes()
        else:
            raise ArcError(
                f"unsupported drawing extension {suffix!r}; expected '.dxf' or '.dwg'"
            )
        target.write_bytes(payload)
        return target

    def to_ezdxf(self) -> EzdxfDrawing:
        import ezdxf

        return ezdxf.read(StringIO(_decode_dxf(self.to_dxf_bytes()), newline=None))

    def probe(self, kind: str = "layers") -> list[dict[str, Any]]:
        with TemporaryDirectory() as folder:
            target = Path(folder, f"sheet.{self.kind}")
            target.write_bytes(self._data)
            return json.loads(_native.probe_drawing(str(target), kind))

    def review(self) -> dict[str, Any]:
        with TemporaryDirectory() as folder:
            target = Path(folder, f"sheet.{self.kind}")
            target.write_bytes(self._data)
            return json.loads(_native.review_drawing(str(target)))


@dataclass(frozen=True, slots=True)
class StepModel:
    _data: bytes = field(repr=False)

    @classmethod
    def open(cls, path: File) -> StepModel:
        return cls(Path(path).read_bytes())

    @classmethod
    def from_bytes(cls, data: bytes | bytearray | memoryview) -> StepModel:
        return cls(bytes(data))

    def inspect(self) -> dict[str, Any]:
        return json.loads(_native.inspect_step(self._data))

    def to_glb_bytes(self) -> bytes:
        return bytes(_native.step_to_glb(self._data))

    def to_svg(self) -> str:
        return _native.step_to_svg(self._data)

    def clash(
        self, other: StepModel, allowance: float = 0.05
    ) -> list[dict[str, Any]]:
        return json.loads(_native.clash_step(self._data, other._data, allowance))


def _verification(model: _native.Model) -> Verification:
    return Verification(
        model.passed,
        model.unchecked,
        tuple(Problem(*row) for row in model.problems),
        model.json,
    )


def _rules(rules: Rules) -> tuple[str, ...]:
    if isinstance(rules, (str, Path)):
        return (str(rules),)
    return tuple(str(rule) for rule in rules)


def read(file: File, *, rules: Rules = (), part: str | None = None) -> Design:
    paths = _rules(rules)
    project = _native.Project(str(file), list(paths), part)
    return Design(Path(file), paths, part, project, project.solve([]), ())


def verify(design: Design | File, *, rules: Rules | None = None) -> Verification:
    if isinstance(design, Design):
        if rules is not None:
            paths = _rules(rules)
            project = design._project.with_rules(list(paths))
            return _verification(project.solve(list(design._params)))
        return design.verify()
    return read(design, rules=rules if rules is not None else ()).verify()


def render(design: Design, *, to: Format = "dxf") -> bytes:
    return design.render(to)


def search(query: str) -> tuple[Hit, ...]:
    if not query.strip():
        raise ArcError("supply a search term")
    return tuple(Hit(**hit) for hit in json.loads(_native.search(query)))
