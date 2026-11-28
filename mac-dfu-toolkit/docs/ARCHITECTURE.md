# Architecture — Mac DFU Toolkit

## Module Boundaries
- `src/commands/safe_process.rs`: Shell-free `Command` execution with explicit argument arrays, hard timeouts, and 256 KiB output bounds.
- `src/models/`: Pure serializable structs (`TargetModel`, `UsbDeviceInfo`, `IpswEntry`, `DiagnosticSnapshot`, `LogEntry`).
- `src/services/`: Independently testable business logic (`system_info`, `usb`, `ipsw_api`, `download`, `validation`, `reports`, `logger`).
- `src/ui/`: GTK4 + Libadwaita views using `adw::NavigationSplitView`, background Tokio async tasks, and cancellable `glib` timers—zero blocking network I/O on the GTK main thread.
- `src/config.rs`: Validated XDG TOML settings persisted with `0600` permissions.
