//! `amity-space-run --read <folder>… --write <folder>… -- <program> <argument>…`
//!
//! Started by systemd in front of an application in a Space: confines itself to the
//! folders given (Landlock) and then becomes the program (decision 0011).

fn main() {
    let arguments: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::exit(amity_spaces::landlock::run(&arguments));
}
