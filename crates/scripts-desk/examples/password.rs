//! Which window asks for a password now, and whether its field is found. It tells no name, and changes nothing.

fn main() {
    #[cfg(all(windows, debug_assertions))]
    println!("{}", scripts_desk::password_trial());
}
