from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True, slots=True)
class NormRef:
    body: str
    code: str
    edition: str | None = None
    clause: str | None = None

    @property
    def is_dated(self) -> bool:
        return self.edition is not None and self.edition != ""

    def format(self) -> str:
        base = f"{self.body} {self.code}"
        if self.edition is not None:
            base = f"{base}:{self.edition}"
        if self.clause is not None:
            base = f"{base}#{self.clause}"
        return base

    @classmethod
    def parse(cls, raw: str) -> NormRef:
        text = raw.strip()
        if not text:
            raise ValueError("empty norm reference")
        if "#" in text:
            head, clause_part = text.split("#", 1)
            clause: str | None = clause_part.strip() or None
        else:
            head = text
            clause = None
        parts = head.strip().split(None, 1)
        if len(parts) != 2:
            raise ValueError(f"invalid norm reference: {raw!r}")
        body = parts[0].strip()
        code_part = parts[1].strip()
        if not body or not code_part:
            raise ValueError(f"invalid norm reference: {raw!r}")
        if ":" in code_part:
            code, edition_part = code_part.split(":", 1)
            edition: str | None = edition_part.strip() or None
            code = code.strip()
        else:
            code = code_part
            edition = None
        if not code:
            raise ValueError(f"invalid norm reference: {raw!r}")
        return cls(body=body, code=code, edition=edition, clause=clause)


@dataclass(frozen=True, slots=True)
class CheckUnit:
    file: str
    ok: bool
    package: str | None = None
    air_version: str | None = None
    seal_id: str | None = None
    body_id: str | None = None
    file_digest: str | None = None
    symbols: int = 0
    parts: int = 0
    ports: int = 0
    lint_errors: int = 0
    lint_warnings: int = 0
    error: str | None = None


@dataclass(frozen=True, slots=True)
class CheckResult:
    ok: bool
    units: tuple[CheckUnit, ...]
    raw: dict[str, object]


@dataclass(frozen=True, slots=True)
class LintFinding:
    file: str
    line: int
    col: int
    rule: str
    severity: str
    message: str


@dataclass(frozen=True, slots=True)
class LintResult:
    ok: bool
    errors: int
    warnings: int
    ratchet_ok: bool
    findings: tuple[LintFinding, ...]
    raw: dict[str, object]


@dataclass(frozen=True, slots=True)
class MapEntry:
    file: str
    docs: tuple[str, ...]
    deps: tuple[str, ...]
    ports: tuple[str, ...]
    assumptions: tuple[str, ...]
    outline: tuple[str, ...]


@dataclass(frozen=True, slots=True)
class MapResult:
    ok: bool
    files: tuple[MapEntry, ...]
    raw: dict[str, object]


@dataclass(frozen=True, slots=True)
class ShowResult:
    ok: bool
    symbol: str
    kind: str
    file: str
    params: int
    ports: tuple[str, ...]
    provenance: tuple[str, ...]
    docs: tuple[str, ...]
    norm_refs: int
    raw: dict[str, object]


@dataclass(frozen=True, slots=True)
class EmittedFile:
    path: Path
    rel_path: str
    bytes: int
    sha256: str
    blake3: str


@dataclass(frozen=True, slots=True)
class EmitResult:
    ok: bool
    profile: str
    world_digest: str
    artifacts: tuple[EmittedFile, ...]
    raw: dict[str, object]

    def by_suffix(self, suffix: str) -> EmittedFile | None:
        needle = suffix if suffix.startswith(".") else f".{suffix}"
        for item in self.artifacts:
            if item.rel_path.endswith(needle):
                return item
        return None


@dataclass(frozen=True, slots=True)
class SweepPoint:
    value: float
    ok: bool
    seal_id: str | None = None
    body_id: str | None = None
    file_digest: str | None = None
    lint_warnings: int = 0
    error: str | None = None
