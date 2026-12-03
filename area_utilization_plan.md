# Plan: Constant Particle Area Utilization

## Current Behavior

`layout_cloud()` in `layout.rs` computes font sizes logarithmically from sensor value ranks, then iteratively shrinks all fonts by 0.88 until the total circular area of all particles fits within `CIRCLE_AREA_UTILIZATION` (0.9) of the available canvas area. The result is **uncontrolled** — the actual area fraction varies wildly depending on how many sensors there are and what their values are.

## Goal

Make the total area of all particle circles a **constant fraction** of the total canvas area, regardless of sensor count or value distribution. The fraction should be `CIRCLE_AREA_UTILIZATION` (0.9).

## Key Insight

Currently, font sizes are driven by value rank, and area is a side effect. We need to **invert the relationship**: compute the target total area first, then distribute it among particles proportionally to their values, then derive font sizes from those areas.

## Constants

- `CLOUD_WIDTH = 360`, `CLOUD_HEIGHT = 240` → canvas area = 86,400 px²
- `CIRCLE_AREA_UTILIZATION = 0.9` → target particle area = 77,760 px²
- `PANEL_PADDING = 12 px` → available area = (360−24) × (240−24) = 336 × 216 = 72,576 px²
- `MIN_FONT_SIZE = 10 pt`, `MAX_FONT_SIZE = 42 pt`
- `MIN_DENSE_FONT_SIZE = 2 pt`

## Steps

### Step 1: Understand the current layout loop and add an area measurement test

**Goal:** Add a test that measures the actual area fraction produced by `layout_cloud()` today, to establish a baseline and verify changes.

**Context:** Latest commit is `2f43514 Tweak smoothing sample values.`

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. In `layout.rs` tests, add a test `measures_actual_area_fraction` that:
   - Calls `layout_cloud()` with a known set of values.
   - Computes the sum of `π × perimeter_radius²` for all placed tags.
   - Divides by `available_area` (= `(width - 2*padding) × (height - 2*padding)`).
   - Asserts the fraction is printed (not yet asserted to a specific value).
3. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
4. Commit.

---

### Step 2: Extract the area computation into a reusable helper

**Goal:** Create a helper function `total_particle_area(tags: &[PlacedTag]) -> Spixels` that computes the sum of circular areas.

**Context:** Agent should detect this step by looking at the latest git commit after Step 1.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. Add `pub(super) fn total_particle_area(tags: &[PlacedTag]) -> Spixels` in `layout.rs`.
3. Update the test from Step 1 to use this helper.
4. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
5. Commit.

---

### Step 3: Compute target area and derive a scale factor

**Goal:** In `layout_cloud()`, compute the target total particle area and a uniform scale factor that would make all particles hit that target if applied uniformly.

**Context:** Agent should detect this step by looking at the latest git commit after Step 2.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. In `layout_cloud()`, after computing initial `value_fonts` but before the packing loop:
   - Compute `target_area = available_area * CIRCLE_AREA_UTILIZATION`.
   - Compute a first-pass total area from the initial geometries.
   - Derive `scale = sqrt(target_area / first_pass_area)` as a `Relative`.
3. Apply this scale to all `perimeter_radius` values before the packing loop.
4. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
5. Commit.

---

### Step 4: Distribute area proportionally to values (not uniformly)

**Goal:** Instead of a uniform scale, distribute the target area among particles proportionally to their values. High-value sensors get larger particles, low-value ones get smaller, but the total is always `CIRCLE_AREA_UTILIZATION × canvas_area`.

**Context:** Agent should detect this step by looking at the latest git commit after Step 3.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. In `layout_cloud()`, after computing `value_fonts`:
   - Compute `total_value = sum of all sensor values`.
   - For each sensor, compute `individual_target_area = (value / total_value) * target_area`.
   - Derive `individual_scale = sqrt(individual_target_area / current_circle_area)`.
   - Apply each individual scale to the corresponding `perimeter_radius`.
3. Handle edge case: if `total_value` is zero or all values are equal, fall back to uniform distribution.
4. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
5. Commit.

---

### Step 5: Clamp font sizes to valid range and handle the dense fallback

**Goal:** Ensure font sizes stay within `[MIN_DENSE_FONT_SIZE, MAX_FONT_SIZE]` after scaling. If scaling pushes any font below `MIN_DENSE_FONT_SIZE`, fall back to the existing dense layout behavior (shrinking by 0.88 until fit).

**Context:** Agent should detect this step by looking at the latest git commit after Step 4.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. After applying proportional scales, check if any font is below `MIN_DENSE_FONT_SIZE`.
3. If so, fall back to the existing loop: shrink all fonts by 0.88 until the area constraint is met or `MIN_DENSE_FONT_SIZE` is reached.
4. If not, proceed directly to packing with the scaled radii.
5. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
6. Commit.

---

### Step 6: Update the packing loop to accept pre-scaled radii

**Goal:** Refactor the packing loop so it no longer needs to shrink fonts — the radii are already scaled to hit the target area. The loop now only checks that packing succeeded.

**Context:** Agent should detect this step by looking at the latest git commit after Step 5.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. Simplify the `loop { ... }` in `layout_cloud()`:
   - Remove the font-shrinking branch (0.88 reduction).
   - Keep only the success check: `if circular_area <= target_area && let Some(targets) = packed`.
   - If packing fails, break with whatever was placed (existing fallback).
3. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
4. Commit.

---

### Step 7: Add regression tests for area utilization

**Goal:** Add tests that verify the area fraction stays within a tight band (e.g., 85%–95%) across various sensor counts and value distributions.

**Context:** Agent should detect this step by looking at the latest git commit after Step 6.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` to confirm clean state.
2. Add tests:
   - `area_fraction_with_single_sensor`: one sensor, area fraction ≈ 0.9.
   - `area_fraction_with_many_sensors`: 20 sensors, area fraction ≈ 0.9.
   - `area_fraction_with_equal_values`: all equal values, area fraction ≈ 0.9.
   - `area_fraction_with_extreme_values`: one very high, many very low, area fraction ≈ 0.9.
   - `area_fraction_with_zero_values`: all zero values, area fraction ≈ 0.9.
3. Each test computes `total_particle_area(tags) / available_area` and asserts it's within [0.85, 0.95].
4. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass.
5. Commit.

---

### Step 8: Verify existing tests still pass and clean up

**Goal:** Ensure all existing tests pass with the new area model. Fix any that break due to changed layout geometry.

**Context:** Agent should detect this step by looking at the latest git commit after Step 7.

**Actions:**
1. Run `cargo fmt && cargo clippy --fix && cargo test` — identify failures.
2. Fix any failing tests (likely `circular_perimeters_do_not_overlap`, `dense_layout_returns_every_tag_inside_the_panel`, etc.) — these may need minor adjustments since particle sizes have changed.
3. Run `cargo fmt && cargo clippy --fix && cargo test` — must pass with zero failures.
4. Commit.

---

## Summary of Changes

| File | Change |
|------|--------|
| `layout.rs` | New `total_particle_area()` helper; modified `layout_cloud()` to compute target area and distribute it proportionally; simplified packing loop |
| `layout.rs` tests | New area utilization tests; updated existing tests as needed |

## Risk Mitigations

- **Dense layouts:** The fallback to 0.88 shrinking preserves the existing behavior when proportional scaling would push fonts too small.
- **Zero/near-zero values:** Handled by falling back to uniform distribution or the dense layout path.
- **Particle arrangement:** The `ParticleArrangement` and `layout_targets` functions are unchanged — they already handle any set of non-overlapping radii.
- **Smooth transitions:** The second-order smoothing channels in `cloud_model.rs` will naturally interpolate between old and new radii, so no changes needed there.
