import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np

from archee import arc

SHAFT = """arc 0.1.0

part shaft {
  in d = 40 mm
  in length = 100 mm
  radius = d / 2
  bar = cylinder { d = d, length = length }
}
"""
FIT = """arc 0.1.0

rule fit {
  for s in shaft
  check s.d <= 40 mm
  say "the bearing accepts 40 mm at most"
}
"""


class DesignTest(unittest.TestCase):
    def setUp(self) -> None:
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.file = Path(temp.name, "shaft.arcl")
        self.rule = Path(temp.name, "fit.arql")
        self.file.write_text(SHAFT)
        self.rule.write_text(FIT)
        self.shaft = arc.read(self.file, rules=[self.rule])

    def test_cli(self) -> None:
        for d in (39, 40, 41):
            report = self.shaft.with_params(d=(d, "mm")).verify()
            result = subprocess.run(
                [
                    "arc",
                    "verify",
                    str(self.file),
                    str(self.rule),
                    "--params",
                    "-",
                    "--full",
                    "--json",
                ],
                input=f'{{"d":"{d} mm"}}',
                text=True,
                capture_output=True,
                timeout=30,
                check=False,
            )
            self.assertEqual(result.returncode, int(not report.passed), result.stderr)
            self.assertEqual(report.json.strip(), result.stdout.strip())
        self.assertEqual(report.problems[0].line, 5)
        self.assertEqual(report.problems[0].file, str(self.rule))
        self.assertGreater(report.unchecked, 0)

    def test_rules(self) -> None:
        self.assertTrue(arc.verify(self.file, rules=str(self.rule)).passed)
        self.rule.write_text(FIT.replace("40 mm", "39 mm"))
        self.assertTrue(self.shaft.verify().passed)
        self.assertFalse(arc.verify(self.shaft, rules=self.rule).passed)
        self.rule.write_text("not a rule")
        with self.assertRaises(ValueError):
            arc.read(self.file, rules=self.rule)

    def test_snapshot(self) -> None:
        self.file.write_text("broken")
        chosen = self.shaft.with_params(length=(0.2, "m")).with_params(d=(41, "mm"))
        self.assertEqual(chosen.value("shaft.length", "mm"), 200)
        self.assertEqual(self.shaft.value("radius", "mm"), 20)
        self.assertFalse(arc.verify(chosen, rules=[self.rule]).passed)
        self.assertTrue(arc.verify(self.shaft).passed)
        self.rule.unlink()
        self.assertFalse(chosen.verify().passed)
        with self.assertRaises(ValueError):
            arc.read(self.file)

    def test_precision(self) -> None:
        masked = np.ma.array([10.0, 20.0], mask=[False, True])
        for invalid in (
            masked,
            [1.0, 2**53 + 1],
            np.array([2**63 - 1], dtype=np.int64),
            np.array([2**53 + 1], dtype=np.uint64),
            np.array([2**64 - 1], dtype=np.uint64),
        ):
            with self.assertRaises(ValueError):
                self.shaft.evaluate_batch({"d": (invalid, "mm")})

    def test_ownership(self) -> None:
        source = np.array([12.0, 24.0])
        batch = self.shaft.evaluate_batch(
            {"d": (source, "mm")}, outputs={"radius": "mm"}
        )
        source[0] = 9.0
        self.assertEqual(batch.inputs[0].values[0], 12.0)
        for array in (
            batch.inputs[0].values,
            batch.outputs[0].values,
            batch.passed,
            batch.unchecked,
        ):
            with self.assertRaises(ValueError):
                array[0] = 0

    def test_rows(self) -> None:
        study = self.shaft.evaluate_batch(
            {"d": (np.arange(39, 42)[::-1], "mm"), "length": (0.2, "m")},
            outputs={"shaft.radius": "mm", "bar.length": "mm"},
        )
        np.testing.assert_array_equal(study.passed, [False, True, True])
        np.testing.assert_allclose(study.outputs[0].values, [20.5, 20, 19.5])
        np.testing.assert_allclose(study.outputs[1].values, [200, 200, 200])
        np.testing.assert_array_equal(
            study.unchecked, [self.shaft.verify().unchecked] * 3
        )
        self.assertEqual(
            study.to_polars()["out.shaft.radius [mm]"].to_list(), [20.5, 20, 19.5]
        )

    def test_diagnostics(self) -> None:
        with self.assertRaises(arc.RowError) as error:
            self.shaft.evaluate_batch({"d": ([0.01, 1e308], "m")})
        self.assertEqual(error.exception.index, 1)
        self.assertIn("non-finite", error.exception.detail)
        with self.assertRaises(arc.ArcError):
            self.shaft.value("d", "N")
        self.assertTrue(self.shaft.verify().passed)

    def test_errors(self) -> None:
        for column in (
            ([], "mm"),
            ([np.nan], "mm"),
            ([1, 2], "N"),
            ([1], ""),
            ([[2]], "mm"),
        ):
            with self.subTest(column=column), self.assertRaises(ValueError):
                self.shaft.evaluate_batch({"d": column})
        with self.assertRaises(ValueError):
            self.shaft.evaluate_batch(
                {"d": ([1, 2], "mm"), "length": ([1, 2, 3], "mm")}
            )
        with self.assertRaisesRegex(ValueError, "row 0"):
            self.shaft.evaluate_batch({"d": ([1], "mm")}, outputs={"radius": "N"})
        with self.assertRaises(ValueError):
            self.shaft.with_params(missing=(20, "mm"))
        with self.assertRaises(ValueError):
            self.shaft.value("d", "N")
        with self.assertRaises(ValueError):
            arc.read(self.file, rules=[self.file.with_suffix(".missing.arql")])
        with self.assertRaisesRegex(ValueError, "arc verify design/"):
            arc.read(self.file.parent)
        with self.assertRaisesRegex(ValueError, "arc verify design/"):
            arc.read(self.file.parent / "Arc.toml")

    def test_drawings(self) -> None:
        doc = self.shaft.dxf()
        self.assertGreater(len(doc.modelspace()), 0)
        self.assertFalse(doc.audit().errors)
        self.assertNotEqual(
            self.shaft.render(), self.shaft.with_params(d=(39, "mm")).render()
        )
        self.assertIn(b"<svg", arc.render(self.shaft, to="svg"))
        self.assertTrue(self.shaft.render("pdf").startswith(b"%PDF"))
        self.assertTrue(self.shaft.report_pdf().startswith(b"%PDF"))
        self.assertIn("bearing", [hit.name for hit in arc.search("bearing")])

    def test_science(self) -> None:
        from io import BytesIO

        import pint
        import sympy
        from matplotlib.figure import Figure
        from scipy.optimize import brentq
        from shapely import Point

        units = pint.UnitRegistry()
        target = (1.75 * units.centimeter).to("mm").magnitude
        diameter = brentq(
            lambda d: (
                self.shaft.with_params(d=(d, "mm")).value("radius", "mm") - target
            ),
            30,
            40,
        )
        chosen = self.shaft.with_params(d=(diameter, "mm"))
        self.assertTrue(chosen.verify().passed)
        radius = chosen.value("radius", "mm")
        disk = Point(0, 0).buffer(radius, quad_segs=128)
        r = sympy.Symbol("r")
        exact = float((sympy.pi * r**2).subs(r, radius))
        self.assertAlmostEqual(disk.area / exact, 1, places=4)
        figure = Figure()
        figure.subplots().plot(*disk.exterior.xy)
        plot = BytesIO()
        figure.savefig(plot, format="png")
        self.assertTrue(plot.getvalue().startswith(b"\x89PNG"))
