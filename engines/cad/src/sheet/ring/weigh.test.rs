use crate::flat::{Box2, P2};
use crate::norm::Number;
use crate::sheet::ring::{Field, Form, Stand, Tip, Wish, crossed};

#[test]
fn leader_routes_to_far_clear_side_instead_of_crossing_dim_bar() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(600.0, 600.0),
    };
    let dim_bar = (P2::new(0.0, 10.0), P2::new(600.0, 10.0));
    let wishes = [Wish {
        numbers: vec![1],
        tips: vec![Tip {
            at: P2::new(300.0, 20.0),
            beside: Vec::new(),
        }],
    }];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form: Form::new(Stand::Shelf, Number::USUAL),
        shut: [false; 4],
    };
    let spots = super::super::ring_hatched(&wishes, &field, &[], &[dim_bar], None);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    let leader = (spot.tip, field.form.end(spot.center, spot.tip));
    assert!(
        !crossed(leader, dim_bar),
        "leader {leader:?} crossed DIM bar {dim_bar:?} -> {spot:?}"
    );
}

#[test]
fn long_cross_body_leader_slash_prefers_unobstructed_side_rail() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(400.0, 300.0),
    };
    let outlines = [
        (P2::new(20.0, 40.0), P2::new(380.0, 40.0)),
        (P2::new(20.0, 90.0), P2::new(380.0, 90.0)),
        (P2::new(20.0, 140.0), P2::new(380.0, 140.0)),
        (P2::new(20.0, 190.0), P2::new(380.0, 190.0)),
    ];
    let wishes = [Wish {
        numbers: vec![53],
        tips: vec![Tip {
            at: P2::new(340.0, 220.0),
            beside: Vec::new(),
        }],
    }];
    let field = Field {
        area,
        rules: &outlines,
        outlines: &outlines,
        texts: &[],
        hatched: false,
        form: Form::new(Stand::Shelf, Number::USUAL),
        shut: [true, false, false, false],
    };
    let spots = super::super::ring(&wishes, &field);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    let leader = (spot.tip, field.form.end(spot.center, spot.tip));
    assert!(
        leader.0.to(leader.1) < 120.0,
        "leader slashed {} mm across body -> {spot:?}",
        leader.0.to(leader.1)
    );
    assert!(
        spot.center.x > area.high.x,
        "expected unobstructed right rail for upper-right part -> {spot:?}"
    );
}

#[test]
fn bounded_with_penalizes_rule_crossing_balloon_space_far_from_leader() {
    use super::super::index::Index;
    use super::super::{Pick, Side};
    use super::bounded_with;
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 100.0),
    };
    let wish = Wish {
        numbers: vec![49],
        tips: vec![Tip {
            at: P2::new(50.0, 20.0),
            beside: Vec::new(),
        }],
    };
    let pick = Pick {
        wish: &wish,
        side: Side::Bottom,
        tip: P2::new(50.0, 20.0),
        center: P2::new(100.0, -20.0),
        form,
    };
    let rule = (P2::new(98.0, -16.0), P2::new(102.0, -16.0));
    let field_clear = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [false; 4],
    };
    let field_hit = Field {
        rules: &[rule],
        ..field_clear
    };
    let idx_clear = Index::new(&[], &[], &[]);
    let idx_hit = Index::new(field_hit.rules, &[], &[]);
    let clear = bounded_with(
        std::slice::from_ref(&pick),
        &field_clear,
        &idx_clear,
        f64::MAX,
    );
    let hit = bounded_with(std::slice::from_ref(&pick), &field_hit, &idx_hit, f64::MAX);
    assert!(
        hit >= clear + 1500.0,
        "expected STRUCK penalty: clear={clear}, hit={hit}"
    );
}
