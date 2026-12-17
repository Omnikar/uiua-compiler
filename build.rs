fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(feature = "lsp")]
    get_externals::get_externals();
}

#[cfg(feature = "lsp")]
mod get_externals {

    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::env;
    use std::path::PathBuf;

    use sha2::{Digest, Sha256};

    #[derive(serde::Deserialize)]
    struct Resource {
        url: String,
        destination: String,
        checksum: String,
    }

    #[derive(serde::Deserialize)]
    struct Externals {
        resource: Vec<Resource>,
    }

    pub fn get_externals() {
        {
            let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
            let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("js");
            println!("cargo::rerun-if-changed={}", out_dir.display());
            println!("cargo::rerun-if-changed=externals.toml",);

            std::fs::create_dir_all(&out_dir).expect("Failed to create output directory");

            let externals_str = std::fs::read_to_string(manifest_dir.join("externals.toml"))
                .expect("No externals.toml; cannot fetch external resources");
            let externals: Externals =
                toml::from_str(&externals_str).expect("Could not deserialize config");
            let externals = externals
                .resource
                .into_iter()
                .filter(|x| {
                    std::fs::read_to_string(out_dir.join(x.destination.clone()))
                        .ok()
                        .filter(|f| STANDARD.encode(Sha256::digest(f.as_bytes())) == x.checksum)
                        .is_none()
                })
                .collect::<Vec<_>>();

            let responses = externals
                .iter()
                .map(|x| {
                    ureq::get(&x.url)
                        .call()
                        .unwrap()
                        .body_mut()
                        .read_to_string()
                        .unwrap()
                })
                .collect::<Vec<_>>();

            for (response, resource) in responses.iter().zip(externals.iter()) {
                if STANDARD.encode(Sha256::digest(response.as_bytes())) != resource.checksum {
                    panic!("Resource checksum did not match.");
                }
            }
            for (response, resource) in responses.iter().zip(externals) {
                std::fs::write(out_dir.join(resource.destination), response)
                    .expect("Failed to write file");
            }
        }
    }
}
