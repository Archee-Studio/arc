import unittest
from fractions import Fraction
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from topics import Topic, topics

from archee import arc


class StudyTest(unittest.TestCase):
    def check_topic(self, case: Topic, root: Path) -> None:
        part, rule = case.write(root)
        design = arc.read(part, rules=[rule])
        field = case.fields[0]
        scale = (Fraction(9, 10), Fraction(1), Fraction(11, 10))
        expected = [case.expected(f) for f in scale]
        mask = [y <= case.limit for y in expected]
        self.assertEqual(set(mask), {True, False})
        values = np.array([float(case.numbers(f)["a"]) for f in scale])
        result = design.evaluate_batch(
            {field.name: (values, field.unit)}, outputs={"response": case.unit}
        )
        np.testing.assert_allclose(
            result.outputs[0].values,
            [float(y) for y in expected],
            rtol=1e-10,
            atol=1e-12,
        )
        np.testing.assert_array_equal(result.passed, mask)
        individual = tuple(
            design.with_params(**{field.name: (float(v), field.unit)}).verify()
            for v in values
        )
        np.testing.assert_array_equal(result.passed, [v.passed for v in individual])
        np.testing.assert_array_equal(
            result.unchecked, [v.unchecked for v in individual]
        )
        failed = individual[mask.index(False)]
        self.assertTrue(
            any(p.file == str(rule) and p.line == 5 for p in failed.problems)
        )
        self.assertTrue(design.verify().passed)
        self.assertAlmostEqual(
            design.value("response", case.unit),
            float(expected[1]),
            delta=max(1e-12, abs(float(expected[1])) * 1e-10),
        )

    def test_topics(self) -> None:
        cases = topics()
        self.assertEqual(len(cases), 100)
        self.assertEqual(len({case.key for case in cases}), 100)
        with TemporaryDirectory() as folder:
            for case in cases:
                with self.subTest(topic=case.name):
                    self.check_topic(case, Path(folder))
