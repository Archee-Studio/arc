import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from typing import Any, cast

import ezdxf

from archee import arc

SHAFT = """arc 0.1.0

part shaft {
  in d = 40 mm
  in length = 100 mm
  bar = cylinder { d = d, length = length }
}
"""


class DrawingTest(unittest.TestCase):
    def _ezdxf_doc(self) -> ezdxf.document.Drawing:
        doc = ezdxf.new("R2010")
        msp = doc.modelspace()
        msp.add_line((0, 0), (50, 25))
        msp.add_circle((25, 12.5), radius=10)
        msp.add_text("BRACKET", dxfattribs={"insert": (5, 5), "height": 3.5})
        return doc

    def test_ezdxf_dwg_round_trip(self) -> None:
        doc = self._ezdxf_doc()
        drawing = arc.Drawing.from_ezdxf(doc)
        self.assertEqual(drawing.kind, "dxf")

        dwg_bytes = drawing.to_dwg_bytes()
        self.assertTrue(dwg_bytes.startswith(b"AC10"))

        from_dwg = arc.Drawing.from_bytes(dwg_bytes, "dwg")
        self.assertEqual(arc.Drawing.from_bytes(dwg_bytes).kind, "dwg")
        dxf_bytes = from_dwg.to_dxf_bytes()
        self.assertGreater(len(dxf_bytes), 0)

        recovered = from_dwg.to_ezdxf()
        self.assertEqual(len(list(recovered.modelspace().query("LINE"))), 1)
        self.assertEqual(len(list(recovered.modelspace().query("CIRCLE"))), 1)
        texts = [entity.dxf.text for entity in recovered.modelspace().query("TEXT")]
        self.assertIn("BRACKET", texts)

    def test_open_save_and_snapshot(self) -> None:
        with TemporaryDirectory() as folder:
            dxf_path = Path(folder, "part.dxf")
            dwg_path = Path(folder, "part.dwg")
            source = arc.Drawing.from_ezdxf(self._ezdxf_doc())
            source.save(dxf_path)
            source.save(dwg_path)

            opened_dwg = arc.Drawing.open(dwg_path)
            self.assertEqual(opened_dwg.kind, "dwg")
            dwg_path.unlink()
            self.assertGreater(len(opened_dwg.to_dxf_bytes()), 0)

            opened_dxf = arc.Drawing.open(dxf_path)
            self.assertEqual(opened_dxf.kind, "dxf")
            self.assertTrue(opened_dxf.to_dwg_bytes().startswith(b"AC10"))

    def test_probe_and_review(self) -> None:
        drawing = arc.Drawing.from_bytes(
            arc.Drawing.from_ezdxf(self._ezdxf_doc()).to_dwg_bytes(), "dwg"
        )
        layers = drawing.probe()
        self.assertIsInstance(layers, list)
        self.assertGreater(len(layers), 0)
        self.assertEqual(layers[0]["kind"], "sheet")

        extents = drawing.probe("extents")
        self.assertTrue(any(row.get("kind") == "layout" for row in extents))

        texts = drawing.probe("texts")
        self.assertTrue(any(row.get("text") == "BRACKET" for row in texts))

        summary = drawing.review()
        self.assertIsInstance(summary, dict)
        self.assertIn("findings", summary)
        self.assertIn("checked", summary)
        self.assertIn("unchecked", summary)

        with self.assertRaises(arc.ArcError):
            drawing.probe("unknown")

    def test_design_render_to_dwg_and_ezdxf(self) -> None:
        with TemporaryDirectory() as folder:
            file = Path(folder, "shaft.arcl")
            file.write_text(SHAFT)
            design = arc.read(file)
            dwg_bytes = design.render("dwg")
            self.assertTrue(dwg_bytes.startswith(b"AC10"))
            recovered = arc.Drawing.from_bytes(dwg_bytes, "dwg").to_ezdxf()
            self.assertGreater(len(recovered.modelspace()), 0)
            self.assertIn(b"<svg", design.render("svg"))
            self.assertTrue(design.render("png").startswith(b"\x89PNG"))
            self.assertTrue(design.render("pdf").startswith(b"%PDF"))

    def test_step_model_and_3d_formats(self) -> None:
        with TemporaryDirectory() as folder:
            file = Path(folder, "shaft.arcl")
            file.write_text(SHAFT)
            design = arc.read(file)
            step_bytes = design.render("step")
            self.assertIn(b"ISO-10303-21", step_bytes)
            self.assertGreater(len(design.render("stl")), 0)
            self.assertEqual(design.render("glb")[:4], b"glTF")
            self.assertIn(b"asset", design.render("gltf"))
            self.assertIn(b"<robot", design.render("urdf"))
            self.assertIn(b"<mujoco", design.render("mjcf"))

            step_path = Path(folder, "shaft.step")
            step_path.write_bytes(step_bytes)
            model = arc.StepModel.open(step_path)
            info = model.inspect()
            self.assertIn("schema", info)
            self.assertIn("bounds", info)
            self.assertIn("faces", info)
            self.assertEqual(model.to_glb_bytes()[:4], b"glTF")
            self.assertTrue(model.to_svg().startswith("<svg "))
            self.assertGreater(len(model.clash(model)), 0)

            with self.assertRaises(arc.ArcError):
                arc.StepModel.from_bytes(b"%PDF-1.7").inspect()
            with self.assertRaises(arc.ArcError):
                model.clash(model, allowance=-1.0)

    def test_errors(self) -> None:
        with self.assertRaises(arc.ArcError):
            arc.Drawing.from_bytes(b"%PDF-1.7")
        with self.assertRaises(arc.ArcError):
            arc.Drawing.from_bytes(b"%PDF-1.7", "dwg").to_dxf_bytes()
        with self.assertRaises(arc.ArcError):
            arc.Drawing.from_bytes(b"not a dwg", "dwg").to_dxf_bytes()
        with self.assertRaises(arc.ArcError):
            arc.Drawing.from_bytes(b"AC1032", "dxf").to_dwg_bytes()
        with self.assertRaises(arc.ArcError):
            arc.Drawing.from_bytes(b"", "dxf").to_dwg_bytes()
        with self.assertRaises(arc.ArcError):
            arc.Drawing.from_bytes(b"", cast(Any, "svg"))
        with TemporaryDirectory() as folder:
            drawing = arc.Drawing.from_ezdxf(self._ezdxf_doc())
            with self.assertRaises(arc.ArcError):
                drawing.save(Path(folder, "out.pdf"))
