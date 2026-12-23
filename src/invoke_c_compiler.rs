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

    let c_compiler = std::env::var_os("CC").unwrap_or_else(|| {
        cfg_select! {
            windows => "clang",
            _ => "cc"
        }
        .into()
    });

    let mut cmd = Command::new(c_compiler);
    cmd.stdin(Stdio::piped())
        .arg("-I")
        .arg(tempdir.path())
        .args(c_files)
        .args(["-x", "c", "-"])
        .arg("-o")
        .arg(output_path);
    #[cfg(target_os = "linux")]
    cmd.arg("-lm");
    cmd.args(extra_args);

    let mut process = cmd.spawn()?;

    let mut stdin = process.stdin.as_ref().unwrap();
    write!(stdin, "{text}")?;

    let exit_status = process.wait()?;

    if exit_status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "C compiler exited with status {exit_status}"
        )))
    }
}
