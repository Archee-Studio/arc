use arc_design::{Design, Node};
use arc_syntax::ExprKind;

use super::{Graph, nil, parsed, trimmed};

#[test]
fn literal_zero_terms_leave_sums() {
    let design = Design {
        arc: "0.1.0".to_owned(),
        file: "rig.arcl".to_owned(),
        root: Node::told("rig", "rig".to_owned(), Vec::new()),
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    };
    let graph = Graph::new(&design);
    let expr = parsed("a + 0 * b + 0 * c");
    assert!(expr.is_some());
    if let Some(expr) = expr {
        let clean = trimmed(&graph, &design.root, &expr);
        assert!(matches!(clean.kind, ExprKind::Path(_)));
    }
    let zero = parsed("0 * b");
    assert!(zero.is_some());
    if let Some(zero) = zero {
        assert!(nil(&graph, &design.root, &zero));
    }
}
