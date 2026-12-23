fn main() -> std::io::Result<()> {
    let running = uprising_test_providers::open(24911)?;
    println!(
        "test sign-ins on {}, made-up accounts only\nready",
        running.url
    );
    loop {
        std::thread::park();
    }
}
