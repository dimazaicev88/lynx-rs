mod compiler;

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;

struct Options {
    input: String,
    output: Option<String>,
    check_only: bool,
}

enum Action {
    Run(Options),
    Version,
    Help,
}

fn usage() -> &'static str {
    "Usage: lynxc [-check] [-o <file>] [-version] <file.lynx|->"
}

fn parse_arguments() -> Result<Action, String> {
    let mut arguments = env::args().skip(1);
    let mut input = None;
    let mut output = None;
    let mut check_only = false;

    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-check" => check_only = true,
            "-version" => return Ok(Action::Version),
            "-h" | "--help" => return Ok(Action::Help),
            "-o" => {
                let Some(path) = arguments.next() else {
                    return Err("option -o requires a file path".to_string());
                };
                if output.replace(path).is_some() {
                    return Err("option -o may be specified only once".to_string());
                }
            }
            "-" => {
                if input.replace(argument).is_some() {
                    return Err("exactly one input file is required".to_string());
                }
            }
            _ if argument.starts_with('-') => {
                return Err(format!("unknown option `{argument}`"));
            }
            _ => {
                if input.replace(argument).is_some() {
                    return Err("exactly one input file is required".to_string());
                }
            }
        }
    }

    let input = input.ok_or_else(|| "missing input file".to_string())?;
    Ok(Action::Run(Options {
        input,
        output,
        check_only,
    }))
}

fn read_source(path: &str) -> io::Result<String> {
    if path == "-" {
        let mut source = String::new();
        io::stdin().read_to_string(&mut source)?;
        Ok(source)
    } else {
        fs::read_to_string(path)
    }
}

fn run(options: Options) -> Result<(), ExitCode> {
    if options.input != "-" {
        return run_project(options);
    }
    let source = read_source(&options.input).map_err(|error| {
        eprintln!("stdin: {error}");
        ExitCode::FAILURE
    })?;
    let javascript = compiler::transpile(&source).map_err(|error| {
        eprintln!("{}", error.render("<stdin>", &source));
        ExitCode::FAILURE
    })?;
    if options.check_only {
        return Ok(());
    }
    if let Some(path) = options.output {
        fs::write(&path, javascript).map_err(|error| {
            eprintln!("{path}: {error}");
            ExitCode::FAILURE
        })?;
    } else {
        io::stdout()
            .write_all(javascript.as_bytes())
            .map_err(|error| {
                eprintln!("stdout: {error}");
                ExitCode::FAILURE
            })?;
    }
    Ok(())
}

fn run_project(options: Options) -> Result<(), ExitCode> {
    let project =
        compiler::transpile_project(std::path::Path::new(&options.input)).map_err(|error| {
            eprintln!("{error}");
            ExitCode::FAILURE
        })?;
    if options.check_only {
        return Ok(());
    }
    if let Some(output) = options.output {
        if project.modules.len() == 1 && output.ends_with(".js") {
            fs::write(&output, &project.modules[0].javascript).map_err(|error| {
                eprintln!("{output}: {error}");
                ExitCode::FAILURE
            })?;
        } else {
            fs::create_dir_all(&output).map_err(|error| {
                eprintln!("{output}: {error}");
                ExitCode::FAILURE
            })?;
            for module in project.modules {
                let path = std::path::Path::new(&output).join(module.path);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|error| {
                        eprintln!("{}: {error}", parent.display());
                        ExitCode::FAILURE
                    })?;
                }
                fs::write(&path, module.javascript).map_err(|error| {
                    eprintln!("{}: {error}", path.display());
                    ExitCode::FAILURE
                })?;
            }
        }
    } else if project.modules.len() == 1 {
        io::stdout()
            .write_all(project.modules[0].javascript.as_bytes())
            .map_err(|error| {
                eprintln!("stdout: {error}");
                ExitCode::FAILURE
            })?;
    } else {
        eprintln!("a multi-module project requires `-o <directory>`");
        return Err(ExitCode::FAILURE);
    }
    Ok(())
}

fn main() -> ExitCode {
    match parse_arguments() {
        Ok(Action::Version) => {
            println!("lynxc {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Action::Help) => {
            println!("{}", usage());
            ExitCode::SUCCESS
        }
        Ok(Action::Run(options)) => match run(options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(error) => {
            eprintln!("error: {error}\n{}", usage());
            ExitCode::from(2)
        }
    }
}
