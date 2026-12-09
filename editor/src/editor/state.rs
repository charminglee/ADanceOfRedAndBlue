use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

const MAX_RECENT_CHARTS: usize = 20;

#[derive(Default, Serialize, Deserialize)]
struct EditorState {
    last_chart: Option<PathBuf>,
    #[serde(default)]
    recent_charts: Vec<PathBuf>,
}

pub(crate) fn last_chart() -> Option<PathBuf> {
    read_state(&state_file_path())
        .into_iter()
        .next()
}

pub(super) fn recent_charts() -> Vec<PathBuf> {
    read_state(&state_file_path())
}

pub(super) fn save_last_chart(path: &Path) -> Vec<PathBuf> {
    let state_file = state_file_path();
    let mut recent = read_state(&state_file);
    push_recent(&mut recent, path);
    let _ = write_state(&state_file, &recent);
    recent
}

pub(super) fn remove_recent_chart(path: &Path) -> Vec<PathBuf> {
    let state_file = state_file_path();
    let mut recent = read_state(&state_file);
    remove_recent(&mut recent, path);
    let _ = write_state(&state_file, &recent);
    recent
}

fn state_file_path() -> PathBuf {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/state.json");
    }
    env::temp_dir().join("adrb-editor-state.json")
}

pub(super) fn same_path(left: &Path, right: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        let normalize = |path: &Path| {
            path.to_string_lossy()
                .replace('/', "\\")
                .to_ascii_lowercase()
        };
        normalize(left) == normalize(right)
    }
    #[cfg(not(target_os = "windows"))]
    {
        left == right
    }
}

fn push_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    recent.retain(|item| !same_path(item, path));
    recent.insert(0, path.to_path_buf());
    recent.truncate(MAX_RECENT_CHARTS);
}

fn remove_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    recent.retain(|item| !same_path(item, path));
}

fn read_state(state_file: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = fs::read(state_file) else {
        return Vec::new();
    };
    let Ok(state) = serde_json::from_slice::<EditorState>(&bytes) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for path in state
        .recent_charts
        .into_iter()
        .chain(state.last_chart.into_iter())
    {
        if path.is_file() && !result.iter().any(|existing: &PathBuf| same_path(existing, &path)) {
            result.push(path);
            if result.len() >= MAX_RECENT_CHARTS {
                break;
            }
        }
    }
    result
}

fn write_state(state_file: &Path, recent: &[PathBuf]) -> Result<(), std::io::Error> {
    let directory = state_file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory)?;
    let state = EditorState {
        last_chart: recent.first().cloned(),
        recent_charts: recent.to_vec(),
    };
    let mut file = NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(file.as_file_mut(), &state).map_err(std::io::Error::other)?;
    file.persist(state_file).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{push_recent, read_state, remove_recent, write_state};

    #[test]
    fn persists_recent_charts_deduplicates_and_ignores_missing_files() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let first = dir.path().join("first.adofai");
        let second = dir.path().join("second.py");
        fs::write(&first, b"{}").unwrap();
        fs::write(&second, b"CHART = {}").unwrap();

        let mut recent = Vec::new();
        push_recent(&mut recent, &first);
        push_recent(&mut recent, &second);
        push_recent(&mut recent, &first);
        write_state(&state_file, &recent).unwrap();
        assert_eq!(read_state(&state_file), vec![first.clone(), second.clone()]);

        fs::remove_file(&first).unwrap();
        assert_eq!(read_state(&state_file), vec![second]);
    }

    #[test]
    fn removes_recent_chart_and_updates_last_chart() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let first = dir.path().join("first.adofai");
        let second = dir.path().join("second.py");
        let third = dir.path().join("third.adrb");
        fs::write(&first, b"{}").unwrap();
        fs::write(&second, b"CHART = {}").unwrap();
        fs::write(&third, b"{}").unwrap();

        let mut recent = Vec::new();
        push_recent(&mut recent, &third);
        push_recent(&mut recent, &second);
        push_recent(&mut recent, &first);
        write_state(&state_file, &recent).unwrap();
        assert_eq!(
            read_state(&state_file),
            vec![first.clone(), second.clone(), third.clone()]
        );

        let mut loaded = read_state(&state_file);
        remove_recent(&mut loaded, &second);
        write_state(&state_file, &loaded).unwrap();
        assert_eq!(read_state(&state_file), vec![first.clone(), third.clone()]);

        let mut loaded = read_state(&state_file);
        remove_recent(&mut loaded, &first);
        write_state(&state_file, &loaded).unwrap();
        assert_eq!(read_state(&state_file), vec![third.clone()]);

        let mut loaded = read_state(&state_file);
        remove_recent(&mut loaded, &third);
        write_state(&state_file, &loaded).unwrap();
        assert!(read_state(&state_file).is_empty());
    }
}
