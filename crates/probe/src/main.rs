//! Captures and tests colour settings on real hardware. Commands arrive in
//! milestone 1, so it only reports its version.

fn main() {
    println!("probe {}", env!("CARGO_PKG_VERSION"));
}
