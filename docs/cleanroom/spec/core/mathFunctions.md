# Spec: core/mathFunctions.ts

Interface: `docs/cleanroom/interface/core/mathFunctions.d.ts` in plottracer-ts.

## Purpose

Small numeric helpers shared by the axes classes, the pie tools and the calibration preview: a full-turn angle
function, 2-D distances, 2x2 matrix algebra, circle and ellipse fitting, an angle normalizer and a scale-free
"how parallel are these two directions" measure with its refusal threshold. All functions are pure.

Numbers below were produced by running the old module. Where an output is a floating-point result, a
reimplementation following the stated formulas should agree to within a few units in the last place; the exact
IEEE behavior is called out where it matters (signed zero, NaN, Infinity).

## `taninverse(y, x): number`

The direction angle of the vector (x, y), measured anticlockwise from the positive x axis, in radians, intended
range [0, 2π).

Definition: let t = atan2(y, x) (the standard two-argument arctangent, range (−π, π]).

- If y > 0 the result is t.
- Otherwise (y ≤ 0, including +0 and −0, or y NaN) the result is t + 2π.
- Any result that is ≥ 2π is replaced by exactly 0.

Consequences that callers observe and that must be preserved (several axes rely on them):

| y | x | result |
|---|---|---|
| 1 | 1 | 0.7853981633974483 (π/4) |
| 1 | 0 | 1.5707963267948966 |
| 1 | −1 | 2.356194490192345 |
| −1 | −1 | 3.9269908169872414 |
| −1 | 0 | 4.71238898038469 |
| +0 | 1 | 0 |
| −0 | 1 | 0 |
| +0 | −1 | **0** (atan2 gives π, plus 2π is 3π, which is ≥ 2π) |
| −0 | −1 | **π** (atan2 gives −π, plus 2π) |
| −1e-300 | −1 | π |
| +0 | +0 | 0 |
| −0 | +0 | 0 |
| +0 | −0 | 0 |
| −0 | −0 | π |
| NaN | 1 | NaN |
| 1 | NaN | NaN |

The +0 / −0 distinction on the negative x axis looks like an accident of the original (see "Possible defects"), but
callers such as the polar axes pass `−(py − y0)`, which is −0 for a pixel level with the origin, and their tests
("west reads 180°") depend on the −0 row.

## `sqDist2d(x1, y1, x2, y2)` and `dist2d(x1, y1, x2, y2)`

`sqDist2d` = (x1 − x2)² + (y1 − y2)². `dist2d` = √(sqDist2d). Examples: `sqDist2d(1,2,4,6)` = 25,
`dist2d(1,2,4,6)` = 5, `dist2d(0,0,3,4)` = 5.

## `mat` (2x2 matrices)

A `Mat2x2` `[a, b, c, d]` is the row-major matrix with rows (a, b) and (c, d). A `Vec2` is `[x, y]`. All functions
return new arrays and never mutate their inputs.

- `det2x2([a,b,c,d])` = a·d − b·c. Example: `[1,2,3,4]` gives −2.
- `inv2x2([a,b,c,d])` = `[d/det, −b/det, −c/det, a/det]` with det = a·d − b·c. No singularity check: a singular
  matrix gives infinities/NaN by IEEE division. Examples: `[1,2,3,4]` gives `[−2, 1, 1.5, −0.5]`; `[2,0,0,2]` gives
  `[0.5, −0, −0, 0.5]` (the off-diagonal zeros are negative zero, and `foundation.test.ts` asserts exactly that
  array); `[1,2,2,4]` gives `[Infinity, −Infinity, −Infinity, Infinity]`.
- `mult2x2(m1, m2)`: ordinary matrix product m1·m2. Example: `[1,2,3,4]`·`[5,6,7,8]` = `[19, 22, 43, 50]`.
- `mult2x2Vec(m, v)`: m times column vector v. Example: `[1,2,3,4]`, `[5,6]` gives `[17, 39]`.
  `[1,0,0,1]`, `[3,4]` gives `[3, 4]`.
- `multVec2x2(v, m)`: row vector v times m. Example: `[5,6]`, `[1,2,3,4]` gives `[23, 34]`.

## `CubicSpline`

A type only (`x`, `y`, `len`, `d`); there is no function using it. Keep the type exported.

## `getCircleFrom3Pts(pts): Circle`

The circumscribed circle of the triangle with vertices A = pts[0], B = pts[1], C = pts[2].

Let a = |BC|, b = |CA|, c = |AB| (side lengths opposite each vertex) and s = (a + b + c)/2.

- radius R = a·b·c / (4·√(s(s − a)(s − b)(s − c))) (Heron's formula for the area).
- center = (w_A·A + w_B·B + w_C·C) / (w_A + w_B + w_C), with the barycentric weights
  w_A = a²(b² + c² − a²), w_B = b²(a² + c² − b²), w_C = c²(a² + b² − c²).

Evaluate with these formulas (not an equivalent rearrangement) so degenerate inputs give the same non-finite values:
no validation is done, and callers test the result for finiteness.

Examples:

- (0,0), (4,0), (0,3): `{ x0: 2, y0: 1.5, radius: 2.5 }`.
- (1,0), (0,1), (−1,0): `{ x0: 0, y0: 2.220446049250313e-16, radius: 1.0000000000000007 }`.
- (200,150), (150,100), (100,150): `{ x0: 150, y0: 150, radius: 50 }`.
- (100,150), (0,250), (0,50): `{ x0: 0, y0: 150, radius: 100 }`.
- Collinear (0,0), (1,1), (2,2): `{ x0: NaN, y0: NaN, radius: Infinity }`.
- Two coincident (0,0), (0,0), (2,2): `{ x0: NaN, y0: NaN, radius: NaN }`. Three coincident: all NaN.

## `fitCircle(pts): Circle | null`

Best circle through three or more points.

- Fewer than 3 points: `null`.
- Exactly 3: the `getCircleFrom3Pts` result, or `null` unless x0, y0 and radius are all finite and radius > 0.
- 4 or more: an algebraic least-squares (Kåsa) fit for the center, then the radius as the mean distance.
  With n points, z = x² + y², and centered sums
  S_xx = Σx² − (Σx)²/n, S_xy = Σxy − (Σx)(Σy)/n, S_yy = Σy² − (Σy)²/n,
  S_xz = Σxz − (Σx)(Σz)/n, S_yz = Σyz − (Σy)(Σz)/n,
  the center (x0, y0) solves
  S_xx·x0 + S_xy·y0 = S_xz/2 and S_xy·x0 + S_yy·y0 = S_yz/2.
  If D = S_xx·S_yy − S_xy² is non-finite or |D| < 1e-12, return `null`.
  radius = (1/n)·Σ √((x − x0)² + (y − y0)²). Return `null` unless that radius is finite and > 0.

Examples:

- `[[0,0],[1,1]]`: `null`.
- `[[1,0],[0,1],[−1,0]]`: `{ x0: 0, y0: 2.220446049250313e-16, radius: 1.0000000000000007 }`.
- `[[0,0],[1,1],[2,2]]` (collinear) and `[[0,0],[0,0],[2,2]]` (coincident): `null`.
- `[[11,5],[5,11],[−1,5],[5,−1]]`: `{ x0: 5, y0: 5, radius: 6 }`.
- `[[10,0],[0,10.5],[−10,0],[0,−9.5]]`: `{ x0: 0, y0: 0.49968789013732834, radius: 10.006238308040027 }`.
- `[[0,0],[2,0],[2,2],[0,2],[1,1]]`: `{ x0: 1, y0: 1, radius: 1.131370849898476 }` (the mean distance, not the
  algebraic radius).
- Five collinear points, or four identical points: `null`.

## `fitEllipse(pts): Ellipse | null`

Best-fit ellipse through 5 or more points, returned as its center and two conjugate semi-axis vectors: `(ax, ay)`
along the major axis with length equal to the semi-major radius, and `(bx, by)` along the minor axis with length
equal to the semi-minor radius, (bx, by) being (ax, ay) turned a quarter turn and rescaled (see sign rule below).

Method, as math:

1. Fewer than 5 points: `null`.
2. Normalize: m = mean of the points; S = the largest distance from m to any point. If S is not > 0 (all points
   identical, or NaN), return `null`. Work in normalized coordinates x' = (x − m_x)/S, y' = (y − m_y)/S.
3. Fit the conic A·x'² + B·x'y' + C·y'² + D·x' + E·y' = 1 by ordinary least squares over the points (minimize the
   sum of squared residuals of the left side minus 1), via the 5x5 normal equations. If the normal matrix is
   numerically singular, return `null`. The old code's test: solving by Gaussian elimination with partial pivoting,
   refuse when the largest available pivot magnitude in any column is below 1e-12.
4. It must be an ellipse: if B² − 4AC is not < 0, return `null` (hyperbola, parabola, NaN).
5. Center (normalized): x0 = (B·E − 2C·D)/(4AC − B²), y0 = (B·D − 2A·E)/(4AC − B²).
   Constant after centering: F' = −1 + (D·x0 + E·y0)/2.
6. Principal directions: θ = ½·atan2(B, A − C); u = (cos θ, sin θ), u⊥ = (−sin θ, cos θ).
   Eigenvalues λ1 = (A + C + q)/2 and λ2 = (A + C − q)/2 with q = √(max(0, (A − C)² + B²)).
   Radii r1 = √(−F'/λ1) along u and r2 = √(−F'/λ2) along u⊥. If either is non-finite or ≤ 0, return `null`.
7. Major axis first: if r2 > r1, the major direction is u⊥ = (−sin θ, cos θ) with radius r2 and the minor radius is
   r1; otherwise the major direction is u with radius r1 and the minor radius is r2. Call the major direction
   (c, s). Then, back in pixel units:
   x0_px = x0·S + m_x, y0_px = y0·S + m_y,
   (ax, ay) = r_major·S·(c, s), (bx, by) = r_minor·S·(−s, c).

So (bx, by) is always (ax, ay) rotated by +90° in the mathematical sense (−s, c) and scaled to the minor radius.

Because the sign of θ depends on the sign of B, for an axis-aligned ellipse the returned vectors may point either
way along their axes depending on rounding noise; the examples below are what the old code produced. For a circle
the orientation is arbitrary (decided by noise). Callers use the vectors only as a basis, so these sign choices do not
change any reading, but the black-box comparison should compare up to sign for near-axis-aligned or circular input.

Examples (ellipse samples generated at evenly spaced parameter angles starting at 0):

- Center (100,50), semi-axes 40 along x and 20 along y, 8 samples:
  `{ x0: 100, y0: 50, ax: −40, ay: 2.4492935982947065e-15, bx: −1.2246467991473533e-15, by: −20 }`.
- Center (10,−5), semi-axes 30 and 10, tilted 30°, 8 samples:
  `{ x0: 10.000000000000002, y0: −4.999999999999998, ax: 25.980762113533164, ay: 14.999999999999998,
  bx: −4.999999999999999, by: 8.660254037844387 }`.
- Center (0,0), 10 along x and 30 along y (taller than wide), 8 samples: `ax ≈ 0, ay: 30, bx: −10, by ≈ 0`.
- Center (1000,800), semi-axes 60 and 25, tilted 0.4 rad, 6 samples:
  `{ x0: 1000, y0: 800, ax: 55.26365964017305, ay: 23.36510053851911, bx: −9.735458557716315,
  by: 23.026524850072153 }`.
- Noisy 6 points `[[10,0],[0,5.2],[−10.1,0],[0,−4.9],[7,3.5],[−7,−3.6]]`:
  `{ x0: −0.1409322832016116, y0: 0.1074425018298775, ax: −10.052796997102254, ay: 0.1383846525456763,
  bx: −0.06955710719599517, by: −5.052897597269482 }`.
- 4 points: `null`. Five collinear points: `null`. Five identical points: `null`. Points on a hyperbola
  `[[1,1],[2,0.5],[4,0.25],[−1,−1],[−2,−0.5],[0.5,2]]`: `null`.

## `circleFitResidual(pts, circle): number`

Root-mean-square radial error: √( (1/n)·Σ (√((x − x0)² + (y − y0)²) − radius)² ). Empty `pts`: 0.
Examples: `[[1,0],[0,1]]` against the unit circle: 0. `[[2,0],[0,1]]` against the unit circle: 0.7071067811865476.

## `normalizeAngleDeg(angleDeg): number`

Maps degrees into [0, 360): r = angleDeg remainder 360 (sign follows the dividend, as JavaScript `%`); if r < 0 add
360. Examples: −90 → 270, 370 → 10, 360 → 0, 0 → 0, −360 → −0, −0 → −0, 720.5 → 0.5, −0.5 → 359.5,
NaN → NaN, Infinity → NaN, −1e-15 → 360 (the sum rounds to 360 in floating point, so the result can equal 360).

Reproduce the remainder rule rather than an alternative formula, so signed zeros and tiny negative inputs come out
the same.

## `sineBetween(ax, ay, bx, by): number`

|sin| of the angle between vectors (ax, ay) and (bx, by): |ax·by − ay·bx| / (|a|·|b|), where |a| = hypot(ax, ay).
Returns 0 when |a|·|b| is not > 0 (either vector zero length, or NaN) or is non-finite, and 0 if the quotient is
non-finite. Range [0, 1].

Examples: (1,0),(0,1) → 1; (1,0),(1,1) → 0.7071067811865475; (1,0),(−3,0) → 0; (0,0),(1,1) → 0;
(Infinity,0),(1,1) → 0; (NaN,0),(1,1) → 0; (3,4),(−8,6) → 1; (1e200,0),(0,1e200) → 0 (the length product
overflows to Infinity).

## `MIN_READABLE_SINE`

Constant 0.01 (about 0.57°). Polar and other calibrations refuse configurations whose `sineBetween` is below it.

## Tests exercising this unit

- `core/__tests__/foundation.test.ts` ("mathFunctions" block).
- Indirectly: `core/__tests__/pie.test.ts`, `core/__tests__/polarAxes.test.ts`,
  `core/__tests__/circularChartRecorderAxes.test.ts`, `core/__tests__/xyAxes.test.ts`,
  `engine/__tests__/axesConfigTable.test.ts`, `engine/__tests__/calibrationSession.test.ts`.

## Possible defects (behavior preserved, reported here)

- `taninverse(+0, x < 0)` returns 0 instead of π, while `taninverse(−0, x < 0)` returns π. Whether a point due west
  of an origin reads 0 or π depends on the sign of a zero.
- `normalizeAngleDeg` can return exactly 360 for a tiny negative input, outside its documented [0, 360) range.
