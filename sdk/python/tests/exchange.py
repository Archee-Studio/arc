import json
import math
import os
import re
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

import ezdxf
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Reader, STEPControl_Writer
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def count(shape, kind):
    explorer = TopExp_Explorer(shape, kind)
    n = 0
    while explorer.More():
        n += 1
        explorer.Next()
    return n


def solid(file):
    reader = STEPControl_Reader()
    require(reader.ReadFile(str(file)) == IFSelect_RetDone, file)
    require(reader.TransferRoots() == 1, "expected one STEP root")
    shape = reader.OneShape()
    require(BRepCheck_Analyzer(shape).IsValid(), "invalid solid")
    require(count(shape, TopAbs_SOLID) == 1 and count(shape, TopAbs_FACE) == 14, "topology changed")
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, props)
    volume = math.pi * (110**2 * 22 + 79**2 * 2 - 53.5**2 * 24 - 8 * 9**2 * 22)
    require(math.isclose(props.Mass(), volume, rel_tol=1e-8), props.Mass())
    print(file.name, "volume", props.Mass(), "mm³")
    return shape


def sheet(file):
    doc = ezdxf.readfile(file)
    require(doc.units == 4, "expected millimetres")
    space = doc.modelspace()
    circles = sorted((e.dxf.handle, e.dxf.layer, tuple(round(x, 6) for x in e.dxf.center),
                      round(e.dxf.radius, 6)) for e in space.query("CIRCLE"))
    dims = sorted((e.dxf.handle, e.dxf.layer, round(e.get_measurement(), 6))
                  for e in space.query("DIMENSION"))
    require(sorted(r[-1] for r in circles) == [9] * 8 + [53.5, 79, 110], circles)
    require(sorted(r[-1] for r in dims) == [2, 22, 24, 158, 220], dims)
    inventory = Counter((e.dxftype(), e.dxf.layer) for e in space)
    audit = doc.audit()
    for finding in audit.errors + audit.fixes:
        print(file.name, finding.message)
    require(not audit.errors, "DXF audit errors")
    print(file.name, len(space), "model entities,", len(audit.fixes), "repairs")
    return (circles, dims, inventory), len(audit.fixes)


def console(out, executable):
    script = out / "audit.scr"
    script.write_text(
        '(setq selected (ssget "_X"))\n'
        '(princ (strcat "ARC_TOTAL=" (itoa (sslength selected))))\n'
        '(setq circles (ssget "_X" (list (cons 0 "CIRCLE"))))\n'
        '(princ (strcat "ARC_CIRCLES=" (itoa (sslength circles))))\n'
        "_.AUDIT\n_No\n_.SAVEAS\n_2018\nsaved.dwg\n_.QUIT\n_Yes\n"
    )
    targets = "dwg-r10 dwg-r11 dwg-r12 dwg-r13 dwg-r14 dwg-ac15 dwg-ac18 dwg-ac21 dwg-ac24 dwg-ac27 dwg-ac32 dxf dxf-binary dxf-r12"
    failures = []
    for target in targets.split():
        folder = out / target
        folder.mkdir()
        source = folder / ("copy." + target[:3])
        try:
            log = ""
            subprocess.run(["cadaver", "convert", out / "flange.dxf", source, target],
                           check=True, stdout=subprocess.PIPE, timeout=60)
            run = subprocess.run([executable, "/i", source.resolve(), "/s", script.resolve().with_suffix("")],
                                 cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, timeout=90)
            log = run.stdout.decode("utf-16-le" if b"\0" in run.stdout[:100] else "utf-8", "replace")
            total = 157 if target == "dwg-r10" else 159
            for marker in [f"ARC_TOTAL={total}", "ARC_CIRCLES=13", "Total errors found 0 fixed 0"]:
                require(re.search(r"^" + marker + r"\b", log, re.M), f"missing {marker}")
            run.check_returncode()
            audit = subprocess.check_output(["cadaver", "audit", folder / "saved.dwg"], timeout=60)
            require(json.loads(audit)["clean"], "audit after SAVEAS failed")
            print(target, total, "selectable entities, 13 circles, clean audits")
        except (subprocess.SubprocessError, ValueError) as error:
            failures.append(target)
            print(target, error, log[-800:])
    require(not failures, failures)


def verify(out):
    source = Path("examples/flange.arcl")
    subprocess.run([os.getenv("ARC", "arc"), "build", source, "--release", "--emit",
                    "step,dxf,dwg", "-o", out], check=True)
    shape = solid(out / "flange.step")
    writer = STEPControl_Writer()
    require(writer.Transfer(shape, STEPControl_AsIs) == IFSelect_RetDone, "STEP transfer failed")
    copy = out / "returned.step"
    require(writer.Write(str(copy)) == IFSelect_RetDone, "STEP write failed")
    solid(copy)
    original, before = sheet(out / "flange.dxf")
    result = out / "returned.dxf"
    subprocess.run(["cadaver", "convert", out / "flange.dwg", result, "dxf"], check=True)
    returned, after = sheet(result)
    require(original == returned, "model layers, circles or dimensions changed")
    require(before == after == 0, "drawing exchange needs repairs")
    if executable := os.getenv("ACCORE"):
        console(out, executable)
    else:
        print("AutoCAD not run. Set ACCORE to the Core Console executable.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=".") as folder:
        verify(Path(folder).resolve().relative_to(Path.cwd()))
