use std::process::{Command, Stdio};

const UIUAC: &str = env!("CARGO_BIN_EXE_uiuac");

macro_rules! compile_tests {
    ($($name:ident, $ua_path:expr, $c_path:expr;)*) => {
        $(
            #[test]
            fn $name() {
                let bin_path = concat!(env!("CARGO_TARGET_TMPDIR"), "/", stringify!($name));
                let compile_success = Command::new(UIUAC)
                    .env("UIUAC_INSERT_TEST_OUTPUTS", "1")
                    .arg("compile")
                    .arg($ua_path)
                    .arg("-o")
                    .arg(bin_path)
                    .arg("--cc-arg")
                    .arg($c_path)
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
                assert!(run_result.status.success(), "{stderr}");
            }
        )+
    };
}

include!(concat!(env!("OUT_DIR"), "/compile_tests.rs"));
