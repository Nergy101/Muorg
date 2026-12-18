//! Lexical containment checks for Smart Transform destinations.
//!
//! These checks deliberately do not touch disk or the network. They run during
//! dry-run and again inside the serialized rename critical section. Component
//! comparison avoids the classic `/music` versus `/music-other` prefix bug.

use std::path::{Component, Path, PathBuf};

use super::{is_remote_uri, REMOTE_SCHEME};

fn normalize_local(path: &Path) -> Result<PathBuf, String> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(format!("Path escapes its root: {}", path.display()));
                }
            }
            Component::RootDir | Component::Prefix(_) | Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err(format!(
            "Path has no normalized location: {}",
            path.display()
        ));
    }
    Ok(normalized)
}

fn remote_parts(uri: &str) -> Result<(&str, &str), String> {
    let rest = uri
        .strip_prefix(REMOTE_SCHEME)
        .ok_or_else(|| format!("Not a remote URI: {uri}"))?;
    let (name, key) = rest.split_once('/').unwrap_or((rest, ""));
    if name.is_empty() {
        return Err(format!("Remote URI has no storage name: {uri}"));
    }
    Ok((name, key))
}

fn normalize_remote_key(key: &str) -> Result<String, String> {
    let mut segments: Vec<&str> = Vec::new();
    for segment in key.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return Err(format!("Remote key escapes its prefix: {key}"));
                }
            }
            _ => segments.push(segment),
        }
    }
    Ok(segments.join("/"))
}

fn remote_key_within(root: &str, destination: &str) -> bool {
    root.is_empty()
        || destination == root
        || destination
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Ensure `destination` remains inside the track's configured `root` and on
/// the same backend as `source`. Local paths are normalized lexically; remote
/// URIs are compared by storage name and normalized object-key components.
pub(crate) fn ensure_within_root(
    root: &str,
    source: &str,
    destination: &str,
) -> Result<(), String> {
    let root_remote = is_remote_uri(root);
    let source_remote = is_remote_uri(source);
    let destination_remote = is_remote_uri(destination);

    if root_remote || source_remote || destination_remote {
        if !(root_remote && source_remote && destination_remote) {
            return Err("Cannot move a track between storage backends".to_string());
        }
        let (root_name, root_key) = remote_parts(root)?;
        let (source_name, _) = remote_parts(source)?;
        let (destination_name, destination_key) = remote_parts(destination)?;
        if root_name != source_name || root_name != destination_name {
            return Err("Destination is outside the track's remote root".to_string());
        }
        let root_key = normalize_remote_key(root_key)?;
        let destination_key = normalize_remote_key(destination_key)?;
        if !remote_key_within(&root_key, &destination_key) {
            return Err(format!(
                "Destination is outside the track's remote prefix: {destination}"
            ));
        }
        return Ok(());
    }

    let root = normalize_local(Path::new(root))?;
    let destination = normalize_local(Path::new(destination))?;
    if !destination.starts_with(&root) {
        return Err("Destination is outside the track's configured local root".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ensure_within_root;

    #[test]
    fn remote_prefix_is_component_aware_and_normalizes_dot_segments() {
        assert!(ensure_within_root(
            "remote://cloud/music",
            "remote://cloud/music/artist/song.mp3",
            "remote://cloud/music/artist/../album/song.mp3"
        )
        .is_ok());
        assert!(ensure_within_root(
            "remote://cloud/music",
            "remote://cloud/music/artist/song.mp3",
            "remote://cloud/music/../outside.mp3"
        )
        .is_err());
        assert!(ensure_within_root(
            "remote://cloud/music",
            "remote://cloud/music/artist/song.mp3",
            "remote://cloud/music-other/song.mp3"
        )
        .is_err());
        assert!(ensure_within_root(
            "remote://cloud/music",
            "remote://cloud/music/artist/song.mp3",
            "remote://other/music/song.mp3"
        )
        .is_err());
    }

    #[cfg(unix)]
    #[test]
    fn local_root_rejects_lexical_escape_but_allows_normalized_children() {
        assert!(ensure_within_root(
            "/music",
            "/music/artist/song.mp3",
            "/music/artist/../album/song.mp3"
        )
        .is_ok());
        for destination in [
            "/outside/song.mp3",
            "/music/../outside/song.mp3",
            "/music/artist/../../outside/song.mp3",
            "/music-other/song.mp3",
        ] {
            assert!(
                ensure_within_root("/music", "/music/artist/song.mp3", destination).is_err(),
                "destination should be rejected: {destination}"
            );
        }
    }
}
