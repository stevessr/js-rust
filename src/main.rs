mod lexer;
mod ast;
mod parser;
mod value;
mod environment;
mod interpreter;
mod test262;
mod ai_mcp;
mod ai_vercel;

use interpreter::Interpreter;
use lexer::Lexer;
use parser::Parser;
use std::path::Path;
use test262::Test262Runner;

const TEST262_HARNESS_PATH: &str = "test262/harness";
const DEFAULT_TEST262_TARGET: &str = "test262/test/language/statements/if";

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if matches!(args.get(1).map(String::as_str), Some("--help" | "-h")) {
        print_usage(&args[0]);
        return;
    }

    if args.get(1).map(String::as_str) == Some("--test262") {
        run_test262(args.get(2).map(String::as_str));
        return;
    }

    println!("JS-Rust Engine (Toy prototype)");
    println!(
        "Use --test262 [file-or-dir] to run Test262. Default target: {}",
        DEFAULT_TEST262_TARGET
    );

    let code = if args.len() > 1 {
        std::fs::read_to_string(&args[1]).unwrap_or_else(|_| "".to_string())
    } else {
        r#"
            var r1 = eval('1; if (true) { }');
            print("r1:", r1);
            print("r1 === undefined:", r1 === undefined);
            
            var r2 = eval('2; if (true) { 3; }');
            print("r2:", r2);
            print("r2 === 3:", r2 === 3);
        "#.to_string()
    };

    let lexer = Lexer::new(&code);
    let mut parser = Parser::new(lexer);
    match parser.parse_program() {
        Ok(program) => {
            let mut interpreter = Interpreter::new();
            match interpreter.evaluate_program(&program) {
                Ok(value) => println!("Return Value: {}", value),
                Err(e) => eprintln!("Runtime Error: {}", e.to_string_js()),
            }
        }
        Err(e) => eprintln!("Syntax Error: {}", e),
    }
}

fn run_test262(target: Option<&str>) {
    let test_target = match target {
        Some(target) => target,
        None => {
            println!(
                "No Test262 target provided, defaulting to {}",
                DEFAULT_TEST262_TARGET
            );
            DEFAULT_TEST262_TARGET
        }
    };

    let target_path = Path::new(test_target);
    let target_kind = if target_path.is_file() {
        "file"
    } else if target_path.is_dir() {
        "directory"
    } else {
        "path"
    };

    println!("Running Test262 {} target: {}", target_kind, test_target);
    println!("Using harness directory: {}", TEST262_HARNESS_PATH);

    let runner = Test262Runner::new(TEST262_HARNESS_PATH);
    if let Err(error) = runner.run_tests(test_target) {
        eprintln!("Test262 run failed: {}", error);
        std::process::exit(1);
    }
}

fn print_usage(program_name: &str) {
    println!("Usage: {} [--test262 [file-or-dir]]", program_name);
    println!();
    println!("Options:");
    println!(
        "  --test262 [file-or-dir]  Run Test262 on a single file or a directory tree"
    );
    println!("                          Default target: {}", DEFAULT_TEST262_TARGET);
    println!("  -h, --help              Show this help message");
}
