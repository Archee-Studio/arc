from fractions import Fraction
from io import BytesIO, StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

import ezdxf
import numpy as np
import pint
import sympy as sp
from matplotlib.figure import Figure
from scipy.optimize import brentq
from shapely import LineString
from topics import topics

from archee import arc


class ExchangeTest(TestCase):
    def test_exchange(self) -> None:
        units = pint.UnitRegistry()
        scale = (Fraction(9, 10), Fraction(1), Fraction(11, 10))
        with TemporaryDirectory() as folder:
            for case in topics():
                with self.subTest(topic=case.name):
                    part, rule = case.write(Path(folder))
                    model = arc.read(part, rules=[rule])
                    field = case.fields[0]
                    magnitudes = [float(case.numbers(f)["a"]) for f in scale]
                    quantity = units.Quantity(magnitudes, arc.pint_unit(field.unit))
                    values = arc.from_pint(quantity.to_base_units(), field.unit)
                    sampled = model.evaluate_batch(
                        {field.name: values}, outputs={"response": case.unit}
                    )
                    table = sampled.to_polars()
                    xs = table["in." + sampled.inputs[0].label].to_numpy()
                    ys = table["out." + sampled.outputs[0].label].to_numpy()
                    target = float(case.limit)
                    crossing = brentq(
                        lambda x: float(np.interp(x, xs, ys)) - target,
                        float(xs[0]),
                        float(xs[-1]),
                    )
                    self.assertLess(xs[0], crossing)
                    self.assertLess(crossing, xs[-1])
                    left = 0 if crossing < xs[1] else 1
                    x0, x1 = (sp.Rational(float(v)) for v in xs[left : left + 2])
                    y0, y1 = (sp.Rational(float(v)) for v in ys[left : left + 2])
                    x = sp.Symbol("x")
                    inverse = sp.solve(
                        y0 + (x - x0) * (y1 - y0) / (x1 - x0) - sp.Rational(target), x
                    )
                    self.assertAlmostEqual(
                        crossing,
                        float(inverse[0]),
                        delta=max(1e-10, abs(crossing) * 1e-10),
                    )
                    points = np.column_stack((xs, ys))
                    doc = ezdxf.new()
                    doc.modelspace().add_lwpolyline(points)
                    stream = StringIO()
                    doc.write(stream)
                    stream.seek(0)
                    recovered = (
                        ezdxf.read(stream).modelspace().query("LWPOLYLINE").first
                    )
                    curve = LineString(recovered.get_points("xy"))
                    self.assertTrue(curve.equals_exact(LineString(points), 1e-9))
                    fig = Figure(figsize=(3, 2))
                    ax = fig.subplots()
                    ax.plot(xs, ys)
                    ax.axhline(target)
                    ax.set(xlabel=field.name, ylabel=case.unit, title=case.name)
                    png = BytesIO()
                    fig.savefig(png, format="png")
                    self.assertTrue(png.getvalue().startswith(b"\x89PNG"))
                    fig.clear()
                    if case.profile != "-":
                        drawing = model.dxf()
                        self.assertGreater(len(drawing.modelspace()), 0)
                        self.assertFalse(drawing.audit().errors)
                    pdf = model.report_pdf()
                    self.assertTrue(pdf.startswith(b"%PDF") and b"%%EOF" in pdf[-64:])
