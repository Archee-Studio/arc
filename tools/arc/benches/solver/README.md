# Arc conflict search

Run from the repository root with an optimized build. The ignored test prints case, number of neighbors, median nanoseconds and p95 nanoseconds. Input setup happens outside the timer. Each case checks that the solver returns no conflict.

```sh
workflows/ops/machine/seats.py run -- cargo test -p arc --release --lib conflict::cases::solver_costs -- --ignored --nocapture
```

## Local comparison against 290b739318

These samples used the same cases with each revision's solver isolated in a release binary. The comparison used 401 samples per sparse size and 101 per other size. The in-tree smoke benchmark uses 41 and 21 respectively. Times are microseconds, rounded. Shared machine load varied during the run.

| Case | Before median | After median | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: |
| 1,000 disconnected rows | 699.25 | 5.25 | 1384.58 | 5.75 |
| Chain of 14 | 562.04 | 5.88 | 828.58 | 15.00 |
| 14 bounds on one variable | 1873.92 | 10.38 | 2407.58 | 30.67 |
| 14 coupled rows | 1914.67 | 17.96 | 2932.38 | 44.79 |

For a single target variable and disconnected one-term rows, finding every possible direct neighbor takes Θ(n) time on the unindexed input. Any unchecked row could be the only neighbor. Selection now scans those rows once without converting their coefficients to rationals.

For connected groups the solver scans one frontier at a time, retaining at most 14 neighbors in source order within each distance. Frontier membership uses a sorted set. An exact satisfying assignment rules out every conflicting subset. If the assignment fails, search may still try up to 470 subsets containing the target, including the target alone. Elimination and rational bit costs vary with the input. These feasible examples do not measure the worst case.
