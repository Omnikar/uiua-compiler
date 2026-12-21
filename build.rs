fn main() {
    #[cfg(feature = "lsp")]
    if let Err(err) = fetch_externals::fetch_externals() {
        for err_line in err.to_string().lines() {
            println!("cargo::error={err_line}");
        }
    }
}

#[cfg(feature = "lsp")]
mod fetch_externals {
    use anyhow::{Context, Result, bail};
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha256};
    use std::env;
    use std::path::PathBuf;

    const DEPS_FILE: &str = "src/lsp/external-deps.toml";
    const PROVIDED_EXTERNAL_DEPS_VAR: &str = "UIUAC_EXTERNAL_DEPS_DIR";

    #[derive(serde::Deserialize)]
    struct Resource {
        url: String,
        destination: String,
        checksum: String,
    }

    #[derive(serde::Deserialize)]
    struct Externals {
        #[serde(rename = "resource")]
        resources: Vec<Resource>,
    }

    pub fn fetch_externals() -> Result<()> {
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("external-deps");
        println!("cargo::rerun-if-changed={DEPS_FILE}");
        println!("cargo::rerun-if-env-changed={PROVIDED_EXTERNAL_DEPS_VAR}");

        std::fs::create_dir_all(&out_dir).context("Failed to create output directory")?;

        let externals_str = std::fs::read_to_string(manifest_dir.join(DEPS_FILE))
            .with_context(|| format!("Missing external dependencies file at {DEPS_FILE}"))?;
        let externals: Externals = toml::from_str(&externals_str)
            .context("Could not deserialize external dependencies file")?;

        let externals_to_fetch = externals
            .resources
            .into_iter()
            .filter(|x| {
                !std::fs::read_to_string(out_dir.join(&x.destination))
                    .is_ok_and(|f| STANDARD.encode(Sha256::digest(f.as_bytes())) == x.checksum)
            })
            .collect::<Vec<_>>();

        let responses = if let Ok(provided_deps_dir) = std::env::var(PROVIDED_EXTERNAL_DEPS_VAR) {
            let provided_deps_dir = PathBuf::from(provided_deps_dir);
            externals_to_fetch
                .iter()
                .map(|x| {
                    std::fs::read(provided_deps_dir.join(&x.destination))
                        .context("Failed to read provided external resource")
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            externals_to_fetch
            .iter()
            .map(|x| ureq::get(&x.url)
                .call()
                .context("Building with LSP features requires downloading external dependencies. Verify that you have an internet connection or build with the `lsp` feature disabled.")?
                .into_body()
                .read_to_vec()
                .context("Failed to read external resource")
            )
            .collect::<Result<Vec<_>>>()?
        };

        for (response, resource) in responses.iter().zip(externals_to_fetch.iter()) {
            let response_checksum = STANDARD.encode(Sha256::digest(response));
            if response_checksum != resource.checksum {
                bail!(
                    "Resource checksum for {:?} did not match.\nExpected:\t{}\nFound:\t{}",
                    resource.destination,
                    resource.checksum,
                    response_checksum
                );
            }
        }
        for (response, resource) in responses.iter().zip(externals_to_fetch) {
            std::fs::write(out_dir.join(&resource.destination), response).with_context(|| {
                format!("Failed to write resource file {:?}", resource.destination)
            })?;
        }

        Ok(())
    }
}
