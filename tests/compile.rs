use std::path::PathBuf;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_uiuac");

macro_rules! compile_tests {
    ($dir:ident; $($name:ident),+$(,)?) => {
        $(
            #[test]
            fn $name() {
                let tempdir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
                let bin_path = tempdir.join(stringify!($name));

                let compile_success = Command::new(BIN)
                    .env("UIUAC_INSERT_TEST_OUTPUTS", "1")
                    .arg("compile")
                    .arg(concat!("tests/", stringify!($dir), "/", stringify!($name), ".ua"))
                    .arg("-o")
                    .arg(&bin_path)
                    .arg("--cc-arg")
                    .arg(concat!("tests/", stringify!($dir), "/", stringify!($name), ".c"))
                    .spawn()
                    .unwrap()
                    .wait()
                    .unwrap()
                    .success();
                assert!(compile_success);

                let run_success = Command::new(bin_path)
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap()
                    .wait()
                    .unwrap()
                    .success();
                assert!(run_success);
            }
        )+
    };
}

compile_tests! {
    array_monadic;
    len, shape, range,
}
