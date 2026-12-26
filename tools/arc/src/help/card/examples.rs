pub(crate) const EXAMPLES: &str = "\
# Arc anti-pattern contrast pack (Write this | Not this)

1. Part-header params
Write:
  part bracket(span = 120 mm, hole_d = 11 mm) { ... }
Not:
  part bracket {
    in span = 120 mm
    in hole_d = 11 mm
  }

2. Exported immutable constants
Write:
  export seal wall = 10 mm
Not:
  let wall = 10 mm

3. Subtracting solids (cuts)
Write:
  cut bore = cylinder { d = d @ H7, length = len }
Not:
  bore = cylinder { d = d @ H7, length = len, cut = true }

4. ISO fits
Write:
  d @ H7
  d @ H7/k6
Not:
  fit(d, \"H7\")
  fit(d, \"H7/k6\")

5. Tolerance checks and ranges
Write:
  check a_calc ~= a_std within 1%
  check d within 20..=100 mm
Not:
  check abs(a_calc - a_std) <= 0.01 * a_std

6. Conditional expressions
Write:
  t = if span > 100 mm { 12 mm } else { 8 mm }
Not:
  t = if(span > 100 mm, 12 mm, 8 mm)

7. List unit broadcast
Write:
  pts = [[0, 0], [40, 0], [40, 80]] mm
Not:
  pts = [[0 mm, 0 mm], [40 mm, 0 mm], [40 mm, 80 mm]]

8. Bare zero for offsets (keep units in ranges/tolerances like 0..=10 mm)
Write:
  join shelf on wall { back = 0, bottom = 0, lift = 0 }
Not:
  join shelf on wall { back = 0 mm, bottom = 0 mm, lift = 0 mm }

9. Shared view stacking and axis joins
Write:
  join seat, wheel, collar, far
  rib = extrude { length = 8 mm, view = \"left\", outline = [[0, 0], [60, 0], [0, 60]] mm }
Not:
  join wheel on seat { at = -38 mm }

10. Automated canonicalization and fixes
Write:
  arc fmt --fix design/main.arcl
  arc fix design/main.arcl
Not:
  hand-editing cut = true, fit(), and 0 mm across dozens of lines
";

pub(crate) fn render() -> String {
    EXAMPLES.to_owned()
}

#[cfg(test)]
#[path = "examples.test.rs"]
mod tests;
