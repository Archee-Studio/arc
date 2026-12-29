use arc_paper::Drawing;

pub(crate) fn judge(drawing: &Drawing) -> Vec<String> {
    drawing.faults()
}
