use std::process::{Command, Stdio};

const UIUAC: &str = env!("CARGO_BIN_EXE_uiuac");

macro_rules! compile_tests {
    ($dir:ident; $($name:ident$(($status:expr))?),+$(,)?) => {
        $(
            #[test]
            fn $name() {
                let bin_path = concat!(env!("CARGO_TARGET_TMPDIR"), "/", stringify!($name));
                let compile_success = Command::new(UIUAC)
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
                    .arg(bin_path)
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

                let run_result = Command::new(bin_path)
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap()
                    .wait_with_output()
                    .unwrap();
                let stderr = String::from_utf8_lossy(&run_result.stderr);
                #[allow(unused)]
                let mut expected_status = 0;
                $(expected_status = $status;)?
                assert_eq!(run_result.status.code(), Some(expected_status), "{stderr}");
            }
        )+
    };
}

compile_tests! {
    pervasive_monadic;
    negate,
    sign,
    abs,
}

compile_tests! {
    array_monadic;
    len, shape, range, first, first_err(1)
}
