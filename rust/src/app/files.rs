//! Reading the files commands name (plans, lab scripts) as Java's `Files.readString` does, with Java's messages, and
//! resolving a script a plan names against the plan's directory as Java's `Path` does.

use crate::error::{argument, Result};
use crate::lab::LabScript;
use std::io::ErrorKind;

/// A file's text, UTF-8; a failure is `Cannot read KIND FILE: REASON` with Java's reason.
pub fn read_text(kind: &str, file: &str) -> Result<String> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            // Java's NoSuchFileException and AccessDeniedException name the file; other errors say what failed.
            let message = match error.kind() {
                ErrorKind::NotFound | ErrorKind::PermissionDenied => file.to_string(),
                _ if std::path::Path::new(file).is_dir() => "Is a directory".to_string(),
                _ => error.to_string(),
            };
            return argument(format!("Cannot read {kind} {file}: {message}"));
        }
    };
    match String::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(_) => argument(format!("Cannot read {kind} {file}: Input length = 1")),
    }
}

/// A lab script file, read and parsed; any problem is invalid input.
pub fn read_script(file: &str) -> Result<LabScript> {
    LabScript::parse(&read_text("script", file)?)
}

/// Java's `Path.of(file).toAbsolutePath().getParent().resolve(name).toString()`: the plan's directory, absolute, and
/// the name within it unless the name is absolute itself. Like Java's paths it collapses repeated slashes and drops a
/// trailing one, and keeps `.` and `..` as written.
pub fn resolve_sibling(plan_file: &str, name: &str) -> Result<String> {
    let plan = normalize(plan_file);
    let absolute = if plan.starts_with('/') {
        plan
    } else {
        let current = std::env::current_dir()
            .map_err(|error| crate::error::Error::State(error.to_string()))?;
        let current = normalize(&current.to_string_lossy());
        if plan.is_empty() {
            current
        } else if current == "/" {
            format!("/{plan}")
        } else {
            format!("{current}/{plan}")
        }
    };
    let directory = match absolute.rfind('/') {
        Some(0) => "/".to_string(),
        Some(at) => absolute[..at].to_string(),
        None => absolute,
    };
    let name = normalize(name);
    Ok(if name.starts_with('/') {
        name
    } else if name.is_empty() {
        directory
    } else if directory == "/" {
        format!("/{name}")
    } else {
        format!("{directory}/{name}")
    })
}

/// Java's `UnixPath` normalization: repeated slashes collapsed and a trailing slash removed, `/` kept.
fn normalize(path: &str) -> String {
    let mut normalized = String::with_capacity(path.len());
    let mut previous_slash = false;
    for c in path.chars() {
        if c == '/' && previous_slash {
            continue;
        }
        previous_slash = c == '/';
        normalized.push(c);
    }
    if normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_a_script_against_the_plan_directory_as_java_does() {
        assert_eq!(
            "/a/b/s.script",
            resolve_sibling("/a/b/p.plan", "s.script").unwrap()
        );
        assert_eq!(
            "/a/b/../s.script",
            resolve_sibling("/a//b/p.plan", "../s.script").unwrap()
        );
        assert_eq!(
            "/x/s.script",
            resolve_sibling("/a/b/p.plan", "/x//s.script/").unwrap()
        );
        assert_eq!("/a/b", resolve_sibling("/a/b/p.plan", "").unwrap());
        assert_eq!("/s", resolve_sibling("/p.plan", "s").unwrap());
        let current = std::env::current_dir().unwrap();
        let expected = format!("{}/./d/s", current.to_string_lossy());
        assert_eq!(expected, resolve_sibling("./d/p.plan", "s").unwrap());
    }
}
