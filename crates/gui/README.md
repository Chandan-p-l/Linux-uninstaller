# GUI Crate (`crates/gui`) — GTK4 + Libadwaita

This crate is intentionally excluded from the default workspace build in Phase 1 because the required development headers are not currently installed on this host:

- `libgtk-4-dev`
- `libadwaita-1-dev`
- `libglib2.0-dev`

Runtime libraries (`libgtk-4-1 4.22.4`, `libadwaita-1-0 1.9.1`, `libglib2.0-0t64 2.88.0`) are already present.

Once you approve installing those development headers (Phase 3), this crate will implement the native GNOME interface with `NavigationSplitView`, light/dark & system accent support, real discovery/filtering, details panel, preview dialog, and staged progress reporting.
