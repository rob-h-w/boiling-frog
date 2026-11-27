## Building

Boiling Frog is a simple GNOME UI in GTK4 that displays the latest temperature and fan readings for
a laptop or desktop in fixed-size value clouds. Temperatures are read directly via the
[`sysinfo`](https://docs.rs/sysinfo/latest/sysinfo/) crate; fan speeds are read from the OS
(`/sys/class/hwmon` on Linux — fan monitoring is not supported on other platforms yet).

Gtk uses glib, pango, gdk-pixbuf and cairo, so this must be available before building. On Debian/Ubuntu, this can be installed via:

```bash
sudo apt-get install libgtk-4-dev libglib2.0-dev libcairo2-dev libpango1.0-dev libgdk-pixbuf-2.0-0
```

The app is built purely using Rust code & the Rust toolchain. Installation and other utilities
are handled by a `Makefile`.

### Debug Build

```bash
cargo build
```

### Release Build

```bash
cargo build --release
```

Alternatively,

```bash
make build
```

can be used to generate both debug and release builds.

## Development checks and performance profiling

Run these checks from the repository root after changing code. Use the same
commands for human contributions and agentic changes:

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo bench --package boiling_frog --bench performance
```

`make check` runs formatting, workspace tests, and strict Clippy; `make benchmark`
runs the isolated release-mode layout and particle-transition benchmarks. The
benchmark reports the median time per operation over five rounds for ordinary
and dense layouts, a 30-tick particle transition, and reapplying unchanged
particle targets. Compare results on the same machine and build/toolchain;
these microbenchmarks do not include GTK or the system sensor poller.

For end-to-end Linux profiling, build and launch the deterministic changing-data
scenario:

```bash
cargo build --release
perf stat -d -- env BOILING_FROG_PERF_SCENARIO=1 BOILING_FROG_PROFILE_FRAMES=1 ./target/release/boiling_frog
```

The scenario shifts fixed temperature and fan readings up or down once per
sensor period, reversing direction every four periods (2 s) so the values keep
moving under the UI's 2 s moving average. Leave it running for at least 30
seconds, then close its window to end the measurement. `perf stat` reports process CPU time, cycles, instructions,
and context switches. Divide task-clock by elapsed wall time to estimate the
number of CPU cores consumed (for example, `0.7 s / 1 s` is about 70% of one
core). The optional frame diagnostic reports animation tick frequency and
average/maximum tick callback work every five seconds; it measures CPU-side
animation work, not compositor or display-presentation time.

To inspect a call graph, run the profiler and GUI as your normal desktop user
(do not run the app under `sudo`). This temporarily lowers
`perf_event_paranoid`, saves its current value, and restores it when recording
ends or the shell is interrupted. Run the whole block in one terminal:

```bash
CARGO_PROFILE_RELEASE_DEBUG=2 CARGO_PROFILE_RELEASE_STRIP=none cargo build --release
old_perf_event_paranoid=$(cat /proc/sys/kernel/perf_event_paranoid)
printf 'Saving kernel.perf_event_paranoid=%s\n' "$old_perf_event_paranoid"
restore_perf_event_paranoid() {
    trap - EXIT HUP INT TERM
    sudo sysctl -w "kernel.perf_event_paranoid=$old_perf_event_paranoid"
}
trap restore_perf_event_paranoid EXIT HUP INT TERM
sudo sysctl -w kernel.perf_event_paranoid=0
perf record -g --call-graph dwarf,16384 -o perf.data -- env BOILING_FROG_PERF_SCENARIO=1 ./target/release/boiling_frog
restore_perf_event_paranoid
perf report -i perf.data --demangle
```

Keep the performance window open for 30–60 seconds, then close it; `perf record`
finishes when the application exits. The saved sysctl value is restored before
`perf report` opens. The shell trap also restores it if recording is interrupted
with Ctrl-C. The build includes DWARF symbols while retaining release
optimizations; do not rebuild the executable between recording and reporting,
or its build ID may no longer match the sample data. `perf report` provides an
interactive call graph; use its symbol list and call chains to locate hot
functions. Kernel frames may remain unresolved due to `kptr_restrict` or missing
kernel symbols, without preventing user-space Rust symbols from resolving.

Profiling permissions and system-library symbols still depend on the Linux
distribution. When evaluating a change, record the revision, toolchain, machine,
scenario, and measured interval; compare against the same scenario rather than
treating one machine's absolute CPU percentage as a universal threshold.
Re-run the checks and benchmarks above after performance-sensitive changes.

### Un/Installation

The app can be installed once built via `make`. `make` must be run as a superuser to ensure that
files get copied to the correct locations.

```bash
make install
```

To uninstall, again, as root, run:

```bash
make uninstall
```

---
A note on provenance: This was the product of the author suffering from Covid 19 for 2 weeks, &
resolving to learn something about Rust and GTK4 and DBus when illness permitted. Support for
this app is likely to be nonexistent.

The reason for creating this is that it's more convenient on a multi-screen setup to run games
on the main display and to have any performance metrics on another display. Hardware Sensors
Indicator resides in the taskbar, so is always hidden when full-screen gaming.
