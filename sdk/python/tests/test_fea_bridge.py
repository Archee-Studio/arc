from __future__ import annotations

import math
import unittest

from arc_sdk import parse_calculix_frd, preflight_calculix_inp

EXPECTED_NOT_CHECKED = [
    "fatigue (cyclic S-N life)",
    "thermal expansion and steady-state heat transfer",
    "linear and nonlinear buckling",
    "post-yield plasticity",
    "nonlinear contact and bolt preload",
]

VALID_INP = """** C45 steel shaft block
*HEADING
c45_unit_block
*NODE, NSET=NALL
1, 0.0, 0.0, 0.0
2, 0.01, 0.0, 0.0
3, 0.0, 0.01, 0.0
4, 0.0, 0.0, 0.01
*ELEMENT, TYPE=C3D4, ELSET=EALL
1, 1, 2, 3, 4
*SOLID SECTION, ELSET=EALL, MATERIAL=C45_STEEL
*MATERIAL, NAME=C45_STEEL
*ELASTIC
2.1e11, 0.3
*BOUNDARY
1, 1, 3
*STEP
*STATIC
*CLOAD
2, 1, 100.0
2, 2, -50.0
*NODE FILE
U
*EL FILE
S
*END STEP
"""


def _expected_vm(
    sxx: float, syy: float, szz: float, sxy: float, syz: float, sxz: float
) -> float:
    return math.sqrt(
        0.5 * ((sxx - syy) ** 2 + (syy - szz) ** 2 + (szz - sxx) ** 2)
        + 3.0 * (sxy**2 + syz**2 + sxz**2)
    )


class TestFeaBridge(unittest.TestCase):
    def test_preflight_valid_inp(self) -> None:
        result = preflight_calculix_inp(VALID_INP)
        self.assertTrue(result["valid"], msg=result["issues"])
        self.assertEqual(result["node_count"], 4)
        self.assertEqual(result["element_count"], 1)
        self.assertEqual(result["load_count"], 2)
        self.assertEqual(result["boundary_count"], 1)
        self.assertEqual(result["material_count"], 1)
        self.assertEqual(result["issues"], [])

    def test_preflight_empty_inp(self) -> None:
        result = preflight_calculix_inp("   \n")
        self.assertFalse(result["valid"])
        self.assertEqual(result["node_count"], 0)
        self.assertEqual(result["element_count"], 0)
        self.assertEqual(result["load_count"], 0)
        self.assertTrue(result["issues"])

    def test_preflight_missing_keywords_and_bad_order(self) -> None:
        incomplete = """
*NODE
1, 0.0, 0.0, 0.0
*STATIC
*END STEP
"""
        result = preflight_calculix_inp(incomplete)
        self.assertFalse(result["valid"])
        joined = "\n".join(result["issues"])
        for kw in ("*ELEMENT", "*MATERIAL", "*ELASTIC", "*BOUNDARY", "*STEP"):
            self.assertIn(kw, joined)
        self.assertIn("outside *STEP", joined)
        self.assertIn("without matching *STEP", joined)

    def test_preflight_rejects_bad_elastic_and_unclosed_step(self) -> None:
        bad = VALID_INP.replace("2.1e11, 0.3", "-10.0, 0.6").replace("*END STEP\n", "")
        result = preflight_calculix_inp(bad)
        self.assertFalse(result["valid"])
        joined = "\n".join(result["issues"])
        self.assertIn("Young's modulus", joined)
        self.assertIn("Poisson ratio", joined)
        self.assertIn("unclosed *STEP", joined)

    def test_preflight_rejects_non_string(self) -> None:
        with self.assertRaises(ValueError):
            preflight_calculix_inp(None)  # type: ignore[arg-type]

    def test_parse_frd_exact_vm_sf_and_adjacent_negatives(self) -> None:
        sxx, syy, szz, sxy, syz, sxz = 120.0e6, -30.0e6, 10.0e6, 40.0e6, -15.0e6, -20.0e6
        expected_vm_mpa = _expected_vm(sxx, syy, szz, sxy, syz, sxz) * 1e-6
        yield_mpa = 350.0
        expected_sf = yield_mpa / expected_vm_mpa

        frd = (
            "    1C\n"
            " -4  DISP        4    1\n"
            " -5  D1          1    2    1    0\n"
            " -5  D2          1    2    2    0\n"
            " -5  D3          1    2    3    0\n"
            " -1         1 0.00000E+00 0.00000E+00 0.00000E+00\n"
            " -1         2 3.00000E-04-4.00000E-04-1.20000E-03\n"
            " -3\n"
            " -4  STRESS      6    1\n"
            " -1         1 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00\n"
            f" -1         2{sxx:12.5E}{syy:12.5E}{szz:12.5E}{sxy:12.5E}{syz:12.5E}{sxz:12.5E}\n"
            " -3\n"
            "9999\n"
        )
        report = parse_calculix_frd(frd, yield_mpa)
        expected_deflection_mm = math.sqrt(0.3**2 + 0.4**2 + 1.2**2)
        self.assertAlmostEqual(report["max_deflection_mm"], expected_deflection_mm, places=9)
        self.assertAlmostEqual(report["max_deflection_m"], expected_deflection_mm * 1e-3, places=12)
        self.assertAlmostEqual(report["peak_von_mises_mpa"], expected_vm_mpa, places=3)
        self.assertAlmostEqual(report["safety_factor"], expected_sf, places=4)
        self.assertTrue(report["passed_yield"])
        self.assertEqual(report["disp_node_count"], 2)
        self.assertEqual(report["stress_node_count"], 2)
        self.assertEqual(report["not_checked"], EXPECTED_NOT_CHECKED)

        failed = parse_calculix_frd(frd, 100.0)
        self.assertFalse(failed["passed_yield"])
        self.assertAlmostEqual(failed["safety_factor"], 100.0 / expected_vm_mpa, places=4)
        self.assertEqual(failed["not_checked"], EXPECTED_NOT_CHECKED)

    def test_parse_frd_zero_stress_has_infinite_sf(self) -> None:
        frd = (
            " -4  DISP        4    1\n"
            " -1         1 0.00000E+00 0.00000E+00 0.00000E+00\n"
            " -3\n"
            " -4  STRESS      6    1\n"
            " -1         1 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00 0.00000E+00\n"
            " -3\n9999\n"
        )
        report = parse_calculix_frd(frd, 250.0)
        self.assertEqual(report["peak_von_mises_mpa"], 0.0)
        self.assertTrue(math.isinf(report["safety_factor"]))
        self.assertTrue(report["passed_yield"])
        self.assertEqual(report["not_checked"], EXPECTED_NOT_CHECKED)

    def test_parse_frd_handles_fortran_d_exponents(self) -> None:
        frd = (
            " -4  DISP        4    1\n"
            " -1         1 3.00000D-04-4.00000d-04 0.00000D+00\n"
            " -3\n"
            " -4  STRESS      6    1\n"
            " -1         1 1.00000D+08-2.00000d+07 0.00000D+00 0.00000D+00 0.00000D+00 0.00000D+00\n"
            " -3\n9999\n"
        )
        report = parse_calculix_frd(frd, 250.0)
        self.assertAlmostEqual(report["max_deflection_mm"], 0.5, places=9)
        expected_vm_mpa = _expected_vm(1.0e8, -2.0e7, 0.0, 0.0, 0.0, 0.0) * 1e-6
        self.assertAlmostEqual(report["peak_von_mises_mpa"], expected_vm_mpa, places=3)

    def test_parse_frd_avoids_overflow_on_large_displacement(self) -> None:
        frd = (
            " -4  DISP        4    1\n"
            " -1         1 3.00000E+200 4.00000E+200 0.00000E+00\n"
            " -3\n"
            " -4  STRESS      6    1\n"
            " -1         1 0.0 0.0 0.0 0.0 0.0 0.0\n"
            " -3\n9999\n"
        )
        report = parse_calculix_frd(frd, 250.0)
        self.assertAlmostEqual(report["max_deflection_m"] / 5.0e200, 1.0, places=12)

    def test_parse_frd_rejects_invalid_inputs_and_missing_blocks(self) -> None:
        with self.assertRaises(ValueError):
            parse_calculix_frd("", 250.0)
        with self.assertRaises(ValueError):
            parse_calculix_frd(" -4  DISP\n -1 1 0 0 0\n -3\n", 250.0)
        with self.assertRaises(ValueError):
            parse_calculix_frd(" -4  STRESS\n -1 1 0 0 0 0 0 0\n -3\n", 250.0)
        valid_minimal = (
            " -4  DISP\n -1 1 0.0 0.0 0.0\n -3\n"
            " -4  STRESS\n -1 1 0.0 0.0 0.0 0.0 0.0 0.0\n -3\n"
        )
        with self.assertRaises(ValueError):
            parse_calculix_frd(valid_minimal, 0.0)
        with self.assertRaises(ValueError):
            parse_calculix_frd(valid_minimal, float("nan"))
        with self.assertRaises(ValueError):
            parse_calculix_frd(valid_minimal, True)  # type: ignore[arg-type]


if __name__ == "__main__":
    unittest.main()
