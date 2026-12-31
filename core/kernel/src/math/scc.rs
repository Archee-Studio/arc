#[derive(Clone, Copy)]
struct TarjanFrame {
    node: usize,
    edge_pos: usize,
}

#[must_use]
pub fn tarjan_scc(
    n: usize,
    row_ptr: &[usize],
    col_idx: &[usize],
    include: impl Fn(usize) -> bool,
) -> Vec<Vec<usize>> {
    let mut next_index = 0usize;
    let mut indices: Vec<Option<usize>> = vec![None; n];
    let mut lowlink: Vec<usize> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut tarjan_stack: Vec<usize> = Vec::with_capacity(n);
    let mut call_stack: Vec<TarjanFrame> = Vec::with_capacity(n);
    let mut sccs: Vec<Vec<usize>> = Vec::new();

    for start in 0..n {
        if !include(start) || indices.get(start).copied().flatten().is_some() {
            continue;
        }
        if let Some(slot) = indices.get_mut(start) {
            *slot = Some(next_index);
        }
        if let Some(slot) = lowlink.get_mut(start) {
            *slot = next_index;
        }
        next_index = next_index.saturating_add(1);
        tarjan_stack.push(start);
        if let Some(slot) = on_stack.get_mut(start) {
            *slot = true;
        }
        let start_pos = row_ptr.get(start).copied().unwrap_or(0);
        call_stack.push(TarjanFrame {
            node: start,
            edge_pos: start_pos,
        });

        while let Some(frame) = call_stack.last_mut() {
            let v = frame.node;
            let end_pos = row_ptr.get(v.saturating_add(1)).copied().unwrap_or(0);
            if frame.edge_pos < end_pos {
                let w = col_idx.get(frame.edge_pos).copied().unwrap_or(v);
                frame.edge_pos = frame.edge_pos.saturating_add(1);
                if !include(w) {
                    continue;
                }
                if indices.get(w).copied().flatten().is_none() {
                    if let Some(slot) = indices.get_mut(w) {
                        *slot = Some(next_index);
                    }
                    if let Some(slot) = lowlink.get_mut(w) {
                        *slot = next_index;
                    }
                    next_index = next_index.saturating_add(1);
                    tarjan_stack.push(w);
                    if let Some(slot) = on_stack.get_mut(w) {
                        *slot = true;
                    }
                    let w_pos = row_ptr.get(w).copied().unwrap_or(0);
                    call_stack.push(TarjanFrame {
                        node: w,
                        edge_pos: w_pos,
                    });
                } else if on_stack.get(w).copied().unwrap_or(false) {
                    let w_idx = indices.get(w).copied().flatten().unwrap_or(usize::MAX);
                    if let Some(lv) = lowlink.get_mut(v) {
                        *lv = (*lv).min(w_idx);
                    }
                }
            } else {
                let _ = call_stack.pop();
                let v_idx = indices.get(v).copied().flatten().unwrap_or(0);
                let v_low = lowlink.get(v).copied().unwrap_or(0);
                if let Some(parent) = call_stack.last() {
                    let p = parent.node;
                    if let Some(lp) = lowlink.get_mut(p) {
                        *lp = (*lp).min(v_low);
                    }
                }
                if v_low == v_idx {
                    let mut comp = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        if let Some(slot) = on_stack.get_mut(w) {
                            *slot = false;
                        }
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    comp.sort_unstable();
                    sccs.push(comp);
                }
            }
        }
    }
    sccs
}

#[must_use]
pub fn condense_source_sccs(
    n: usize,
    sccs: &[Vec<usize>],
    row_ptr: &[usize],
    col_idx: &[usize],
) -> Vec<usize> {
    let mut comp_of: Vec<Option<usize>> = vec![None; n];
    for (ci, comp) in sccs.iter().enumerate() {
        for &u in comp {
            if let Some(slot) = comp_of.get_mut(u) {
                *slot = Some(ci);
            }
        }
    }
    let mut sources = Vec::new();
    for (ci, comp) in sccs.iter().enumerate() {
        let mut has_out = false;
        'outer: for &u in comp {
            let start = row_ptr.get(u).copied().unwrap_or(0);
            let end = row_ptr.get(u.saturating_add(1)).copied().unwrap_or(start);
            for &w in col_idx.get(start..end).unwrap_or(&[]) {
                if let Some(Some(cw)) = comp_of.get(w).copied()
                    && cw != ci
                {
                    has_out = true;
                    break 'outer;
                }
            }
        }
        if !has_out {
            sources.push(ci);
        }
    }
    sources
}
