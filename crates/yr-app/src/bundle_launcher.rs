#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    use std::env;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    let engine = env::current_exe()?.with_file_name("openyr");
    let mut command = Command::new(engine);
    command.args(env::args_os().skip(1));
    if let Some(home) = env::var_os("HOME").filter(|home| !home.is_empty()) {
        let log_dir = std::path::Path::new(&home).join("Library/Logs/OpenYR");
        if let Ok((stdout, stderr)) = launch_logs(&log_dir) {
            command.stdout(stdout).stderr(stderr);
        }
    }

    Err(command.exec())
}

#[cfg(target_os = "macos")]
fn launch_logs(log_dir: &std::path::Path) -> std::io::Result<(std::fs::File, std::fs::File)> {
    use std::fs::{self, File};
    use std::io::ErrorKind;

    fs::create_dir_all(log_dir)?;
    let current = log_dir.join("openyr.log");
    match fs::rename(&current, log_dir.join("previous.log")) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let log = File::create(current)?;
    let stderr = log.try_clone()?;
    Ok((log, stderr))
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The OpenYR bundle launcher requires macOS.");
    std::process::exit(1);
}
