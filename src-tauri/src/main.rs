// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--render-test") {
        std::process::exit(melee_clipper_lib::render_test(&args));
    }
    melee_clipper_lib::run()
}
