# Checks

`arc verify` answers one question: can this machine be built as written?

- A failed check names the line, the size it needs, the size it has, and where that number came from.
- When another size would work, Arc says which one. It tries the change on the whole machine first.
- A size the customer gave is never changed quietly.
- A check that did not run is reported as not run. It never counts as a pass.
- An estimate is called an estimate.

Arc supports an engineer's judgement. It does not certify a machine.
