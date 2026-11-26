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
