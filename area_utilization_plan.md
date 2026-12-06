# Plan: Constant Particle Area Utilization (Revised)

## Goal

Make the total packed circular area of all particles a **constant** fraction of the total panel area — exactly `CIRCLE_AREA_UTILIZATION` (0.9) of `CLOUD_WIDTH × CLOUD_HEIGHT` = 86,400 px² = 77,760 px² — regardless of sensor count or value distribution.

Non-overlap is a hard invariant: particles must not overlap (straying outside the panel bounds is allowed — no absolute margins are enforced). Total packed area is constant:

`Σ π × (packed_radius_i)² = 0.9 × panel_area` in every case, except the all-zero case (below).

## Terminology

- **Geometry radius**: the `perimeter_radius` computed at the fixed calibration font size `P` (1 pt = `R` px, `R > 1`), for each particle.
- **Proportional radius**: `Geometry radius × fᵢ`, where
  `fᵢ = |valueᵢ|² / max(|values|)²`  (relatively `∈ [0, 1]`).
- **Packed radius**: `Proportional radius × k`, where
  `k = sqrt(target_area / Σ (proportional_i² × π))`, `k ∈ [0, 1]`.
- **Packed area**: `π × packed_radius²`. **Total packed area**: `Σ π × packed_radius² = 0.9 × panel_area`.

## Hard Invariants

- **Non-overlap**: particle perimeters do not overlap (checked with packed radii, each particle's circle vs. its neighbor's circle — center distance ≥ sum of radii ± 1 px).
- **Constant total packed area**: `Σ π × packed_radius²` = `0.9 × CLOUD_WIDTH × CLOUD_HEIGHT` = **77,760 px²**. Packed radii may be 0 (proportional factor 0). The invariant is **not violated unless all values reduce to 0**; in that case all particles render with equal radius chosen so as not to violate the invariant.
- **Post-scaling down only**: the rendered buffer is scaled post-render by `RenderTag.scale`, always `≤ 1.0` (never scaled up); the font sizes used for rendering are unchanged (no font modification).

## Calibration Phase

Fixed font size `P` (≥ `MIN_FONT_SIZE`, `1 pt = R px`, `R > 1`). All particles are rendered at `P`. Compute the geometry area (`π × geometry_radius²`) of the **smallest-geometry-area particle**; it must be `≥ 0.9 × panel_area`. `P` is chosen accordingly (typically > 1 pt, > 1 px/pt). The geometry radius is **redefined** at that font size `P` (not at `MAX_FONT_SIZE` or `MIN_FONT_SIZE`).

Geometry radius is used as the base unit. All radii downstream are derived from the geometry radius.

- Proportional radius = `Geometry radius × fᵢ`.
- Packed radius = `Proportional radius × k`.
- `k ∈ [0, 1]` (calibration guarantees `Σ proportional² × π ≥ 0.9 × panel_area`, so `k ≤ 1`).
- `k` can be 0 only when the total proportional area is 0 (all-zero case).

## Scaling / Rendering

- Render at calibration scale: all geometry is rendered once at font size `P` (1 pt = `R` px, `R > 1`).
- The rendered buffer (all text) is scaled post-render by `RenderTag.scale = k` (`≤ 1.0`, never ≥ 1.0). The font sizes used for rendering are unchanged; the buffer is scaled down post-render.
- The circle/perimeter radius of each particle at render time is `packed_radius_i` (the post-scaled value), not `geometry_radius × k`.

## Zero / All-Zero Case

- If any value is 0: `fᵢ = 0`, so `proportional radius = 0` and `packed radius = 0`. The constant total packed area still holds across the rest.
- If **all** values are 0: `max(|values|) = 0`, so every proportional radius = 0 and `k = 0`. In this case, render all particles with an **equal radius** `r = sqrt(0.9 × panel_area / (N × π))` so that the constant total packed area (`Σ π × r²`) is preserved. Not zero radius.
- Geometry radius used at calibration font size `P` regardless.

## Steps

### Step 1: Calibrate the fixed font size `P`

**Goal:** Compute the calibration font size `P` (1 pt = `R` px, `R > 1`) such that, when all particles are geometry-rendered at `P`, the particle with the smallest geometry area has area ≥ `0.9 × panel_area` (absolute px²).

**Context:** Agent should detect this step by looking at the latest git commit after Step N (or the initial baseline).

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
2. In `layout.rs`, add `fn calibration_font_size(values: &[CloudValue], panel_area: Spixels) -> Points` (or similar): a scalar (PT) `P` such that the smallest geometry-area particle at `P` has area ≥ `0.9 × panel_area`. The geometry function (`tag_geometry`) is re-used at this `P`; the resulting `TagGeometry` values (width, height, radius) are measured at `P`.
3. The geometry produced by the calibration render is used directly (no post-scaling radius); `geometry_radius` is computed at `P` inside `tag_geometry`.
4. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
5. Commit.

### Step 2: Proportional radii + proportional factor

**Goal:** Derive the proportional radius of each particle.

**Context:** Agent should detect this step by looking at the latest git commit after Step 1.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
2. For each particle `i`, `fᵢ = |valueᵢ|² / max(|values|)²`. `fᵢ ∈ [0, 1]`.
3. `proportional_radius_i = geometry_radius_i × fᵢ`.
4. If `max(|values|)` is 0 → handled in Step 3 fallback (do NOT use `fᵢ = 0` in this step).
5. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
6. Commit.

### Step 3: Packed radii and total packed area

**Goal:** Compute the packed radius of each particle and the total packed area.

**Context:** Agent should detect this step by looking at the latest git commit after Step 2.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
2. Compute `total_proportional_area = Σ π × proportional_radius_i²`.
3. `k = sqrt(0.9 × panel_area / total_proportional_area)` (only if `total_proportional_area > 0`). `k ∈ [0, 1]` since calibration guarantees it.
4. `packed_radius_i = proportional_radius_i × k`. Packed area per particle = `π × packed_radius_i²`.
5. Total packed area = `Σ π × packed_radius_i²` = `0.9 × panel_area`.
6. All-zero fallback: `max(|values|) == 0` (all values zero) → all particles get equal radius `r = sqrt(0.9 × panel_area / (N × π))`, so `total_packed_area = 0.9 × panel_area`. Not zero radius.
7. Packed radius may be 0 for the following (not all-zero) cases: value = 0 → proportional radius = 0 → packed radius = 0.
8. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
9. Commit.

### Step 4: Post-render scaling

**Goal:** Render all particles at calibration scale, scale the buffer down post-render by `k`, with `RenderTag.scale ∈ [0, 1]`.

**Context:** Agent should detect this step by looking at the latest git commit after Step 3.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
2. In `RenderTag` (`render_tag.rs`), set `RenderTag.scale = k` (≤ 1.0, from Step 3; never ≥ 1.0).
3. No font modification: `name_font_size` and `value_font_size` are set at the calibration `P` (unchanged); the rendered buffer is scaled down to `scale = k` post-render.
4. Each particle's perimeter radius (`perimeter_radius`) = `packed_radius_i`.
5. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
6. Commit.

### Step 5: Non-overlap check and packing

**Goal:** Verify that particles do not overlap, with tolerance to stray outside the panel.

**Context:** Agent should detect this step by looking at the latest git commit after Step 4.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
2. In `layout_cloud()`, keep the existing non-overlap check (`layout_targets`) with packed radii. If packing fails, leave the tags in their in-panel center arrangement as before (particles may stray outside the bounds — no margins enforced). Do NOT shrink radii or re-scale fonts.
3. The non-overlap test in `layout.rs` (`circular_perimeters_do_not_overlap`) is checked with packed radii.
4. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
5. Commit.

### Step 6: Tests

**Goal:** Test constant total packed area and related invariants.

**Context:** Agent should detect this step by looking at the latest git commit after Step 5.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
2. Tests in `layout.rs`:
   - `total_packed_area_matches_utilization`: `total_particle_area(tags) == 0.9 × panel_area` for: single sensor, many sensors, equal values, extreme values, zero values (all-zero fallback), mixed zero-values.
   - `packed_radii_are_non_overlapping`: pairwise (center distance ≥ radius sum ± 1 px).
   - `constant_scale_never_exceeds_one`: every `scale` ≤ 1.0 (from Step 4), no scale-up, post-scaling only.
   - `zero_value_particle_renders_zero_radius`: if one value is 0, its packed radius is 0 (or with others > 0, proportional radius is 0).
   - `all_zero_values_get_equal_radius_invariant_holds`: all values 0 → each particle renders with equal radius and total packed area = 0.9 × panel_area.
3. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
4. Commit.

### Step 7: Verify existing tests and clean up

**Goal:** Ensure all existing tests pass with the constant-area model; fix failures.

**Context:** Agent should detect this step by looking at the latest git commit after Step 6.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — identify failures.
2. Fix any failing tests (likely `circular_perimeters_do_not_overlap`, `larger_value_is_larger`, dense-layout tests).
3. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass with zero failures.
4. Commit.

## Risk Mitigations

- **Zero / near-zero values:** proportional factor 0 ⇒ proportional radius 0 ⇒ packed radius 0 (constant total still holds if other particles are > 0). All-zero case: equal radius chosen so total packed area is constant (not zero radius).
- **Calibration safety:** geometry radius at calibration `P` is large enough that the smallest particle's geometry area ≥ `0.9 × panel_area` — this guarantees the proportional and packed scalings never push radii below 0.9 × panel_area (hence `k ≤ 1`).
- **Dense layout edge:** all-zero fallback is a no-shrinking case: the layout uses the dense/even-share loop, but the packing loop is still allowed to stray outside the panel. No font-shrinking occurs.
- **Non-overlap vs. stray:** the non-overlap invariant is preserved — packing may stray outside the panel bounds (no fixed margin is enforced).
- **Rendering:** post-scaling to ≤ 1.0 — the buffer is always scaled down (never up). No font modification.

## Summary of Changes

| File | Change |
|------|--------|
| `layout.rs` | Calibration phase (font size `P`, `R > 1`, geometry radius = `sqrt(area/π)` at `P`); proportional radius + packed radius; equal-radius all-zero fallback; packing loop; non-overlap check; tests |
| `render_tag.rs` | `RenderTag.scale = k ≤ 1`; perimeter radius = packed radius; no font modification |

## Context detection

Each step's agent detects where it is by looking at the latest git commit in `git log --oneline` after Step N. A fully un-reconciled commit indicates the agent is at an earlier step. Run `cargo fmt && cargo clippy --fix && cargo test` before each commit to confirm a clean state.

## Context from HEAD

Git log (current): `cc41b9b` fmt -> `4005ddb` Step 5 -> `b9f0f72` Distribute area proportionally with shrink fallback -> `445be48` add target-area test -> `4526355` -> `f37244e` -> `ef8f628` -> `020b1a2` -> `23d8261`.

`prompt.md` is untracked and must NOT be committed. `git status --short` should be clean at each Step before commit.
