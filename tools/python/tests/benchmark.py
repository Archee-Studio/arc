import statistics
import tempfile
import time
import tracemalloc
from pathlib import Path

import numpy as np
from archee import arc

with tempfile.TemporaryDirectory() as d:
    for width, count in [(1, 128), (8, 128), (32, 128), (64, 128), (8, 1024)]:
        file = Path(d) / "study.arcl"
        names = [f"weight{i}" for i in range(width)]
        file.write_text(
            "arc 0.1.0\npart study {\n"
            + "".join(f" in {name} = {i + 1} mm\n" for i, name in enumerate(names))
            + " total = "
            + " + ".join(names)
            + "\n}\n"
        )
        rule = file.with_suffix(".arql")
        rule.write_text(
            f'arc 0.1.0\nrule limit {{\n for s in study\n check s.total <= {width * 2} mm\n say "above"\n}}\n'
        )
        design = arc.read(file, rules=[rule])
        data = {name: (np.linspace(1.0, 3.0, count), "mm") for name in names}

        def run() -> None:
            result = design.evaluate_batch(data, outputs={"total": "mm"})
            assert result.passed.sum() == count // 2
            np.testing.assert_allclose(
                result.outputs[0].values, width * np.linspace(1, 3, count)
            )

        run()
        elapsed = []
        for _ in range(5):
            t = time.perf_counter_ns()
            run()
            elapsed.append(round((time.perf_counter_ns() - t) / 1e6, 2))
        tracemalloc.start()
        run()
        peak = tracemalloc.get_traced_memory()[1]
        tracemalloc.stop()
        print(width, count, statistics.median(elapsed), peak, elapsed, flush=True)
