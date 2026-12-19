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

    const DEPS_FILE: &str = "src/lsp/external-js-deps.toml";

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
        let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("js");
        println!("cargo::rerun-if-changed={DEPS_FILE}",);

        std::fs::create_dir_all(&out_dir).context("Failed to create output directory")?;

        let externals_str = std::fs::read_to_string(manifest_dir.join(DEPS_FILE))
            .with_context(|| format!("Missing external JS dependencies file at {DEPS_FILE}"))?;
        let externals: Externals = toml::from_str(&externals_str)
            .context("Could not deserialize external JS dependencies file")?;
        let externals_to_fetch = externals
            .resources
            .into_iter()
            .filter(|x| {
                !std::fs::read_to_string(out_dir.join(&x.destination))
                    .is_ok_and(|f| STANDARD.encode(Sha256::digest(f.as_bytes())) == x.checksum)
            })
            .collect::<Vec<_>>();

        let responses = externals_to_fetch
            .iter()
            .map(|x| ureq::get(&x.url)
                .call()
                .context("Building with LSP features requires downloading external dependencies. Verify that you have an internet connection or build with the `lsp` feature disabled.")?
                .into_body()
                .read_to_string()
                .context("Failed to read external resource")
            )
            .collect::<Result<Vec<_>>>()?;

        for (response, resource) in responses.iter().zip(externals_to_fetch.iter()) {
            let response_checksum = STANDARD.encode(Sha256::digest(response.as_bytes()));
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
