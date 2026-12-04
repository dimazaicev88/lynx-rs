mod ast;
mod checker;
mod error;
mod generator;
mod lexer;
mod parser;

pub use error::CompileError;

use checker::Checker;
use generator::Generator;
use lexer::Lexer;
use parser::Parser;

pub fn transpile(source: &str) -> Result<String, CompileError> {
    let tokens = Lexer::new(source).tokenize()?;
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program()?;
    Checker::new().check_program(&program)?;
    Ok(Generator::new().generate(&program))
}
