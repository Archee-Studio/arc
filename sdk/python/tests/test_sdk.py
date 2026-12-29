from __future__ import annotations

import shutil
import unittest
import uuid
from pathlib import Path

from arc_sdk import (
    ArcCheckError,
    ArcClient,
    ArcError,
    ArcUsageError,
    NormRef,
    __version__,
)

REPO_ROOT = Path(__file__).resolve().parents[3]
ARC_BIN = REPO_ROOT / "target" / "debug" / "arc"
GEAR = "std/mcad/drives/gear.arcl"
FLANGE = "std/kits/gearbox/golden_gear.arcl"
PUMP_SNIPPET = """arcl 0.1.0

pub trait CryoLOX {
    temp: Temp
}

pub port Duct {
    domain: Fluid,
    dir: In,
    effort: Pressure,
    flow: MassFlow,
}

pub port Rotational {
    domain: Mechanical,
    dir: In,
    effort: Torque,
    flow: AngularVelocity,
}

/// First-stage axial inducer for LOX suction feed.
pub part Inducer(
    flow: MassFlow = 42 kg/s given "engine cycle deck",
    p_in: Pressure = 0.45 MPa per "NASA-STD-5012B:2019#4.2",
    p_out: Pressure = 2.1 MPa per "NASA-STD-5012B:2019#4.2",
    speed: AngularVelocity = 3351 rad/s given "shaft spec",
) needs { CryoLOX } {
    port suction: Duct
    port discharge: Duct
    port drive: Rotational
    invariant flow > 0 kg/s, "positive flow"
}

pub part ShaftSealAssembly(
    delta_p: Pressure = 14 MPa assumed "purge barrier differential",
) needs { CryoLOX } {
    port shaft_port: Rotational
    invariant delta_p > 0 MPa, "positive delta_p"
}
"""
PUMP_REL = f".arc_sdk_pump_{uuid.uuid4().hex}.arcl"


class TestArcSdk(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.client = ArcClient(arc_bin=ARC_BIN, cwd=REPO_ROOT)
        cls.pump_path = REPO_ROOT / PUMP_REL
        cls.addClassCleanup(cls.pump_path.unlink, missing_ok=True)
        cls.pump_path.write_text(PUMP_SNIPPET, encoding="utf-8")

    def test_version_and_norm_ref(self) -> None:
        self.assertEqual(__version__, "0.1.0")
        self.assertEqual(self.client.version(), "0.1.0")
        iso = NormRef.parse("ISO 286-2:2010#Table-1")
        self.assertEqual(iso.body, "ISO")
        self.assertEqual(iso.code, "286-2")
        self.assertEqual(iso.edition, "2010")
        self.assertEqual(iso.clause, "Table-1")
        self.assertTrue(iso.is_dated)
        self.assertEqual(iso.format(), "ISO 286-2:2010#Table-1")
        tcvn = NormRef.parse("TCVN 5575:2012#7.4.1")
        self.assertEqual(tcvn.body, "TCVN")
        self.assertEqual(tcvn.code, "5575")
        self.assertEqual(tcvn.edition, "2012")
        self.assertEqual(tcvn.clause, "7.4.1")
        with self.assertRaises(ValueError):
            NormRef.parse("INVALID")

    def test_check_valid_and_bad_si8_unit(self) -> None:
        pump_pkg = self.pump_path.stem
        res = self.client.check([PUMP_REL, GEAR])
        self.assertTrue(res.ok)
        self.assertEqual(len(res.units), 2)
        by_pkg = {u.package: u for u in res.units}
        self.assertIn(pump_pkg, by_pkg)
        self.assertIn("gear", by_pkg)
        self.assertEqual(by_pkg[pump_pkg].air_version, "0.1.0")
        self.assertEqual(by_pkg["gear"].lint_errors, 0)
        self.assertIsNotNone(by_pkg["gear"].seal_id)
        self.assertIsNotNone(by_pkg["gear"].body_id)

        bad_source = (
            "arcl 0.1.0\n\n"
            "pub part BadUnit() {\n"
            "    let length_bad: Length = 10 s\n"
            "}\n"
        )
        with self.assertRaises(ArcCheckError) as ctx:
            self.client.check_source(bad_source, filename="bad_unit.arcl")
        self.assertIn("dimension mismatch", str(ctx.exception))
        self.assertEqual(len(ctx.exception.units), 1)
        self.assertFalse(ctx.exception.units[0].ok)

        with self.assertRaises(ArcUsageError):
            self.client.check([])

    def test_lint_map_show_and_fmt_check(self) -> None:
        gear_lint = self.client.lint([GEAR], strict_release=True)
        self.assertTrue(gear_lint.ok)
        self.assertEqual(gear_lint.errors, 0)

        pump_lint = self.client.lint([PUMP_REL], strict_release=True)
        self.assertFalse(pump_lint.ok)
        self.assertGreater(pump_lint.errors, 0)
        self.assertTrue(any(f.rule == "ARC-L002" for f in pump_lint.findings))

        mapped = self.client.map([PUMP_REL], ports=True, assumptions=True, docs=False)
        self.assertTrue(mapped.ok)
        self.assertEqual(len(mapped.files), 1)
        entry = mapped.files[0]
        self.assertIn("Inducer.suction:Duct", entry.ports)
        self.assertIn("ShaftSealAssembly.delta_p", entry.assumptions)

        shown = self.client.show("Inducer", PUMP_REL, sig=True, docs=True, provenance=True)
        self.assertTrue(shown.ok)
        self.assertEqual(shown.symbol, "Inducer")
        self.assertEqual(shown.kind, "part")
        self.assertEqual(shown.params, 4)
        self.assertIn("Inducer.drive:Rotational", shown.ports)
        self.assertGreater(shown.norm_refs, 0)

        fmt_res = self.client.fmt([PUMP_REL], check=True)
        self.assertIn("check", fmt_res)
        self.assertTrue(fmt_res["check"])

    def test_emit_views_and_dxf_bytes(self) -> None:
        out_dir = REPO_ROOT / f".arc_sdk_test_{uuid.uuid4().hex}"
        try:
            res = self.client.emit(
                FLANGE,
                views=["ir", "bom", "svg", "dxf", "glb", "step"],
                out_dir=out_dir,
            )
            self.assertTrue(res.ok)
            self.assertTrue(res.world_digest)
            for suffix in (".air", ".csv", ".json", ".svg", ".dxf", ".glb", ".step"):
                item = res.by_suffix(suffix)
                self.assertIsNotNone(item, f"missing artifact with suffix {suffix}")
                assert item is not None
                self.assertTrue(item.path.is_file())
                self.assertGreater(item.bytes, 0)
                self.assertEqual(len(item.sha256), 64)
                self.assertEqual(len(item.blake3), 64)

            dxf_art = res.by_suffix(".dxf")
            svg_art = res.by_suffix(".svg")
            glb_art = res.by_suffix(".glb")
            assert dxf_art is not None and svg_art is not None and glb_art is not None

            dxf_text = dxf_art.path.read_text(encoding="utf-8")
            self.assertIn("ENTITIES", dxf_text)
            self.assertIn("EOF", dxf_text)

            svg_text = svg_art.path.read_text(encoding="utf-8")
            self.assertIn("<svg", svg_text)

            glb_bytes = glb_art.path.read_bytes()
            self.assertTrue(glb_bytes.startswith(b"glTF"))

            dxf_only_dir = out_dir / "dxf_only"
            raw_dxf = self.client.emit_dxf_bytes(FLANGE, dxf_only_dir)
            self.assertIn(b"ENTITIES", raw_dxf)
            self.assertIn(b"EOF", raw_dxf)

            dxf_only_path = next(dxf_only_dir.glob("*.dxf"))
            try:
                import ezdxf
            except ImportError:
                with self.assertRaises(ArcError) as ctx:
                    self.client.open_ezdxf(dxf_only_path)
                self.assertIn("cad", str(ctx.exception))
            else:
                self.assertIsNotNone(ezdxf)
                doc = self.client.open_ezdxf(dxf_only_path)
                self.assertGreaterEqual(len(list(doc.modelspace())), 1)

            with self.assertRaises(ArcCheckError) as pump_ctx:
                self.client.emit(PUMP_REL, views=["ir"], out_dir=out_dir / "pump_err")
            self.assertIn("CryoLOX", str(pump_ctx.exception))
        finally:
            shutil.rmtree(out_dir, ignore_errors=True)

    def test_sweep_check_five_wall_thickness_points(self) -> None:
        def make_shell(wall_mm: float) -> str:
            return (
                "arcl 0.1.0\n\n"
                "pub type ShellWall = Length where self >= 2.0 mm\n\n"
                "pub part PressureShell(\n"
                f"    wall: ShellWall = {wall_mm:.1f} mm given \"parametric sweep\",\n"
                ") {\n"
                "    invariant wall >= 2.0 mm\n"
                "}\n"
            )

        points = self.client.sweep_check(make_shell, [2.0, 3.5, 5.0, 7.5, 10.0])
        self.assertEqual(len(points), 5)
        for pt, expected in zip(points, [2.0, 3.5, 5.0, 7.5, 10.0], strict=True):
            self.assertEqual(pt.value, expected)
            self.assertTrue(pt.ok, f"sweep failed for {expected}: {pt.error}")
            self.assertIsNotNone(pt.seal_id)
            self.assertIsNotNone(pt.body_id)
            self.assertIsNotNone(pt.file_digest)
        self.assertEqual(len({p.file_digest for p in points}), 5)

    def test_parse_json_payload_skips_non_json_braces(self) -> None:
        from arc_sdk.client import _parse_json_payload

        payload = _parse_json_payload(
            "warning: unresolved {CryoLOX} trait\n{\"ok\": true, \"count\": 2}\n",
            "",
        )
        self.assertEqual(payload, {"ok": True, "count": 2})

    def test_parse_check_units_preserves_json_null_as_none(self) -> None:
        from arc_sdk.client import _parse_check_units

        units = _parse_check_units(
            {
                "units": [
                    {
                        "file": "a.arcl",
                        "ok": False,
                        "package": None,
                        "air_version": None,
                        "seal_id": None,
                        "body_id": None,
                        "file_digest": None,
                        "error": None,
                    }
                ]
            }
        )
        self.assertEqual(len(units), 1)
        u = units[0]
        self.assertIsNone(u.package)
        self.assertIsNone(u.air_version)
        self.assertIsNone(u.seal_id)
        self.assertIsNone(u.body_id)
        self.assertIsNone(u.file_digest)
        self.assertIsNone(u.error)


if __name__ == "__main__":
    unittest.main()
