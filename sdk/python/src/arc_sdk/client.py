from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Any, Callable, Iterable, Sequence

from arc_sdk.errors import (
    ArcBinaryNotFoundError,
    ArcCheckError,
    ArcError,
    ArcUsageError,
)
from arc_sdk.models import (
    CheckResult,
    CheckUnit,
    EmitResult,
    EmittedFile,
    LintFinding,
    LintResult,
    MapEntry,
    MapResult,
    ShowResult,
    SweepPoint,
)


def _as_str_tuple(value: Any) -> tuple[str, ...]:
    if not isinstance(value, list):
        return ()
    return tuple(str(item) for item in value)


def _parse_json_payload(stdout: str, stderr: str) -> dict[str, Any]:
    decoder = json.JSONDecoder()
    for candidate in (stdout, stderr):
        text = candidate.strip()
        if not text:
            continue
        pos = 0
        while True:
            start = text.find("{", pos)
            if start == -1:
                break
            try:
                obj, _ = decoder.raw_decode(text, start)
            except json.JSONDecodeError:
                pos = start + 1
                continue
            if isinstance(obj, dict):
                return obj
            pos = start + 1
    raise ArcError(f"arc returned non-JSON output: {(stderr or stdout).strip()}")


def _parse_check_units(payload: dict[str, Any]) -> tuple[CheckUnit, ...]:
    raw_units = payload.get("units")
    if not isinstance(raw_units, list):
        return ()
    parsed: list[CheckUnit] = []
    for item in raw_units:
        if not isinstance(item, dict):
            continue
        parsed.append(
            CheckUnit(
                file=str(item.get("file", "")),
                ok=bool(item.get("ok", False)),
                package=str(item["package"]) if item.get("package") is not None else None,
                air_version=str(item["air_version"]) if item.get("air_version") is not None else None,
                seal_id=str(item["seal_id"]) if item.get("seal_id") is not None else None,
                body_id=str(item["body_id"]) if item.get("body_id") is not None else None,
                file_digest=str(item["file_digest"]) if item.get("file_digest") is not None else None,
                symbols=int(item.get("symbols", 0)),
                parts=int(item.get("parts", 0)),
                ports=int(item.get("ports", 0)),
                lint_errors=int(item.get("lint_errors", 0)),
                lint_warnings=int(item.get("lint_warnings", 0)),
                error=str(item["error"]) if item.get("error") is not None else None,
            )
        )
    return tuple(parsed)


def _extract_error_message(
    payload: dict[str, Any], units: tuple[CheckUnit, ...], fallback: str
) -> str:
    if isinstance(payload.get("error"), str) and payload["error"]:
        return str(payload["error"])
    errors = [u.error for u in units if u.error]
    if errors:
        return "; ".join(errors)
    return fallback.strip() or "arc command failed"


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


class ArcClient:
    def __init__(
        self,
        arc_bin: str | Path | None = None,
        cwd: str | Path | None = None,
    ) -> None:
        self._cwd = Path(cwd).resolve() if cwd is not None else Path.cwd().resolve()
        self._arc_bin = self._resolve_bin(arc_bin)

    @property
    def arc_bin(self) -> Path:
        return self._arc_bin

    @property
    def cwd(self) -> Path:
        return self._cwd

    def _resolve_bin(self, explicit: str | Path | None) -> Path:
        if explicit is not None:
            candidate = Path(explicit)
            if candidate.is_file():
                return candidate.resolve()
            found = shutil.which(str(explicit))
            if found is not None:
                return Path(found).resolve()
            raise ArcBinaryNotFoundError(f"arc binary not found: {explicit}")

        env_bin = os.environ.get("ARC_BIN")
        if env_bin:
            candidate = Path(env_bin)
            if candidate.is_file():
                return candidate.resolve()
            found = shutil.which(env_bin)
            if found is not None:
                return Path(found).resolve()
            raise ArcBinaryNotFoundError(f"ARC_BIN binary not found: {env_bin}")

        which_bin = shutil.which("arc")
        if which_bin is not None:
            return Path(which_bin).resolve()

        for base in (self._cwd, Path(__file__).resolve().parents[4]):
            for rel in ("target/debug/arc", "target/release/arc"):
                candidate = base / rel
                if candidate.is_file():
                    return candidate.resolve()

        raise ArcBinaryNotFoundError(
            "could not locate arc binary; pass arc_bin or set ARC_BIN"
        )

    def _relativize(self, path: str | Path) -> str:
        raw = Path(path)
        if not raw.is_absolute():
            return raw.as_posix()
        resolved = raw.resolve()
        try:
            return resolved.relative_to(self._cwd).as_posix()
        except ValueError:
            return str(resolved)

    def _run(self, args: Sequence[str]) -> subprocess.CompletedProcess[str]:
        try:
            return subprocess.run(
                [str(self._arc_bin), *args],
                cwd=self._cwd,
                capture_output=True,
                text=True,
                shell=False,
                check=False,
            )
        except OSError as exc:
            raise ArcBinaryNotFoundError(str(exc)) from exc

    def _run_json(self, args: Sequence[str]) -> tuple[int, dict[str, Any], str]:
        proc = self._run([*args, "--json"])
        payload = _parse_json_payload(proc.stdout, proc.stderr)
        combined = proc.stderr or proc.stdout
        if proc.returncode == 2 or payload.get("exit_code") == 2:
            msg = _extract_error_message(payload, (), combined)
            raise ArcUsageError(msg, exit_code=2, raw=combined)
        return proc.returncode, payload, combined

    def version(self) -> str:
        proc = self._run(["--version"])
        if proc.returncode != 0:
            raise ArcError(
                (proc.stderr or proc.stdout).strip() or "failed to query arc version"
            )
        text = proc.stdout.strip()
        parts = text.split()
        if len(parts) >= 2 and parts[0] == "arc":
            return parts[1]
        return text

    def check(
        self,
        paths: Sequence[str | Path],
        *,
        strict_release: bool = False,
    ) -> CheckResult:
        if not paths:
            raise ArcUsageError("check requires at least one path")
        args: list[str] = ["check"]
        if strict_release:
            args.append("--strict-release")
        args.extend(self._relativize(p) for p in paths)
        rc, payload, raw = self._run_json(args)
        units = _parse_check_units(payload)
        ok = bool(payload.get("ok", False)) and rc == 0
        if not ok:
            msg = _extract_error_message(payload, units, raw)
            raise ArcCheckError(msg, exit_code=rc or 1, units=units, raw=raw)
        return CheckResult(ok=True, units=units, raw=payload)

    def check_source(
        self,
        source: str,
        filename: str = "inline.arcl",
        *,
        strict_release: bool = False,
    ) -> CheckResult:
        safe_name = Path(filename).name
        if not safe_name.endswith(".arcl"):
            raise ArcUsageError(f"filename must end with .arcl: {filename!r}")
        with tempfile.TemporaryDirectory(prefix="arc-check-") as tmp:
            tmp_dir = Path(tmp)
            target = tmp_dir / safe_name
            target.write_text(source, encoding="utf-8")
            temp_client = ArcClient(arc_bin=self._arc_bin, cwd=tmp_dir)
            return temp_client.check([safe_name], strict_release=strict_release)

    def fmt(
        self,
        paths: Sequence[str | Path],
        *,
        check: bool = False,
    ) -> dict[str, Any]:
        if not paths:
            raise ArcUsageError("fmt requires at least one path")
        args: list[str] = ["fmt"]
        if check:
            args.append("--check")
        args.extend(self._relativize(p) for p in paths)
        _, payload, _ = self._run_json(args)
        return payload

    def lint(
        self,
        paths: Sequence[str | Path],
        *,
        strict_release: bool = False,
    ) -> LintResult:
        if not paths:
            raise ArcUsageError("lint requires at least one path")
        args: list[str] = ["check"]
        if strict_release:
            args.append("--strict-release")
        args.extend(self._relativize(p) for p in paths)
        _, payload, _ = self._run_json(args)
        raw_findings = payload.get("findings")
        findings: list[LintFinding] = []
        if isinstance(raw_findings, list):
            for item in raw_findings:
                if not isinstance(item, dict):
                    continue
                findings.append(
                    LintFinding(
                        file=str(item.get("file", "")),
                        line=int(item.get("line", 0)),
                        col=int(item.get("col", 0)),
                        rule=str(item.get("rule", "")),
                        severity=str(item.get("severity", "")),
                        message=str(item.get("message", "")),
                    )
                )
        errors = int(payload.get("error_count", len(payload.get("errors", [])) if isinstance(payload.get("errors"), list) else payload.get("errors", 0)))
        warnings = int(payload.get("warning_count", len(payload.get("warnings", [])) if isinstance(payload.get("warnings"), list) else payload.get("warnings", 0)))
        return LintResult(
            ok=errors == 0 and bool(payload.get("ratchet_ok", True)),
            errors=errors,
            warnings=warnings,
            ratchet_ok=bool(payload.get("ratchet_ok", True)),
            findings=tuple(findings),
            raw=payload,
        )

    def map(
        self,
        paths: Sequence[str | Path],
        *,
        ports: bool = True,
        docs: bool = False,
    ) -> MapResult:
        if not paths:
            raise ArcUsageError("map requires at least one path")
        args: list[str] = ["show"]
        args.extend(self._relativize(p) for p in paths)
        if ports:
            args.append("--ports")
        if docs:
            args.append("--docs")
        rc, payload, raw = self._run_json(args)
        if not bool(payload.get("ok", False)) or rc != 0:
            msg = _extract_error_message(payload, (), raw)
            raise ArcCheckError(msg, exit_code=rc or 1, raw=raw)
        raw_files = payload.get("files")
        entries: list[MapEntry] = []
        if isinstance(raw_files, list):
            for item in raw_files:
                if not isinstance(item, dict):
                    continue
                entries.append(
                    MapEntry(
                        file=str(item.get("file", "")),
                        docs=_as_str_tuple(item.get("docs")),
                        deps=_as_str_tuple(item.get("deps")),
                        ports=_as_str_tuple(item.get("ports")),
                        unsourced=_as_str_tuple(item.get("unsourced")),
                        outline=_as_str_tuple(item.get("outline")),
                    )
                )
        return MapResult(ok=True, files=tuple(entries), raw=payload)

    def show(
        self,
        symbol: str,
        path: str | Path,
        *,
        sig: bool = True,
        docs: bool = True,
        provenance: bool = True,
    ) -> ShowResult:
        if not symbol.strip():
            raise ArcUsageError("show requires a non-empty symbol")
        args: list[str] = ["show", symbol, self._relativize(path)]
        if sig:
            args.append("--sig")
        if docs:
            args.append("--docs")
        if provenance:
            args.append("--provenance")
        rc, payload, raw = self._run_json(args)
        if not bool(payload.get("ok", False)) or rc != 0:
            msg = _extract_error_message(payload, (), raw)
            raise ArcCheckError(msg, exit_code=rc or 1, raw=raw)
        return ShowResult(
            ok=True,
            symbol=str(payload.get("symbol", symbol)),
            kind=str(payload.get("kind", "")),
            file=str(payload.get("file", "")),
            params=int(payload.get("params", 0)),
            ports=_as_str_tuple(payload.get("ports")),
            provenance=_as_str_tuple(payload.get("provenance")),
            docs=_as_str_tuple(payload.get("docs")),
            norm_refs=int(payload.get("norm_refs", 0)),
            raw=payload,
        )

    def emit(
        self,
        path: str | Path,
        views: Sequence[str],
        out_dir: str | Path,
        *,
        profile: str | None = None,
    ) -> EmitResult:
        if not views:
            raise ArcUsageError("emit requires at least one view")
        rel_path = self._relativize(path)
        rel_out = self._relativize(out_dir)
        out_abs = self._cwd / rel_out if not Path(rel_out).is_absolute() else Path(rel_out)
        out_abs.mkdir(parents=True, exist_ok=True)
        args: list[str] = [
            "build",
            rel_path,
            "--emit",
            ",".join(views),
            "-o",
            rel_out,
        ]
        if profile is not None:
            args.extend(["--profile", profile])
        rc, payload, raw = self._run_json(args)
        if not bool(payload.get("ok", False)) or rc != 0:
            msg = _extract_error_message(payload, (), raw)
            raise ArcCheckError(msg, exit_code=rc or 1, raw=raw)
        raw_artifacts = payload.get("artifacts")
        artifacts: list[EmittedFile] = []
        if isinstance(raw_artifacts, list):
            for item in raw_artifacts:
                if not isinstance(item, dict):
                    continue
                art_rel = str(item.get("path", ""))
                art_abs = (
                    self._cwd / art_rel if not Path(art_rel).is_absolute() else Path(art_rel)
                )
                sha256_hex = _sha256_file(art_abs) if art_abs.is_file() else ""
                artifacts.append(
                    EmittedFile(
                        path=art_abs,
                        rel_path=art_rel,
                        bytes=int(item.get("bytes", 0)),
                        sha256=sha256_hex,
                        blake3=str(item.get("blake3", "")),
                    )
                )
        return EmitResult(
            ok=True,
            profile=str(payload.get("profile", "dev")),
            world_digest=str(payload.get("world_digest", "")),
            artifacts=tuple(artifacts),
            raw=payload,
        )

    def emit_dxf_bytes(self, path: str | Path, out_dir: str | Path) -> bytes:
        result = self.emit(path, ["dxf"], out_dir)
        dxf_file = result.by_suffix(".dxf")
        if dxf_file is None:
            raise ArcError("arc build did not emit a .dxf artifact")
        return dxf_file.path.read_bytes()

    def open_ezdxf(self, dxf_path: str | Path) -> Any:
        try:
            import ezdxf
        except ImportError as exc:
            raise ArcError(
                "ezdxf is not installed; install arc-sdk[cad] to open DXF documents"
            ) from exc
        resolved = Path(dxf_path)
        if not resolved.is_absolute():
            resolved = self._cwd / resolved
        return ezdxf.readfile(str(resolved))

    def sweep_check(
        self,
        template_fn: Callable[[float], str],
        values: Iterable[float],
    ) -> tuple[SweepPoint, ...]:
        results: list[SweepPoint] = []
        for raw_val in values:
            val = float(raw_val)
            source = template_fn(val)
            try:
                res = self.check_source(source)
                unit = res.units[0] if res.units else None
                results.append(
                    SweepPoint(
                        value=val,
                        ok=True,
                        seal_id=unit.seal_id if unit else None,
                        body_id=unit.body_id if unit else None,
                        file_digest=unit.file_digest if unit else None,
                        lint_warnings=unit.lint_warnings if unit else 0,
                    )
                )
            except ArcCheckError as exc:
                results.append(SweepPoint(value=val, ok=False, error=str(exc)))
        return tuple(results)
