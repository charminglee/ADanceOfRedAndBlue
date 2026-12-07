use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

#[derive(Default, Serialize, Deserialize)]
struct EditorState {
    last_chart: Option<PathBuf>,
}

pub(crate) fn last_chart() -> Option<PathBuf> {
    read_last_chart(&state_file_path())
}

pub(super) fn save_last_chart(path: &Path) {
    let _ = write_last_chart(&state_file_path(), path);
}

fn state_file_path() -> PathBuf {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/state.json");
    }
    env::temp_dir().join("adrb-editor-state.json")
}

fn read_last_chart(state_file: &Path) -> Option<PathBuf> {
    let bytes = fs::read(state_file).ok()?;
    let state: EditorState = serde_json::from_slice(&bytes).ok()?;
    state.last_chart.filter(|path| path.is_file())
}

fn write_last_chart(state_file: &Path, chart: &Path) -> Result<(), std::io::Error> {
    let directory = state_file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory)?;
    let state = EditorState {
        last_chart: Some(chart.to_path_buf()),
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

    use super::{read_last_chart, write_last_chart};

    #[test]
    fn persists_last_chart_and_ignores_missing_file() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let chart = dir.path().join("demo.adofai");
        fs::write(&chart, b"{}").unwrap();

        write_last_chart(&state_file, &chart).unwrap();
        assert_eq!(read_last_chart(&state_file), Some(chart.clone()));

        fs::remove_file(&chart).unwrap();
        assert_eq!(read_last_chart(&state_file), None);
    }
}
