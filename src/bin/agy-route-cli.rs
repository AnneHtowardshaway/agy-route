fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        args.push("help".to_string());
    }
    let code = agy_route::cli::try_run_cli(&args).unwrap_or(0);
    std::process::exit(code);
}
