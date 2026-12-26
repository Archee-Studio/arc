use super::Schedule;

#[test]
fn ready_order_matches_first_satisfied_scan() {
    for edges in 0..3_usize.pow(6) {
        let mut code = edges;
        let pairs = [(); 3].map(|()| {
            let pair = [code % 3, code / 3 % 3];
            code /= 9;
            pair
        });
        for stands in 0..=3 {
            let mut queue = Schedule::with_capacity(3, 3);
            for (i, pair) in pairs.iter().enumerate() {
                queue.add(*pair, if i < stands { 2 } else { 1 });
            }
            let mut known = [false; 3];
            let mut done = [false; 3];
            for child in [2, 2, 1, 0, 0, 0] {
                known[child] = true;
                queue.placed(child);
                let first = pairs.iter().enumerate().position(|(i, pair)| {
                    !done[i]
                        && if i < stands {
                            pair.iter().all(|&c| known[c])
                        } else {
                            pair.iter().any(|&c| known[c])
                        }
                });
                assert_eq!(queue.next(), first);
                if let Some(i) = first {
                    done[i] = true;
                }
            }
            assert!(done.into_iter().all(|ran| ran));
            assert_eq!(queue.next(), None);
        }
    }
}
