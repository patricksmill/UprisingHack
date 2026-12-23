use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

const USAGE: &str = "usage: uprising-local [--config-folder <folder>] [--sign-in-port <port>]

Starts test sign-ins, the room service and its relay on this computer, from
service-local.toml and relay-service.toml in the folder (config unless given).
The port of the test sign-ins is 24911 unless given.
RUST_LOG sets how much is logged (info unless set). Ctrl+C stops it.";

fn main() -> ExitCode {
    uprising_relay::logging::start();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("uprising-local: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut folder = PathBuf::from("config");
    let mut sign_in_port = 24911;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match (argument.to_str(), arguments.next()) {
            (Some("--config-folder"), Some(given)) => folder = given.into(),
            (Some("--sign-in-port"), Some(given)) => {
                let port = given.to_str().and_then(|port| port.parse().ok());
                sign_in_port = port.ok_or("--sign-in-port needs a port")?;
            }
            (Some("--help" | "-h"), _) => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument\n\n{USAGE}")),
        }
    }
    let (stop, stopped) = channel();
    ctrlc::set_handler(move || {
        let _ = stop.send(());
    })
    .map_err(|error| format!("could not listen for Ctrl+C, {error}"))?;
    let running = uprising_local::open(&folder, sign_in_port)?;
    println!(
        "test sign-ins on {}, made-up accounts only\nready",
        running.providers.url
    );
    let _ = stopped.recv();
    Ok(())
}
