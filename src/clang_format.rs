use std::io::Write;
use std::process::{Command, Stdio};

const CONFIG: &str = "{
    BasedOnStyle: LLVM, \
    ColumnLimit: 100, \
    IndentWidth: 2, \
    ContinuationIndentWidth: 2, \
    Cpp11BracedListStyle: false, \
    AlignAfterOpenBracket: false, \
    BinPackParameters: false, \
    BinPackArguments: false, \
    AllowAllArgumentsOnNextLine: false, \
    AllowAllParametersOfDeclarationOnNextLine: false, \
    DerivePointerAlignment: false, \
    PointerAlignment: Left
}";

pub fn format_c(code: String) -> String {
    try_format(&code).unwrap_or(code)
}

fn try_format(code: &str) -> Option<String> {
    let mut child = Command::new("clang-format")
        .arg(format!("--style={CONFIG}"))
        .arg("--assume-filename=out.c")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(code.as_bytes()).ok()?;
    }

    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }

    String::from_utf8(output.stdout).ok()
}
