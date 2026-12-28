use std::process::ExitCode;

use panthalassa::{app, cli, libretro};

fn main() -> ExitCode {
    // SAFETY: nothing has started a thread yet.
    unsafe { libretro::openmp::let_threads_sleep() };
    let options = match cli::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(e) => {
            eprintln!("panthalassa: {e}\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    match app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("panthalassa: {e}");
            ExitCode::FAILURE
        }
    }
}
