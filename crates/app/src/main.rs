//! The `gammatray` binary: tray by default, settings window with `--settings`.
//! Neither exists yet, so it only reports its version.

fn main() {
    println!("gammatray {}", env!("CARGO_PKG_VERSION"));
}
