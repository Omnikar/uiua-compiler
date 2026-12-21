use itertools::Itertools;
use std::ffi::OsStr;
use std::io::Write;
use std::process::{Command, Stdio};

pub fn compile_c(
    text: &str,
    output_path: impl AsRef<OsStr>,
    extra_args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> std::io::Result<()> {
    let tempdir = tempfile::tempdir()?;
    let runtime_dir = include_dir::include_dir!("runtime");
    runtime_dir.extract(tempdir.path())?;
    let c_files = runtime_dir
        .find("**/*.c")
        .unwrap()
        .map(|x| tempdir.path().join(x.path()))
        .collect_vec();

    let c_compiler = std::env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let mut cmd = Command::new(c_compiler)
        .stdin(Stdio::piped())
        .arg("-I")
        .arg(tempdir.path())
        .args(c_files)
        .args(["-x", "c", "-"])
        .arg("-o")
        .arg(output_path)
        .args(extra_args)
        .spawn()?;

    let mut stdin = cmd.stdin.as_ref().unwrap();
    write!(stdin, "{text}")?;

    cmd.wait()?;

    Ok(())
}
