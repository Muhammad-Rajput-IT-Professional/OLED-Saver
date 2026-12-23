use serde_json::Value;

pub const REPOSITORY: &str = "Muhammad-Rajput-IT-Professional/OLED-Saver";

pub fn parse_latest_release(
    json: &str,
    current_version: &str,
) -> Result<Option<(String, String)>, String> {
    let architecture = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    parse_release_for_architecture(json, current_version, architecture)
}

fn parse_release_for_architecture(
    json: &str,
    current_version: &str,
    architecture: &str,
) -> Result<Option<(String, String)>, String> {
    let release: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if release["draft"].as_bool().unwrap_or(false)
        || release["prerelease"].as_bool().unwrap_or(false)
    {
        return Err("No stable release is available.".into());
    }

    let tag = release["tag_name"]
        .as_str()
        .ok_or_else(|| "The release has no version tag.".to_owned())?;
    let version = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    if compare_versions(version, current_version).is_none() {
        return Err("The release has an invalid version number.".into());
    }
    if compare_versions(version, current_version).unwrap() != std::cmp::Ordering::Greater {
        return Ok(None);
    }

    let assets = release["assets"]
        .as_array()
        .ok_or_else(|| "The release does not contain assets.".to_owned())?;
    let filename = format!("OLEDSaverRust-Setup-{architecture}-{version}.exe");
    let asset = assets
        .iter()
        .find(|asset| asset["name"].as_str() == Some(filename.as_str()))
        .ok_or_else(|| format!("The release does not contain {filename}."))?;
    let url = asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| "The executable asset has no download URL.".to_owned())?;
    let expected = format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{filename}");
    if url != expected {
        return Err("The update download is not from the official project release.".into());
    }
    Ok(Some((version.to_owned(), url.to_owned())))
}

fn compare_versions(left: &str, right: &str) -> Option<std::cmp::Ordering> {
    let parse = |version: &str| -> Option<[u32; 4]> {
        let mut components = version.split('.');
        let mut parsed = [0; 4];
        for part in &mut parsed {
            if let Some(component) = components.next() {
                *part = component.parse().ok()?;
            }
        }
        if components.next().is_some() {
            return None;
        }
        Some(parsed)
    };
    Some(parse(left)?.cmp(&parse(right)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool) -> Value {
        let version = tag.trim_start_matches('v');
        let assets: Vec<_> = ["x64", "arm64"].iter().map(|architecture| {
            let filename = format!("OLEDSaverRust-Setup-{architecture}-{version}.exe");
            serde_json::json!({
                "name": filename,
                "browser_download_url": format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{filename}")
            })
        }).collect();
        serde_json::json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": prerelease,
            "assets": assets
        })
    }

    #[test]
    fn recognizes_new_official_stable_release() {
        let json = release("v1.0.10", false).to_string();
        for architecture in ["x64", "arm64"] {
            assert_eq!(
                parse_release_for_architecture(&json, "1.0.9", architecture).unwrap(),
                Some((
                    "1.0.10".into(),
                    format!("https://github.com/Muhammad-Rajput-IT-Professional/OLED-Saver/releases/download/v1.0.10/OLEDSaverRust-Setup-{architecture}-1.0.10.exe")
                ))
            );
        }
    }

    #[test]
    fn rejects_prereleases_and_untrusted_asset_urls() {
        let prerelease = release("v1.0.10", true).to_string();
        assert!(parse_latest_release(&prerelease, "1.0.9").is_err());
        for url in [
            "https://example.com/setup.exe",
            "https://github.com/Muhammad-Rajput-IT-Professional/OLED-Burn-In-Saver/releases/download/v1.0.10/OLEDSaver.exe",
        ] {
            let mut untrusted = release("v1.0.10", false);
            for asset in untrusted["assets"].as_array_mut().unwrap() {
                asset["browser_download_url"] = url.into();
            }
            assert!(parse_latest_release(&untrusted.to_string(), "1.0.9").is_err());
        }
    }

    #[test]
    fn rejects_a_release_without_the_matching_architecture() {
        let mut json = release("v1.0.10", false);
        json["assets"].as_array_mut().unwrap().remove(1);
        assert!(parse_release_for_architecture(&json.to_string(), "1.0.9", "arm64").is_err());
    }

    #[test]
    fn reports_current_version_without_download() {
        let json = release("v1.0.10", false).to_string();
        assert_eq!(parse_latest_release(&json, "1.0.10").unwrap(), None);
    }
}
