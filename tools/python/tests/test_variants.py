import unittest
from concurrent.futures import ThreadPoolExecutor
from fractions import Fraction
from pathlib import Path
from random import Random
from string import ascii_lowercase
from tempfile import TemporaryDirectory

import numpy as np
from topics import topics

from archee import arc


class VariationTest(unittest.TestCase):
    def test_perturbations(self) -> None:
        with TemporaryDirectory() as folder:
            for case in topics():
                with self.subTest(topic=case.name):
                    file, rule = case.write(Path(folder))
                    design = arc.read(file, rules=rule)
                    rows = []
                    for seed in range(10):
                        rng = Random(f"{case.key}/{seed}")
                        row = case.numbers(Fraction(1))
                        for key in ascii_lowercase[: len(case.fields)]:
                            row[key] *= Fraction(rng.randrange(9800, 10201), 10000)
                        rows.append(row)
                    expected = [case.solve(row) for row in rows]
                    inputs: dict[str, arc.Column] = {
                        field.name: (
                            np.array([float(row[k]) for row in rows]),
                            field.unit,
                        )
                        for k, field in zip(ascii_lowercase, case.fields)
                    }
                    request = dict(reversed(list(inputs.items())))
                    result = design.evaluate_batch(
                        request, outputs={"response": case.unit}
                    )
                    np.testing.assert_allclose(
                        result.outputs[0].values,
                        [float(v) for v in expected],
                        rtol=1e-10,
                        atol=1e-11,
                    )
                    np.testing.assert_array_equal(
                        result.passed, [v <= case.limit for v in expected]
                    )

    def test_shared_design(self) -> None:
        with TemporaryDirectory() as folder:
            file = Path(folder, "plate.arcl")
            file.write_text(
                "arc 0.1.0\npart plate {\n in size = 10 mm\n in width = 20 mm\n area = size * width\n}\n"
            )
            design = arc.read(file)

            def run(i: int) -> float:
                candidate = design.with_params(width=(i, "cm"))
                batch = candidate.evaluate_batch(
                    {"plate.size": (np.array([30, 15], dtype=">f8"), "mm")},
                    outputs={"area": "mm^2"},
                )
                return float(batch.outputs[0].values[1])

            with ThreadPoolExecutor(max_workers=4) as pool:
                values = list(pool.map(run, range(1, 17), timeout=60))
            np.testing.assert_allclose(values, np.arange(1, 17) * 150)
            self.assertEqual(design.value("area", "mm^2"), 200)
            with self.assertRaisesRegex(arc.ArcError, "duplicate"):
                design.with_params(size=(10, "mm")).evaluate_batch(
                    {"plate.size": ([40, 50], "mm")}
                )

    def test_catalog(self) -> None:
        import pint
        import polars as pl

        with TemporaryDirectory() as folder:
            part = Path(folder, "drive.arcl")
            rule = part.with_suffix(".arql")
            part.write_text("""arc 0.1.0
part drive {
  in diameter = 20 mm
  in torque = 80 Nm
  shear = 16 * torque / (3.141592653589793 * diameter * diameter * diameter)
  shaft = cylinder { d = diameter, length = 120 mm }
}
""")
            rule.write_text("""arc 0.1.0
rule budget {
  for s in drive
  check s.shear <= 60 MPa
  say "above example stress budget"
}
""")
            model = arc.read(part, rules=rule)
            diameters, loads = np.meshgrid([16, 20, 25, 30], [80, 120, 180])
            torque = pint.UnitRegistry().Quantity(loads.ravel(), "N*m")
            batch = model.evaluate_batch(
                {
                    "diameter": (diameters.ravel(), "mm"),
                    "torque": arc.from_pint(torque, "Nmm"),
                },
                outputs={"shear": "MPa"},
            )
            table = batch.to_polars()
            sizes = (
                table.group_by("in.diameter [mm]")
                .agg(pl.col("passed").all(), pl.col("out.shear [MPa]").max())
                .filter(pl.col("passed"))
                .sort("in.diameter [mm]")
            )
            self.assertEqual(sizes["in.diameter [mm]"].to_list(), [25, 30])
            selected = model.with_params(
                diameter=(sizes.item(0, 0), "mm"), torque=(180, "Nm")
            )
            self.assertTrue(selected.verify().passed)
            self.assertAlmostEqual(selected.value("shear", "MPa"), sizes.item(0, 2))
            self.assertFalse(selected.dxf().audit().errors)
            self.assertTrue(selected.report_pdf().startswith(b"%PDF"))
            self.assertFalse(
                model.with_params(diameter=(20, "mm"), torque=(180, "Nm"))
                .verify()
                .passed
            )
