pub mod compiler;
pub mod js_transpiler;
pub mod lasml;
pub mod lexer;
pub mod parser;

pub use compiler::{compile_las, CompileError};
pub use js_transpiler::transpile_js_to_las;
pub use lasml::{compile_lasml_to_html, LasmlBundle};
pub use parser::{parse_las, ParseError};

/// Compiles LampScript (`.las`) source code directly into `LMP0` bytecode program.
pub fn build_las_program(source: &str) -> Result<lampscript_vm::LampProgram, String> {
    let stmts = parse_las(source).map_err(|e| e.to_string())?;
    compile_las(&stmts).map_err(|e| e.to_string())
}

/// Transpiles JavaScript source into safe LampScript (`.las`) and compiles it to `LMP0` bytecode.
pub fn build_js_via_las(js_source: &str) -> Result<(String, lampscript_vm::LampProgram), String> {
    let las_source = transpile_js_to_las(js_source);
    let program = build_las_program(&las_source)?;
    Ok((las_source, program))
}
