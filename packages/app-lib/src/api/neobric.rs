//! Neobric loader support.
//!
//! Neobric ships a self-contained installer JAR. It contains the authoritative
//! version profile and every kernel dependency jar, so the launcher can turn
//! that payload into a native loader profile without running a second Java
//! process: the bundled jars are staged into the library directory and the
//! profile is merged with the vanilla version like any other loader.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use chrono::Utc;
use daedalus::minecraft::{
    Argument, ArgumentType, Library, LibraryDownload, LibraryDownloads,
    VersionType,
};
use daedalus::modded::{
    LoaderVersion, Manifest, PartialVersionInfo,
    Version as LoaderManifestVersion,
};
use serde::Deserialize;
use serde_json::Value;

use crate::State;
use crate::api::loader_metadata::{
    InstallerArtifact, persist_installer_artifacts,
};
use crate::util::fetch::{FetchSemaphore, fetch, fetch_json};

const NEBRIC_RELEASE_API: &str =
    "https://api.github.com/repos/SYSTEM-WIN-ZDY/Neobric/releases/latest";

#[derive(Deserialize)]
struct GithubRelease {
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

#[derive(Deserialize)]
struct GithubReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct NeobricVersionManifest {
    version: String,
    minecraft: String,
    assets: HashMap<String, String>,
}

struct NeobricRelease {
    version: NeobricVersionManifest,
    manifest_url: String,
}

async fn fetch_json_from<T: serde::de::DeserializeOwned>(
    url: &str,
    fetch_semaphore: &FetchSemaphore,
) -> crate::Result<T> {
    fetch_json(reqwest::Method::GET, url, None, None, None, fetch_semaphore)
        .await
}

/// Resolves the newest usable Neobric release. Neobric publishes one
/// `version-<version>.json` asset per build; the newest one is authoritative.
async fn resolve_release(
    fetch_semaphore: &FetchSemaphore,
) -> crate::Result<NeobricRelease> {
    let release: GithubRelease =
        fetch_json_from(NEBRIC_RELEASE_API, fetch_semaphore).await?;
    let mut manifests: Vec<(Vec<u64>, &GithubReleaseAsset)> = release
        .assets
        .iter()
        .filter_map(|asset| {
            let version =
                asset.name.strip_prefix("version-")?.strip_suffix(".json")?;
            let segments = version
                .split('.')
                .map(|segment| segment.parse::<u64>().ok())
                .collect::<Option<Vec<_>>>()?;
            Some((segments, asset))
        })
        .collect();
    manifests.sort_by(|left, right| left.0.cmp(&right.0));
    let asset = manifests.last().map(|(_, asset)| *asset).ok_or_else(|| {
        crate::ErrorKind::OtherError(
            "Neobric release has no version manifest".to_string(),
        )
        .as_error()
    })?;
    let version: NeobricVersionManifest =
        fetch_json_from(&asset.browser_download_url, fetch_semaphore).await?;
    Ok(NeobricRelease {
        version,
        manifest_url: asset.browser_download_url.clone(),
    })
}

/// Builds a launcher-meta style manifest for Neobric from its latest release.
pub(crate) async fn fetch_manifest(
    game_version: Option<&str>,
    fetch_semaphore: &FetchSemaphore,
) -> crate::Result<Manifest> {
    let release = resolve_release(fetch_semaphore).await?;
    if game_version
        .is_some_and(|requested| requested != release.version.minecraft)
    {
        return Ok(Manifest {
            game_versions: vec![LoaderManifestVersion {
                id: game_version.unwrap_or_default().to_string(),
                stable: true,
                version_group: None,
                loaders: Vec::new(),
            }],
            version_groups: Vec::new(),
        });
    }
    Ok(Manifest {
        game_versions: vec![LoaderManifestVersion {
            id: release.version.minecraft.clone(),
            stable: true,
            version_group: None,
            loaders: vec![LoaderVersion {
                id: release.version.version.clone(),
                url: release.manifest_url,
                stable: true,
                profile_source: Default::default(),
                fallback_url: None,
            }],
        }],
        version_groups: Vec::new(),
    })
}

struct BundledInstaller {
    profile: Value,
    libraries: Vec<LibraryEntry>,
}

#[derive(Clone, Deserialize)]
struct LibraryEntry {
    coordinate: String,
    resource: String,
    path: String,
    #[serde(default)]
    sha1: String,
    #[serde(default)]
    size: u32,
}

fn parse_installer(bytes: &[u8]) -> crate::Result<BundledInstaller> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| {
            crate::ErrorKind::OtherError(format!(
                "Failed to open Neobric installer: {error}"
            ))
            .as_error()
        })?;
    let mut read = |name: &str| -> crate::Result<Vec<u8>> {
        let mut entry = archive.by_name(name).map_err(|error| {
            crate::ErrorKind::OtherError(format!(
                "Neobric installer is missing {name}: {error}"
            ))
            .as_error()
        })?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        Ok(data)
    };
    let profile: Value = serde_json::from_slice(&read("version.json")?)?;
    let libraries: Vec<LibraryEntry> =
        serde_json::from_slice(&read("neobric-kernel-libraries.json")?)?;
    Ok(BundledInstaller { profile, libraries })
}

fn extract_bundled_jars(
    bytes: &[u8],
    entries: &[LibraryEntry],
) -> crate::Result<Vec<InstallerArtifact>> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| {
            crate::ErrorKind::OtherError(format!(
                "Failed to open Neobric installer: {error}"
            ))
            .as_error()
        })?;
    entries
        .iter()
        .map(|entry| {
            let mut file = archive
                .by_name(entry.resource.trim_start_matches('/'))
                .map_err(|error| {
                    crate::ErrorKind::OtherError(format!(
                        "Neobric installer is missing {}: {error}",
                        entry.resource
                    ))
                    .as_error()
                })?;
            let mut data = Vec::new();
            file.read_to_end(&mut data)?;
            Ok(InstallerArtifact {
                coordinate: entry.coordinate.clone(),
                data,
            })
        })
        .collect()
}

/// Resolves the Neobric installer payload into a partial version profile and
/// stages its bundled jars into the shared library directory.
pub(crate) async fn resolve_loader_profile(
    state: &State,
) -> crate::Result<PartialVersionInfo> {
    let release = resolve_release(&state.api_semaphore).await?;
    let installer_url = release
        .version
        .assets
        .get("kernel-installer.jar")
        .ok_or_else(|| {
            crate::ErrorKind::OtherError(
                "Neobric release has no kernel installer".to_string(),
            )
            .as_error()
        })?
        .clone();
    let bytes =
        fetch(&installer_url, None, None, None, &state.api_semaphore).await?;
    let installer_copy = bytes.to_vec();
    let bundled =
        tokio::task::spawn_blocking(move || parse_installer(&bytes)).await??;
    let artifacts = tokio::task::spawn_blocking({
        let bytes = installer_copy;
        let entries = bundled.libraries.clone();
        move || extract_bundled_jars(&bytes, &entries)
    })
    .await??;
    persist_installer_artifacts(state, &artifacts).await?;

    build_profile(&bundled.profile, &bundled.libraries, &release.version)
}

fn build_profile(
    profile: &Value,
    bundled: &[LibraryEntry],
    release: &NeobricVersionManifest,
) -> crate::Result<PartialVersionInfo> {
    let minecraft = profile
        .get("inheritsFrom")
        .and_then(Value::as_str)
        .unwrap_or(&release.minecraft)
        .to_string();
    let id = profile
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("neobric")
        .to_string();
    let main_class = profile
        .get("mainClass")
        .and_then(Value::as_str)
        .unwrap_or("net.neobric.kernel.boot.KernelClientLaunch")
        .to_string();

    let mut libraries = Vec::new();
    let mut urls: HashMap<String, String> = HashMap::new();
    for (key, url) in &release.assets {
        if let Some(name) = key.strip_suffix(".jar") {
            urls.insert(name.to_string(), url.clone());
        }
    }
    for entry in bundled {
        let artifact = entry.coordinate.split(':').nth(1).unwrap_or_default();
        let url = urls
            .iter()
            .find(|(name, _)| name.starts_with(artifact))
            .map(|(_, url)| url.clone());
        let downloadable = entry.coordinate.starts_with("net.neobric:")
            && artifact != "neobric-kernel";
        libraries.push(Library {
            downloads: Some(LibraryDownloads {
                artifact: Some(LibraryDownload {
                    path: Some(entry.path.clone()),
                    sha1: entry.sha1.clone(),
                    size: entry.size,
                    url: url.unwrap_or_default(),
                }),
                classifiers: None,
            }),
            extract: None,
            name: entry.coordinate.clone(),
            url: None,
            natives: None,
            rules: None,
            checksums: None,
            include_in_classpath: true,
            downloadable,
        });
    }

    let mut arguments = HashMap::new();
    if let Some(raw_args) = profile.get("arguments") {
        for (key, values) in raw_args.as_object().into_iter().flatten() {
            let type_ = match key.as_str() {
                "game" => ArgumentType::Game,
                "jvm" => ArgumentType::Jvm,
                _ => continue,
            };
            let args = values
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|value| value.as_str())
                .map(|value| {
                    Argument::Normal(
                        value.replace("${library_paths}", "${classpath}"),
                    )
                })
                .collect();
            arguments.insert(type_, args);
        }
    }

    let now = Utc::now();
    Ok(PartialVersionInfo {
        id,
        inherits_from: minecraft,
        release_time: now,
        time: now,
        main_class: Some(main_class),
        minecraft_arguments: profile
            .get("minecraftArguments")
            .and_then(Value::as_str)
            .map(str::to_string),
        arguments: Some(arguments),
        libraries,
        java_version: None,
        type_: VersionType::Release,
        data: None,
        processors: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_profile_from_the_installer_payload() {
        let profile: Value = serde_json::json!({
            "id": "26.2-neobric",
            "inheritsFrom": "26.2",
            "mainClass": "net.neobric.kernel.boot.KernelClientLaunch",
            "arguments": {
                "game": [
                    "--gameJar",
                    "${library_directory}/net/neobric/patched-mc-neoforge/26.2/patched.jar",
                    "--libraryPath",
                    "${library_paths}"
                ],
                "jvm": []
            }
        });
        let bundled = vec![LibraryEntry {
            coordinate: "net.neobric:neobric-kernel:0.3.16".to_string(),
            resource: "/maven/net/neobric/neobric-kernel.jar".to_string(),
            path: "net/neobric/neobric-kernel/0.3.16/neobric-kernel-0.3.16.jar"
                .to_string(),
            sha1: "abc".to_string(),
            size: 1,
        }];
        let release = NeobricVersionManifest {
            version: "0.3.16".to_string(),
            minecraft: "26.2".to_string(),
            assets: HashMap::new(),
        };

        let built = build_profile(&profile, &bundled, &release).unwrap();
        assert_eq!(built.id, "26.2-neobric");
        assert_eq!(built.inherits_from, "26.2");
        assert_eq!(
            built.main_class.as_deref(),
            Some("net.neobric.kernel.boot.KernelClientLaunch")
        );
        assert_eq!(built.libraries.len(), 1);
        fn plain(arg: &Argument) -> Option<&str> {
            match arg {
                Argument::Normal(value) => Some(value.as_str()),
                Argument::Ruled { .. } => None,
            }
        }
        let game_args = &built.arguments.unwrap()[&ArgumentType::Game];
        assert!(
            plain(&game_args[1])
                .is_some_and(|value| value.contains("${library_directory}"))
        );
        assert_eq!(plain(&game_args[3]), Some("${classpath}"));
    }
}
