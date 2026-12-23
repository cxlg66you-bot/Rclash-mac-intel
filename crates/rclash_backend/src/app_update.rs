//! The build fixes the trust root. Neither the feed nor redirects choose what to execute.
use crate::{subscription::get_response, verify_sha256_file};
use http_body_util::BodyExt;
use rclash_core::{
    config::{ensure_secure_dir, write_atomic_secure, AppPaths},
    CoreError,
};
use ring::signature;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

pub const GITHUB_REPO: &str = "https://github.com/2716190547/Rclash";
pub const WEBSITE_EN: &str = "https://2716190547.github.io/Rclash/";
pub const WEBSITE_ZH_CN: &str = "https://2716190547.github.io/Rclash/zh-cn/";
pub const RELEASES: &str = "https://github.com/2716190547/Rclash/releases";

pub fn website_url(locale: rclash_core::config::SupportedLocale) -> &'static str {
    match locale {
        rclash_core::config::SupportedLocale::ZhCn => WEBSITE_ZH_CN,
        _ => WEBSITE_EN,
    }
}
const MIRROR: &str = "https://gitee.com/zeng_sc/rclash-releases/releases";
const MIRROR_LATEST: &str =
    "https://gitee.com/api/v5/repos/zeng_sc/rclash-releases/releases/latest";
const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/2716190547/Rclash/releases?per_page=10";
const DEFAULT_KEY: &str = "0794bc82b29f1995b064583dbd751183236df558e6579f226193527f4c252a24";
const KEY: Option<&str> = match option_env!("RCLASH_UPDATE_PUBLIC_KEY") {
    Some(key) if !key.is_empty() => Some(key),
    _ => Some(DEFAULT_KEY),
};
const PACKAGE_NAME: &str = if cfg!(windows) {
    "setup.exe"
} else {
    "Rclash.zip"
};
const MANIFEST: &str = "release.json";
const MAX_MANIFEST: u64 = 65536;
const MAX_API_METADATA: u64 = 512 * 1024;
const MAX_PACKAGE: u64 = 512 * 1024 * 1024;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
pub struct Release {
    pub version: String,
    assets: BTreeMap<String, Asset>,
    #[serde(skip)]
    signed_manifest: Vec<u8>,
    #[serde(skip)]
    from_mirror: bool,
}

#[derive(Deserialize)]
struct Asset {
    size: u64,
    sha256: String,
}

pub struct Package {
    path: PathBuf,
    hash: String,
    size: u64,
}

impl Package {
    fn verify_file(&self, path: &Path) -> Result<(), CoreError> {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.len() != self.size {
            return Err(invalid());
        }
        verify_sha256_file(path, &self.hash)
    }

    // Launch only a private copy checked against the digest held in memory.
    // A concurrent cache replacement cannot change what the installer runs.
    pub fn verified_copy(&self, directory: &Path) -> Result<PathBuf, CoreError> {
        let path = directory.join(PACKAGE_NAME);
        let source = fs::symlink_metadata(&self.path)?;
        if !source.is_file() || source.len() != self.size {
            return Err(invalid());
        }
        fs::copy(&self.path, &path)?;
        self.verify_file(&path)?;
        Ok(path)
    }
}

fn cache_dir(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join("updates")
}

pub fn discard(paths: &AppPaths) {
    let dir = cache_dir(paths);
    for file in [MANIFEST, PACKAGE_NAME] {
        let _ = fs::remove_file(dir.join(file));
    }
}

fn platform_suffix() -> Result<&'static str, CoreError> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("macos-arm64.zip"),
        ("macos", "x86_64") => Ok("macos-x86_64.zip"),
        ("windows", "x86_64") => Ok("windows-x86_64-setup.exe"),
        _ => Err(CoreError::Unsupported("Manual update required".into())),
    }
}

fn cached_package(
    dir: &Path,
    key: &[u8],
    installed: &str,
    suffix: &str,
    include_beta: bool,
) -> Result<Option<(String, Package)>, CoreError> {
    let path = dir.join(MANIFEST);
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST {
        return Err(invalid());
    }
    let Some(release) = verify(&fs::read(path)?, key, installed, include_beta)? else {
        return Ok(None);
    };
    let (_, package) = release.package(dir, suffix)?;
    package.verify_file(&package.path)?;
    Ok(Some((release.version, package)))
}

/// Restoring an update never depends on a working network or trusts cached metadata.
pub fn restore(
    paths: &AppPaths,
    include_beta: bool,
) -> Result<Option<(String, Package)>, CoreError> {
    let dir = cache_dir(paths);
    if !dir.join(MANIFEST).exists() {
        return Ok(None);
    }
    let key = hex::decode(KEY.ok_or_else(invalid)?).map_err(|_| invalid())?;
    let result = cached_package(
        &dir,
        &key,
        env!("CARGO_PKG_VERSION"),
        platform_suffix()?,
        include_beta,
    );
    if !matches!(result, Ok(Some(_))) {
        discard(paths);
    }
    result
}

fn invalid() -> CoreError {
    CoreError::Validation("Invalid Rclash update manifest or signature".into())
}

pub fn configured() -> bool {
    KEY.is_some_and(|key| key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    core: [u64; 3],
    prerelease: Option<Vec<String>>,
}

impl ParsedVersion {
    fn is_prerelease(&self) -> bool {
        self.prerelease.is_some()
    }
}

impl Ord for ParsedVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match self.core.cmp(&other.core) {
            Ordering::Equal => {}
            ord => return ord,
        }
        match (&self.prerelease, &other.prerelease) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => {
                for (left, right) in a.iter().zip(b.iter()) {
                    let ord = match (left.parse::<u64>(), right.parse::<u64>()) {
                        (Ok(l), Ok(r)) => l.cmp(&r),
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => left.cmp(right),
                    };
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                a.len().cmp(&b.len())
            }
        }
    }
}

impl PartialOrd for ParsedVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

pub fn is_prerelease(value: &str) -> bool {
    parse_version(value, true).is_ok_and(|v| v.is_prerelease())
}

fn parse_version(value: &str, allow_prerelease: bool) -> Result<ParsedVersion, CoreError> {
    let (core_str, pre_str) = match value.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (value, None),
    };
    let mut parts = core_str.split('.');
    let mut core = [0; 3];
    for item in &mut core {
        let part = parts.next().ok_or_else(invalid)?;
        *item = part.parse().map_err(|_| invalid())?;
        if item.to_string() != part {
            return Err(invalid());
        }
    }
    if parts.next().is_some() {
        return Err(invalid());
    }
    let prerelease = match pre_str {
        None => None,
        Some(_) if !allow_prerelease => return Err(invalid()),
        Some(pre) => {
            if pre.is_empty() {
                return Err(invalid());
            }
            let mut idents = Vec::new();
            for ident in pre.split('.') {
                if ident.is_empty()
                    || !ident
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(invalid());
                }
                if ident.bytes().all(|b| b.is_ascii_digit()) {
                    let num: u64 = ident.parse().map_err(|_| invalid())?;
                    if num.to_string() != ident {
                        return Err(invalid());
                    }
                }
                idents.push(ident.to_owned());
            }
            Some(idents)
        }
    };
    Ok(ParsedVersion { core, prerelease })
}

fn version(value: &str) -> Result<[u64; 3], CoreError> {
    Ok(parse_version(value, false)?.core)
}

fn verify(
    bytes: &[u8],
    key: &[u8],
    installed: &str,
    include_beta: bool,
) -> Result<Option<Release>, CoreError> {
    let signed: Envelope = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let sig = hex::decode(signed.signature).map_err(|_| invalid())?;
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(signed.payload.as_bytes(), &sig)
        .map_err(|_| invalid())?;
    let mut release: Release = serde_json::from_str(&signed.payload).map_err(|_| invalid())?;
    release.signed_manifest = bytes.to_vec();
    let candidate = parse_version(&release.version, include_beta)?;
    let current = parse_version(installed, true)?;
    Ok((candidate > current).then_some(release))
}

// Retry via the other route with a fresh output. Never buffer a whole installer in memory.
async fn fetch<W: Write>(
    url: &str,
    proxy: Option<&str>,
    limit: u64,
    mut open: impl FnMut() -> std::io::Result<W>,
) -> Result<(W, u64), CoreError> {
    let mut last_error = invalid();
    for route in proxy.map(Some).into_iter().chain([None]) {
        let request = async {
            let mut current = url.to_owned();
            for _ in 0..=5 {
                let response = get_response(&current, "Rclash-Updater", route).await?;
                if response.status().is_redirection() {
                    current = response
                        .headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .filter(|v| v.starts_with("https://"))
                        .ok_or_else(invalid)?
                        .to_owned();
                    continue;
                }
                if response.status() != hyper::StatusCode::OK {
                    return Err(CoreError::HttpStatus {
                        status: response.status().as_u16(),
                        body: "Rclash update unavailable".into(),
                    });
                }
                let mut body = response.into_body();
                let mut writer = open()?;
                let mut size = 0;
                while let Some(frame) = body.frame().await {
                    let frame = frame.map_err(|e| CoreError::Transport(e.to_string()))?;
                    if let Some(data) = frame.data_ref() {
                        size += data.len() as u64;
                        if size > limit {
                            return Err(invalid());
                        }
                        writer.write_all(data)?;
                    }
                }
                writer.flush()?;
                return Ok((writer, size));
            }
            Err(invalid())
        };
        let timeout = if limit <= MAX_API_METADATA { 20 } else { 600 };
        match tokio::time::timeout(Duration::from_secs(timeout), request).await {
            Ok(Ok(result)) => return Ok(result),
            Ok(Err(err)) => last_error = err,
            Err(_) => last_error = CoreError::Transport("Rclash update timed out".into()),
        }
    }
    Err(last_error)
}

fn mirror_tag(metadata: &[u8]) -> Result<String, CoreError> {
    #[derive(Deserialize)]
    struct Metadata {
        tag_name: String,
    }
    let Metadata { tag_name } = serde_json::from_slice(metadata).map_err(|_| invalid())?;
    version(tag_name.strip_prefix('v').ok_or_else(invalid)?)?;
    Ok(tag_name)
}

fn latest_beta_tag(metadata: &[u8], installed: &str) -> Result<Option<String>, CoreError> {
    #[derive(Deserialize)]
    struct ReleaseMeta {
        tag_name: String,
        #[serde(default)]
        draft: bool,
    }
    let items: Vec<ReleaseMeta> = serde_json::from_slice(metadata).map_err(|_| invalid())?;
    let current = parse_version(installed, true)?;
    let mut best: Option<(ParsedVersion, String)> = None;
    for item in items {
        if item.draft {
            continue;
        }
        let Some(ver_str) = item.tag_name.strip_prefix('v') else {
            continue;
        };
        let Ok(parsed) = parse_version(ver_str, true) else {
            continue;
        };
        if parsed > current && best.as_ref().is_none_or(|(b, _)| parsed > *b) {
            best = Some((parsed, item.tag_name));
        }
    }
    Ok(best.map(|(_, tag)| tag))
}

pub async fn check(proxy: Option<&str>, include_beta: bool) -> Result<Option<Release>, CoreError> {
    let key = hex::decode(KEY.ok_or_else(invalid)?).map_err(|_| invalid())?;
    let installed = env!("CARGO_PKG_VERSION");

    if include_beta {
        if let Ok((metadata, _)) = fetch(GITHUB_RELEASES_API, proxy, MAX_API_METADATA, || {
            Ok(Vec::new())
        })
        .await
        {
            match latest_beta_tag(&metadata, installed) {
                Ok(Some(tag)) => {
                    let url = format!("{RELEASES}/download/{tag}/Rclash-update.json");
                    if let Ok((bytes, _)) =
                        fetch(&url, proxy, MAX_MANIFEST, || Ok(Vec::new())).await
                    {
                        if let Ok(Some(release)) = verify(&bytes, &key, installed, true) {
                            if release.version == &tag[1..] {
                                return Ok(Some(release));
                            }
                        }
                    }
                }
                Ok(None) => return Ok(None),
                Err(_) => {}
            }
        }
    }

    let url = format!("{RELEASES}/latest/download/Rclash-update.json");
    if let Ok((bytes, _)) = fetch(&url, proxy, MAX_MANIFEST, || Ok(Vec::new())).await {
        return verify(&bytes, &key, installed, include_beta);
    }

    // Only use the mirror's stable tag. Never accept a download URL from its API.
    let (metadata, _) = fetch(MIRROR_LATEST, None, MAX_MANIFEST, || Ok(Vec::new())).await?;
    let tag = mirror_tag(&metadata)?;
    let url = format!("{MIRROR}/download/{tag}/Rclash-update.json");
    let (bytes, _) = fetch(&url, None, MAX_MANIFEST, || Ok(Vec::new())).await?;
    let mut release = verify(&bytes, &key, installed, false)?;
    if let Some(release) = &mut release {
        if release.version != &tag[1..] {
            return Err(invalid());
        }
        release.from_mirror = true;
    }
    Ok(release)
}

impl Release {
    fn package(&self, dir: &Path, suffix: &str) -> Result<(String, Package), CoreError> {
        let name = format!("Rclash-v{}-{suffix}", self.version);
        let asset = self.assets.get(&name).ok_or_else(invalid)?;
        if !(1..=MAX_PACKAGE).contains(&asset.size) {
            return Err(invalid());
        }
        Ok((
            name,
            Package {
                path: dir.join(PACKAGE_NAME),
                hash: asset.sha256.clone(),
                size: asset.size,
            },
        ))
    }

    pub async fn download(
        &self,
        paths: &AppPaths,
        proxy: Option<&str>,
    ) -> Result<Package, CoreError> {
        let dir = cache_dir(paths);
        let (name, package) = self.package(&dir, platform_suffix()?)?;
        ensure_secure_dir(&dir)?;
        let path = format!("/download/v{}/{name}", self.version);
        let open = || tempfile::NamedTempFile::new_in(&dir);
        let (first, fallback) = if self.from_mirror {
            ((MIRROR, None), (RELEASES, proxy))
        } else {
            ((RELEASES, proxy), (MIRROR, None))
        };
        let download = |(base, route)| {
            let url = format!("{base}{path}");
            let size = package.size;
            async move { fetch(&url, route, size, open).await }
        };
        let (file, _) = match download(first).await {
            Ok(result) => result,
            Err(_) => download(fallback).await?,
        };
        let signed_manifest = self.signed_manifest.clone();
        tokio::task::spawn_blocking(move || {
            package.verify_file(file.path())?;
            file.as_file().sync_all()?;
            file.persist(&package.path).map_err(|err| err.error)?;
            // Publish the signed envelope last. Interrupted writes never produce a ready state.
            write_atomic_secure(&dir.join(MANIFEST), &signed_manifest)?;
            Ok(package)
        })
        .await
        .map_err(|err| CoreError::Validation(err.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn mirror_only_supplies_a_canonical_stable_tag() {
        assert_eq!(mirror_tag(br#"{"tag_name":"v0.2.3"}"#).unwrap(), "v0.2.3");
        for tag in ["0.2.3", "v01.2.3", "v0.2.3-beta", "v0.2.3/../other"] {
            let metadata = serde_json::json!({ "tag_name": tag });
            assert!(mirror_tag(metadata.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn restore_requires_a_newer_signed_platform_asset_and_rechecks_the_installed_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(PACKAGE_NAME);
        fs::write(&path, b"package").unwrap();
        let key = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).unwrap();
        let public = key.public_key().as_ref();
        let payload = serde_json::json!({
            "version":"0.2.3",
            "assets":{"Rclash-v0.2.3-macos-arm64.zip":{"size":7,"sha256":crate::sha256_file(&path).unwrap()}}
        }).to_string();
        let envelope = serde_json::json!({
            "payload":payload, "signature":hex::encode(key.sign(payload.as_bytes()).as_ref())
        });
        fs::write(dir.path().join(MANIFEST), envelope.to_string()).unwrap();
        let load = |installed, suffix| cached_package(dir.path(), public, installed, suffix, false);
        let suffix = "macos-arm64.zip";
        assert!(load("0.2.3", suffix).unwrap().is_none());
        assert!(load("0.2.2", "macos-x86_64.zip").is_err());
        assert!(load("0.2.2", "windows-x86_64-setup.exe").is_err());
        assert!(cached_package(dir.path(), &[0; 32], "0.2.2", suffix, false).is_err());
        let (version, package) = load("0.2.2", suffix).unwrap().unwrap();
        assert_eq!(version, "0.2.3");
        let stage = tempfile::tempdir().unwrap();
        let copy = package.verified_copy(stage.path()).unwrap();
        fs::write(&path, b"changed").unwrap();
        assert_eq!(fs::read(copy).unwrap(), b"package");
        assert!(load("0.2.2", suffix).is_err());
        assert!(package.verified_copy(stage.path()).is_err());
        fs::remove_file(&path).unwrap();
        assert!(load("0.2.2", suffix).is_err());
    }

    #[test]
    fn only_newer_signed_stable_releases_are_offered() {
        let key = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let public = key.public_key().as_ref();
        let payload = r#"{"version":"0.2.10","assets":{}}"#;
        let mut signed = serde_json::json!({
            "payload": payload, "signature": hex::encode(key.sign(payload.as_bytes()).as_ref())
        });
        let bytes = serde_json::to_vec(&signed).unwrap();
        assert!(verify(&bytes, public, "0.2.9", false).unwrap().is_some());
        assert!(verify(&bytes, public, "0.2.10", false).unwrap().is_none());
        assert!(verify(&bytes, public, "0.3.0", false).unwrap().is_none());
        assert!(verify(&bytes, &[0; 32], "0.2.9", false).is_err());
        signed["payload"] = payload.replace("10", "11").into();
        assert!(verify(
            &serde_json::to_vec(&signed).unwrap(),
            public,
            "0.2.9",
            false
        )
        .is_err());
        for bad in ["1.0", "1.0.0-beta", "01.0.0", "1.0.0.0", "+1.0.0"] {
            assert!(version(bad).is_err());
        }
    }

    #[test]
    fn prerelease_ordering_and_opt_in_channel_work_correctly() {
        let p = |v| parse_version(v, true).unwrap();
        assert!(p("0.2.6") < p("0.2.7-beta.1"));
        assert!(p("0.2.7-beta.1") < p("0.2.7-beta.2"));
        assert!(p("0.2.7-beta.2") < p("0.2.7-beta.10"));
        assert!(p("0.2.7-beta.10") < p("0.2.7-rc.1"));
        assert!(p("0.2.7-rc.1") < p("0.2.7"));
        assert!(is_prerelease("0.2.7-beta.1"));
        assert!(!is_prerelease("0.2.7"));

        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let public = key.public_key().as_ref();
        let payload = r#"{"version":"0.2.7-beta.2","assets":{}}"#;
        let signed = serde_json::json!({
            "payload": payload, "signature": hex::encode(key.sign(payload.as_bytes()).as_ref())
        });
        let bytes = serde_json::to_vec(&signed).unwrap();
        assert!(verify(&bytes, public, "0.2.6", false).is_err());
        assert!(verify(&bytes, public, "0.2.6", true).unwrap().is_some());
        assert!(verify(&bytes, public, "0.2.7-beta.1", true)
            .unwrap()
            .is_some());
        assert!(verify(&bytes, public, "0.2.7-beta.2", true)
            .unwrap()
            .is_none());
        assert!(verify(&bytes, public, "0.2.7", true).unwrap().is_none());

        let api = br#"[
            {"tag_name":"v0.2.8-beta.1","draft":true},
            {"tag_name":"v0.2.7-beta.1","draft":false},
            {"tag_name":"v0.2.7-beta.2","draft":false},
            {"tag_name":"v0.2.6","draft":false}
        ]"#;
        assert_eq!(
            latest_beta_tag(api, "0.2.6").unwrap().as_deref(),
            Some("v0.2.7-beta.2")
        );
        assert_eq!(latest_beta_tag(api, "0.2.7-beta.2").unwrap(), None);
        assert_eq!(latest_beta_tag(api, "0.2.7").unwrap(), None);
    }
}
