use {
    crate::{
        config::{Config, Manifest, PackageManager, WithPath},
        VERSION,
    },
    anyhow::{anyhow, Result},
    semver::{Op, Version, VersionReq},
    std::{fs, path::Path},
};

/// Check whether `overflow-checks` codegen option is enabled.
///
/// <https://doc.rust-lang.org/rustc/codegen-options/index.html#overflow-checks>
pub fn check_overflow(cargo_toml_path: impl AsRef<Path>) -> Result<bool> {
    Manifest::from_path(cargo_toml_path)?
        .profile
        .release
        .as_ref()
        .and_then(|profile| profile.overflow_checks)
        .ok_or(anyhow!(
            "`overflow-checks` is not enabled. To enable, \
             add:\n\n[profile.release]\noverflow-checks = true\n\nin workspace root Cargo.toml",
        ))
}

/// Check whether there is a mismatch between the current CLI version and:
///
/// - `anchor-lang` / `anchor-lang-v2` crate version
/// - `@anchor-lang/core` package version
///
/// This function logs warnings in the case of a mismatch.
pub fn check_anchor_version(cfg: &WithPath<Config>) -> Result<()> {
    let cli_version = Version::parse(VERSION)?;

    // Check lang crate. Probes both v1 and v2 dep names independently so a
    // mid-migration workspace that contains programs of both generations
    // still gets one warning per mismatched generation.
    let manifests: Vec<cargo_toml::Manifest> = cfg
        .get_program_list()?
        .into_iter()
        .map(|path| path.join("Cargo.toml"))
        .filter_map(|path| cargo_toml::Manifest::from_path(path).ok())
        .collect();

    for dep_name in ["anchor-lang", "anchor-lang-v2"] {
        let mismatched = manifests
            .iter()
            .filter_map(|m| m.dependencies.get(dep_name))
            .filter_map(|dep| Version::parse(dep.req()).ok())
            .find(|ver| ver != &cli_version);
        if let Some(ver) = mismatched {
            eprintln!(
                "WARNING: `{dep_name}` version({ver}) and the current CLI version({cli_version}) \
                 don't match.\n\n\tThis can lead to unwanted behavior. To use the same CLI \
                 version, add:\n\n\t[toolchain]\n\tanchor_version = \"{ver}\"\n\n\tto \
                 Anchor.toml\n"
            );
        }
    }

    // Check TS package
    let package_json = {
        let package_json_path = cfg.path().parent().unwrap().join("package.json");
        let package_json_content = fs::read_to_string(package_json_path)?;
        serde_json::from_str::<serde_json::Value>(&package_json_content)?
    };
    let mismatched_ts_version = package_json
        .get("dependencies")
        .and_then(|deps| deps.get("@anchor-lang/core"))
        .and_then(|ver| ver.as_str())
        .and_then(|ver| VersionReq::parse(ver).ok())
        .filter(|ver| !ver.matches(&cli_version));

    if let Some(ver) = mismatched_ts_version {
        // Cosmetic hint only. Prefer what Anchor.toml says the project uses;
        // otherwise default the suggestion to `npm` since it ships with Node.
        // Not using `resolve_package_manager` here — probing PATH for a
        // warning message would be overkill.
        let update_cmd = match cfg
            .toolchain
            .package_manager
            .clone()
            .unwrap_or(PackageManager::NPM)
        {
            PackageManager::NPM => "npm update",
            PackageManager::Yarn => "yarn upgrade",
            PackageManager::PNPM => "pnpm update",
            PackageManager::Bun => "bun update",
        };

        eprintln!(
            "WARNING: `@anchor-lang/core` version({ver}) and the current CLI \
             version({cli_version}) don't match.\n\n\tThis can lead to unwanted behavior. To fix, \
             upgrade the package by running:\n\n\t{update_cmd} @anchor-lang/core@{cli_version}\n"
        );
    }

    Ok(())
}

/// Check for potential dependency improvements.
///
/// The main problem people will run into with Solana version bumps is that the `solana-program` version
/// specified in users' `Cargo.toml` might be incompatible with `anchor-lang`'s dependency.
/// To fix this and similar problems, users should use the crates exported from `anchor-lang` or
/// `anchor-spl` when possible.
pub fn check_deps(cfg: &WithPath<Config>) -> Result<()> {
    // Check `solana-program`
    /// Check if this version requirement matches the one listed in our workspace
    fn compatible_solana_program(version_req: &str) -> bool {
        let Ok(req) = VersionReq::parse(version_req) else {
            // Assume incompatible if parsing fails
            return false;
        };
        let version = include_str!("../solana-program-version").trim();
        let workspace_solana_prog_version = semver::Version::parse(version).unwrap();
        req.matches(&workspace_solana_prog_version)
    }

    cfg.get_program_list()?
        .into_iter()
        .map(|path| path.join("Cargo.toml"))
        .map(cargo_toml::Manifest::from_path)
        .map(|man| man.map_err(|e| anyhow!("Failed to read manifest: {e}")))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|man| {
            man.dependencies
                .get("solana-program")
                .is_some_and(|dep| match dep {
                    cargo_toml::Dependency::Simple(version) => !compatible_solana_program(version),
                    cargo_toml::Dependency::Detailed(detail) => {
                        if let Some(version) = &detail.version {
                            !compatible_solana_program(version)
                        } else {
                            // Conservatively warn on non-version dependencies
                            true
                        }
                    }
                    // Conservatively warn on inherited dependencies
                    _ => true,
                })
        })
        .for_each(|man| {
            eprintln!(
                "WARNING: Adding `solana-program` as a separate dependency might cause \
                 conflicts.\nTo solve, remove the `solana-program` dependency and use the \
                 exported crate from `anchor-lang`.\n`use solana_program` becomes `use \
                 anchor_lang::solana_program`.\nProgram name: `{}`\n",
                man.package().name()
            )
        });

    Ok(())
}

/// Check whether the `idl-build` feature is being used correctly.
///
/// **Note:** The check expects the current directory to be a program directory.
pub fn check_idl_build_feature() -> Result<()> {
    let manifest_path = Path::new("Cargo.toml").canonicalize()?;
    let manifest = Manifest::from_path(&manifest_path)?;

    let lang_crate = if manifest.dependencies.contains_key("anchor-lang-v2") {
        "anchor-lang-v2"
    } else {
        "anchor-lang"
    };
    let spl_crates = manifest
        .dependencies
        .iter()
        .filter(|(name, dep)| spl_supports_idl_build(name, dep, &manifest_path))
        .map(|(name, _)| name);

    let Some(feature_list) = manifest.features.get("idl-build") else {
        let anchor_spl_idl_build: String = spl_crates
            .map(|name| format!(r#", "{name}/idl-build""#))
            .collect();

        return Err(anyhow!(
            r#"`idl-build` feature is missing. To solve, add

[features]
idl-build = ["{lang_crate}/idl-build"{anchor_spl_idl_build}]

in `{manifest_path:?}`."#
        ));
    };

    // Check if `idl-build` is enabled by default
    manifest
        .dependencies
        .iter()
        .filter(|(_, dep)| dep.req_features().contains(&"idl-build".into()))
        .for_each(|(name, _)| {
            eprintln!(
                "WARNING: `idl-build` feature of crate `{name}` is enabled by default. This is \
                 not the intended usage.\n\n\tTo solve, do not enable the `idl-build` feature and \
                 include crates that have `idl-build` feature in the `idl-build` feature \
                 list:\n\n\t[features]\n\tidl-build = [\"{name}/idl-build\", ...]\n"
            )
        });

    for name in spl_crates {
        let feature = format!("{name}/idl-build");
        if feature_list.contains(&feature) {
            continue;
        }
        eprintln!(
            "WARNING: `idl-build` feature of `{name}` is not enabled. This is likely to result in \
             cryptic compile errors.\n\n\tTo solve, add `{feature}` to the `idl-build` feature \
             list:\n\n\t[features]\n\tidl-build = [\"{feature}\", ...]\n"
        );
    }

    Ok(())
}

fn spl_supports_idl_build(name: &str, dep: &cargo_toml::Dependency, manifest_path: &Path) -> bool {
    let package = dep.package().unwrap_or(name);
    if !matches!(package, "anchor-spl" | "anchor-spl-v1" | "anchor-spl-v2") {
        return false;
    }

    if let Some(path) = dep.detail().and_then(|detail| detail.path.as_deref()) {
        if let Ok(spl_manifest) =
            Manifest::from_path(manifest_path.with_file_name(path).join("Cargo.toml"))
        {
            return spl_manifest.features.contains_key("idl-build");
        }
    }

    // Both generations publish as anchor-spl. Keep the legacy guidance when
    // the requirement does not identify v2 or later.
    match package {
        "anchor-spl-v1" => true,
        "anchor-spl" => !dep
            .try_req()
            .ok()
            .and_then(|req| VersionReq::parse(req).ok())
            .is_some_and(|req| {
                // A strict major-only bound like `>1` excludes every 1.x release.
                let latest_v1 = Version::new(1, u64::MAX, u64::MAX);
                req.comparators.iter().any(|cmp| match cmp.op {
                    Op::Greater => !cmp.matches(&latest_v1),
                    Op::Less | Op::LessEq => false,
                    _ => cmp.major >= 2,
                })
            }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spl_idl_build_guidance_uses_the_spl_version() {
        for (spl, expected) in [
            (r#""0.32.1""#, true),
            (r#""1.2.2""#, true),
            (r#""<2""#, true),
            (r#""<=2.0.0-rc.4""#, true),
            (r#"">1.0, <=2.0.0-rc.4""#, true),
            (r#""2.0.0-rc.4""#, false),
            (r#"">1, <=2.0.0-rc.4""#, false),
            (
                r#"{ version = "=2.0.0-rc.4", features = ["metadata"] }"#,
                false,
            ),
            (r#"">=2.0.0, <3""#, false),
            (
                r#"{ package = "anchor-spl-v1", version = "2.0.0-rc.4" }"#,
                true,
            ),
            (r#"{ git = "https://example.invalid/anchor.git" }"#, true),
        ] {
            let manifest =
                cargo_toml::Manifest::from_str(&format!("[dependencies]\nanchor-spl = {spl}\n"))
                    .unwrap();
            assert_eq!(
                spl_supports_idl_build(
                    "anchor-spl",
                    &manifest.dependencies["anchor-spl"],
                    Path::new("Cargo.toml")
                ),
                expected,
                "{spl}"
            );
        }
    }

    #[test]
    fn spl_idl_build_guidance_uses_features_for_a_renamed_path_dependency() {
        let root = tempfile::tempdir().unwrap();
        let spl = root.path().join("spl");
        fs::create_dir(&spl).unwrap();
        let manifest_path = root.path().join("Cargo.toml");
        let manifest = cargo_toml::Manifest::from_str(
            r#"[dependencies]
anchor-spl-v2 = { package = "anchor-spl-v1", path = "spl" }
"#,
        )
        .unwrap();
        let dep = &manifest.dependencies["anchor-spl-v2"];

        for (features, expected) in [("", false), ("[features]\nidl-build = []\n", true)] {
            fs::write(
                spl.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"anchor-spl-v1\"\nversion = \"2.0.0-rc.4\"\n{features}"
                ),
            )
            .unwrap();
            assert_eq!(
                spl_supports_idl_build("anchor-spl-v2", dep, &manifest_path),
                expected
            );
        }
    }
}
