use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_uiuac");

macro_rules! compile_tests {
    ($dir:ident; $($name:ident),+$(,)?) => {
        $(
            #[test]
            fn $name() {
                let bin_path = concat!(env!("CARGO_TARGET_TMPDIR"), "/", stringify!($name));
                let compile_success = Command::new(BIN)
                    .env("UIUAC_INSERT_TEST_OUTPUTS", "1")
                    .arg("compile")
                    .arg(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/tests/",
                        stringify!($dir),
                        "/",
                        stringify!($name),
                        ".ua",
                    ))
                    .arg("-o")
                    .arg(&bin_path)
                    .arg("--cc-arg")
                    .arg(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/tests/",
                        stringify!($dir),
                        "/",
                        stringify!($name),
                        ".c",
                    ))
                    .status()
                    .unwrap()
                    .success();
                assert!(compile_success);

                let run_success = Command::new(bin_path)
                    .stdout(Stdio::null())
                    .status()
                    .unwrap()
                    .success();
                assert!(run_success);
            }
        )+
    };
}

compile_tests! {
    pervasive_monadic;
    negate,
}

compile_tests! {
    array_monadic;
    len, shape, range,
}
