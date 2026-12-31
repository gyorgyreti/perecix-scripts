//! `safe <entry> <field>`: presses its copy button in the Safe. Only for `trials/safe.py`, with made-up entries.

fn main() {
    #[cfg(all(windows, debug_assertions))]
    println!("{}", scripts_desk::safe_trial(&std::env::args().skip(1).collect::<Vec<_>>()));
}
