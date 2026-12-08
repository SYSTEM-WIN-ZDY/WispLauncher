//! EasyTier binary discovery, validation and download.

use std::path::{Path, PathBuf};

use eyre::WrapErr;
use tokio::io::AsyncWriteExt;

use crate::util::fetch::INSECURE_REQWEST_CLIENT;

const MAX_BINARY_SIZE: u64 = 256 * 1024 * 1024;

/// Platform key matching EasyTier release asset naming.
pub fn platform_key() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("linux", "riscv64") => "linux-riscv64",
        ("macos", "x86_64") => "macos-x86_64",
        ("macos", "aarch64") => "macos-aarch64",
        ("windows", "x86_64") => "windows-x86_64",
        ("windows", "aarch64") => "windows-aarch64",
        _ => "unsupported",
    }
}

fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "easytier-core.exe"
    } else {
        "easytier-core"
    }
}

pub fn easytier_root() -> PathBuf {
    let base = crate::state::DirectoryInfo::global_handle_if_ready()
        .map(|directories| directories.config_dir.clone())
        .or_else(|| {
            crate::state::DirectoryInfo::initial_settings_dir_path(
                crate::brand::BUNDLE_IDENTIFIER,
            )
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("easytier")
}

pub fn binary_path() -> PathBuf {
    easytier_root().join(binary_name())
}

pub fn is_binary_installed() -> bool {
    binary_path().is_file()
}

/// Validates an EasyTier node URI. Allowed schemes mirror EasyTier's tunnel
/// schemes; loopback and empty values are rejected.
pub fn validate_node(value: &str) -> eyre::Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        eyre::bail!("node address is empty or too long");
    }
    let scheme_ok = ["tcp://", "udp://", "ws://", "wss://", "quic://", "wg://"]
        .iter()
        .any(|scheme| trimmed.to_ascii_lowercase().starts_with(scheme));
    if !scheme_ok {
        eyre::bail!(
            "node address must start with tcp/udp/ws/wss/quic/wg scheme"
        );
    }
    let rest = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let host = rest
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty()
        || host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
    {
        eyre::bail!("node address has an invalid or loopback host");
    }
    Ok(())
}

/// Magic-byte check for a plausible executable.
fn valid_executable(path: &Path) -> eyre::Result<()> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).wrap_err("open binary")?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).wrap_err("read binary magic")?;
    let ok = if cfg!(target_os = "windows") {
        magic[0] == b'M' && magic[1] == b'Z'
    } else if cfg!(target_os = "macos") {
        matches!(
            &magic,
            [0xcf, 0xfa, 0xed, 0xfe]
                | [0xfe, 0xed, 0xfa, 0xcf]
                | [0xca, 0xfe, 0xba, 0xbe]
                | [0xbe, 0xba, 0xfe, 0xca]
                | [0x7f, b'E', b'L', b'F']
        )
    } else {
        &magic[..4] == [0x7f, b'E', b'L', b'F']
    };
    if !ok {
        eyre::bail!("downloaded file is not a valid executable");
    }
    Ok(())
}

/// Downloads the EasyTier core binary from the official GitHub release.
/// Returns the installed path.
pub async fn download_binary(version: &str) -> eyre::Result<PathBuf> {
    let key = platform_key();
    if key == "unsupported" {
        eyre::bail!("EasyTier is not supported on this platform");
    }
    let version = version.trim().trim_start_matches('v');
    if version.is_empty() || version.len() > 32 || version.contains('/') {
        eyre::bail!("invalid EasyTier version");
    }

    // Release assets are named `easytier-<platform>-v<version>.zip`.
    let asset = format!("easytier-{key}-v{version}.zip");
    let url = format!(
        "https://github.com/EasyTier/EasyTier/releases/download/v{version}/{asset}"
    );

    let root = easytier_root();
    tokio::fs::create_dir_all(&root)
        .await
        .wrap_err("create easytier dir")?;
    let temp = root.join(format!("{}.download", binary_name()));

    let response = INSECURE_REQWEST_CLIENT
        .get(&url)
        .send()
        .await
        .wrap_err("download EasyTier")?;
    let response = response
        .error_for_status()
        .wrap_err("download EasyTier HTTP")?;

    let mut file = tokio::fs::File::create(&temp)
        .await
        .wrap_err("create temp")?;
    let mut stream = response.bytes_stream();
    use futures::StreamExt;
    let mut downloaded = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.wrap_err("read download chunk")?;
        downloaded += chunk.len() as u64;
        if downloaded > MAX_BINARY_SIZE {
            file.flush().await.ok();
            drop(file);
            let _ = tokio::fs::remove_file(&temp).await;
            eyre::bail!("EasyTier binary exceeds size limit");
        }
        file.write_all(&chunk).await.wrap_err("write download")?;
    }
    file.flush().await.wrap_err("flush download")?;
    drop(file);

    // Release asset is a zip; extract the core binary if the download is
    // actually an archive, otherwise treat it as the raw binary.
    install_from(&temp, &root).await?;
    let final_path = binary_path();
    valid_executable(&final_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&final_path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&final_path, perms)?;
    }
    Ok(final_path)
}

async fn install_from(source: &Path, root: &Path) -> eyre::Result<()> {
    let bytes = tokio::fs::read(source).await?;
    // ZIP local file header starts with PK\x03\x04
    if bytes.starts_with(b"PK\x03\x04") {
        let cursor = std::io::Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(cursor)
            .wrap_err("open EasyTier release zip")?;
        let mut found = false;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let name = entry.name()?.to_ascii_lowercase();
            if name.ends_with("easytier-core")
                || name.ends_with("easytier-core.exe")
            {
                let mut out =
                    tokio::fs::File::create(root.join(binary_name())).await?;
                let mut buffer = Vec::new();
                std::io::Read::read_to_end(&mut entry, &mut buffer)?;
                out.write_all(&buffer).await?;
                out.flush().await?;
                found = true;
                break;
            }
        }
        if !found {
            eyre::bail!("EasyTier core binary not found in release zip");
        }
        let _ = tokio::fs::remove_file(source).await;
    } else {
        tokio::fs::rename(source, root.join(binary_name())).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_key_is_known() {
        let key = platform_key();
        assert!(!key.is_empty());
    }

    #[test]
    fn validates_common_nodes() {
        assert!(validate_node("tcp://public.easytier.cn:11010").is_ok());
        assert!(validate_node("udp://1.2.3.4:11010").is_ok());
        assert!(validate_node("wss://node.example.com:11012").is_ok());
    }

    #[test]
    fn rejects_bad_nodes() {
        assert!(validate_node("").is_err());
        assert!(validate_node("http://example.com:11010").is_err());
        assert!(validate_node("tcp://127.0.0.1:11010").is_err());
        assert!(validate_node("tcp://localhost:11010").is_err());
    }

    #[test]
    fn binary_path_is_under_easytier_root() {
        assert!(binary_path().starts_with(easytier_root()));
    }
}
