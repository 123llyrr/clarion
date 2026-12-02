// SPDX-License-Identifier: GPL-3.0-or-later
//! Match dropped paths against the MIME types an application declares.

use std::fs;
use std::path::{Path, PathBuf};

use clarion_launcher::catalog::{AppCatalog, DesktopApp};

use crate::app::OpenWithApp;

pub fn path_mime(path: &Path) -> Option<String> {
    if path.as_os_str().as_encoded_bytes().contains(&0) {
        return None;
    }
    if fs::metadata(path)
        .ok()
        .is_some_and(|metadata| metadata.is_dir())
    {
        return Some("inode/directory".into());
    }
    Some(
        mime_guess::from_path(path)
            .first_raw()
            .unwrap_or("application/octet-stream")
            .to_ascii_lowercase(),
    )
}

pub fn app_supports_mime(app: &DesktopApp, mime: &str) -> bool {
    let mime = mime.to_ascii_lowercase();
    let (kind, _) = mime.split_once('/').unwrap_or((mime.as_str(), ""));
    app.mime_types.iter().any(|supported| {
        let supported = supported.to_ascii_lowercase();
        supported == mime
            || supported == "*/*"
            || (supported.ends_with("/*")
                && supported
                    .strip_suffix("/*")
                    .is_some_and(|prefix| prefix == kind))
    })
}

fn open_with_app(app: &DesktopApp) -> OpenWithApp {
    OpenWithApp {
        name: app.name.clone(),
        desktop_file: app.desktop_file.clone(),
        icon: app.icon_path.clone(),
    }
}

fn sorted(mut apps: Vec<OpenWithApp>) -> Vec<OpenWithApp> {
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|a, b| a.desktop_file == b.desktop_file);
    apps
}

/// The applications that claim one path, used by the context menu's Open With
/// flyout.
pub fn open_with_apps(catalog: &AppCatalog, path: &Path) -> Vec<OpenWithApp> {
    let Some(mime) = path_mime(path) else {
        return Vec::new();
    };
    sorted(
        catalog
            .apps()
            .iter()
            .filter(|app| app_supports_mime(app, &mime))
            .map(open_with_app)
            .collect(),
    )
}

/// Every installed application, for the chooser that is opened from the
/// flyout's "other applications" row. The chooser searches this list.
pub fn installed_apps(catalog: &AppCatalog) -> Vec<OpenWithApp> {
    sorted(catalog.apps().iter().map(open_with_app).collect())
}

pub fn app_accepts_paths(app: &DesktopApp, paths: &[PathBuf]) -> bool {
    if paths.is_empty() || paths.len() > 16 {
        return false;
    }
    paths.iter().all(|path| {
        path.is_absolute()
            && !path.as_os_str().as_encoded_bytes().contains(&0)
            && path.exists()
            && path_mime(path)
                .as_deref()
                .is_some_and(|mime| app_supports_mime(app, mime))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app(mime_types: &[&str]) -> DesktopApp {
        DesktopApp {
            id: "test.desktop".into(),
            name: "Test".into(),
            description: String::new(),
            generic_name: String::new(),
            desktop_file: PathBuf::from("/tmp/test.desktop"),
            keywords: Vec::new(),
            categories: Vec::new(),
            category: clarion_launcher::catalog::AppCategory::Other,
            icon_path: None,
            icon_name: None,
            startup_wm_class: None,
            mime_types: mime_types.iter().map(|mime| (*mime).into()).collect(),
            actions: Vec::new(),
        }
    }

    #[test]
    fn directories_and_extensions_match_exact_wildcard_and_all_mime_types() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("folder");
        std::fs::create_dir(&dir).unwrap();
        let file = root.path().join("photo.PNG");
        std::fs::write(&file, b"png").unwrap();
        assert_eq!(path_mime(&dir).as_deref(), Some("inode/directory"));
        assert_eq!(path_mime(&file).as_deref(), Some("image/png"));

        let mut app = test_app(&["inode/directory", "image/*"]);
        assert!(app_accepts_paths(&app, &[dir.clone(), file.clone()]));

        app.mime_types = vec!["text/*".into()];
        assert!(!app_accepts_paths(&app, &[dir.clone(), file.clone()]));

        app.mime_types = vec!["*/*".into()];
        assert!(app_accepts_paths(&app, &[file]));
    }

    #[test]
    fn installed_apps_lists_every_entry_while_open_with_narrows_by_type() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let applications = data.join("applications");
        std::fs::create_dir_all(&applications).unwrap();
        for (name, mime) in [("Reader", "text/plain;"), ("Painter", "image/png;")] {
            std::fs::write(
                applications.join(format!("{}.desktop", name.to_lowercase())),
                format!(
                    "[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/true\nMimeType={mime}\n"
                ),
            )
            .unwrap();
        }
        let mut environment = std::collections::HashMap::new();
        environment.insert("XDG_DATA_HOME".into(), data.to_string_lossy().into_owned());
        environment.insert(
            "XDG_DATA_DIRS".into(),
            root.path().join("system").to_string_lossy().into_owned(),
        );
        let catalog = AppCatalog::load(&environment).unwrap();
        let names = |apps: Vec<OpenWithApp>| {
            apps.into_iter().map(|app| app.name).collect::<Vec<_>>()
        };
        assert_eq!(
            names(installed_apps(&catalog)),
            vec!["Painter".to_string(), "Reader".to_string()]
        );
        let text = root.path().join("notes.txt");
        std::fs::write(&text, b"x").unwrap();
        assert_eq!(
            names(open_with_apps(&catalog, &text)),
            vec!["Reader".to_string()]
        );
    }

    #[test]
    fn a_mixed_or_empty_drop_is_rejected() {
        let root = tempfile::tempdir().unwrap();
        let text = root.path().join("a.txt");
        let image = root.path().join("a.png");
        std::fs::write(&text, b"x").unwrap();
        std::fs::write(&image, b"x").unwrap();
        let app = test_app(&["text/plain"]);
        assert!(!app_accepts_paths(&app, &[text.clone(), image]));
        assert!(!app_accepts_paths(&app, &[]));
        assert!(!app_accepts_paths(&app, &[root.path().join("missing.txt")]));
    }
}
