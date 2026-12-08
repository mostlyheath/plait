//! Owner-only local connections shared by clients and the daemon.

pub use plait_transport::local_socket::{connect, require_same_user};

use crate::host::Error;
use std::{ffi::OsString, path::PathBuf};

fn store_path(env: impl Fn(&str) -> Option<OsString>) -> Result<(&'static str, PathBuf), Error> {
    if let Some(store) = env("PLAIT_HOST_STORE") {
        return Ok(("PLAIT_HOST_STORE", PathBuf::from(store).join("host.sock")));
    }
    let home = env("HOME")
        .ok_or_else(|| Error::Transport("HOME is not set; cannot locate the local host.".into()))?;
    Ok((
        "HOME",
        PathBuf::from(home).join(".local/share/plait/host.sock"),
    ))
}

pub(crate) fn desktop_path(env: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, Error> {
    let (_, path) = store_path(env)?;
    if !path.is_absolute() {
        return Err(Error::Transport(
            "PLAIT_HOST_STORE must be an absolute path.".into(),
        ));
    }
    Ok(path)
}

pub(crate) fn resolve(
    socket: Option<PathBuf>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, Error> {
    let (source, path) = if let Some(path) = socket {
        ("--socket", path)
    } else if let Some(path) = env("PLAIT_SOCKET") {
        ("PLAIT_SOCKET", PathBuf::from(path))
    } else {
        store_path(env)?
    };
    if !path.is_absolute() {
        return Err(Error::Protocol(format!(
            "{source} must be an absolute path."
        )));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    fn resolve_with(flag: Option<&str>, vars: &[(&str, &str)]) -> Result<PathBuf, Error> {
        resolve(flag.map(PathBuf::from), |key| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| OsString::from(v))
        })
    }

    #[test]
    fn desktop_uses_store_even_with_a_command_override() {
        let env = |key: &str| match key {
            "PLAIT_SOCKET" => Some("/other/host.sock".into()),
            "PLAIT_HOST_STORE" => Some("/desktop".into()),
            _ => None,
        };
        assert_eq!(
            desktop_path(env).unwrap(),
            PathBuf::from("/desktop/host.sock")
        );
        assert_eq!(
            resolve(None, env).unwrap(),
            PathBuf::from("/other/host.sock")
        );
    }

    #[test]
    fn socket_resolution_uses_first_configured_path() {
        let vars = [
            ("PLAIT_SOCKET", "/socket"),
            ("PLAIT_HOST_STORE", "/store"),
            ("HOME", "/user"),
        ];
        for (flag, vars, expected) in [
            (Some("/flag"), &vars[..], "/flag"),
            (None, &vars[..], "/socket"),
            (None, &vars[1..], "/store/host.sock"),
            (None, &vars[2..], "/user/.local/share/plait/host.sock"),
        ] {
            assert_eq!(resolve_with(flag, vars).unwrap(), PathBuf::from(expected));
        }
    }

    #[test]
    fn socket_resolution_rejects_relative_and_empty_paths_without_falling_back() {
        assert!(resolve_with(None, &[]).is_err());
        for value in ["relative", ""] {
            assert!(resolve_with(Some(value), &[("PLAIT_SOCKET", "/valid")]).is_err());
            for key in ["PLAIT_SOCKET", "PLAIT_HOST_STORE", "HOME"] {
                let vars = [(key, value), ("HOME", "/valid")];
                assert!(
                    resolve_with(None, &vars)
                        .unwrap_err()
                        .to_string()
                        .contains(key)
                );
            }
        }
    }

    #[test]
    fn client_rejects_public_parents_and_symlink_paths() {
        use std::os::unix::{
            fs::{PermissionsExt, symlink},
            net::UnixListener,
        };
        let root = plait_test_support::socket_temp_dir().join(format!(
            "plait-socket-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("host.sock");
        let _listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            connect(&path).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        connect(&path).unwrap();
        let alias = root.join("alias.sock");
        symlink(&path, &alias).unwrap();
        assert_eq!(
            connect(&alias).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
