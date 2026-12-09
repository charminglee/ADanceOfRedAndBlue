use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 发布包中按原样复制的模组与编辑器静态资源路径（相对仓库根目录）。
pub const STATIC_PATHS: &[&str] = &[
    "editor/extract_stem_waveforms.py",
    "editor/preview.py",
    "editor/preview_atlas.py",
    "editor/preview_runtime.py",
    "tools/convert_chart.py",
    "tools/build_tracks.py",
    "src/rp/shaders/glsl",
    "src/rp/textures/entity/adrb/font_atlas.png",
    "src/rp/textures/entity/adrb/graphics_atlas.png",
];

/// 发布包中需要递归同步 `.py` 文件的模组脚本根目录（相对仓库根目录）。
pub const MOD_PY_ROOTS: &[&str] = &[
    "src/bp/adrb_scripts/common",
    "src/bp/adrb_scripts/lib",
    "src/bp/adrb_scripts/modules/arcade",
    "src/bp/adrb_scripts/modules/renderer",
];

pub struct RuntimePaths {
    pub root: PathBuf,
    pub python: PathBuf,
    pub exe_dir: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    Skipped,
    UpToDate,
    Synced {
        added: usize,
        updated: usize,
        removed: usize,
    },
}

/// 解析当前运行环境对应的资源根目录与 Python 解释器路径。
pub fn resolve_runtime() -> Result<RuntimePaths, String> {
    let executable = env::current_exe().map_err(|error| error.to_string())?;
    let exe_dir = executable
        .parent()
        .ok_or_else(|| "无法确定编辑器路径".to_owned())?
        .to_path_buf();
    let bundled = exe_dir.join("resources");
    let (root, python) = if bundled.join("editor/preview.py").is_file() {
        let python = bundled_python_path(&bundled);
        (bundled, python)
    } else {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let python = if cfg!(target_os = "windows") {
            repo.join(".venv/Scripts/python.exe")
        } else {
            repo.join(".venv/bin/python")
        };
        (repo, python)
    };
    Ok(RuntimePaths {
        root,
        python,
        exe_dir,
    })
}

fn bundled_python_path(bundled: &Path) -> PathBuf {
    if cfg!(target_os = "windows") {
        bundled.join("python/python.exe")
    } else {
        bundled.join("python/bin/python")
    }
}

/// 启动时验证发布包 `resources/` 下拷贝的模组资源是否与仓库同步；如有差异则增量同步。
pub fn sync_bundled_resources_on_startup() -> Result<SyncOutcome, String> {
    let Ok(executable) = env::current_exe() else {
        return Ok(SyncOutcome::Skipped);
    };
    let Some(exe_dir) = executable.parent() else {
        return Ok(SyncOutcome::Skipped);
    };
    let bundled = exe_dir.join("resources");
    if !bundled.join("editor/preview.py").is_file() {
        return Ok(SyncOutcome::Skipped);
    }
    let Some(repo) = find_repository_root(exe_dir, &bundled) else {
        return Ok(SyncOutcome::Skipped);
    };
    sync_resources(&repo, &bundled)
}

/// 查找当前运行环境所在的 ADRB 游戏模组仓库根目录。
pub fn locate_repository_root() -> Option<PathBuf> {
    if let Ok(executable) = env::current_exe()
        && let Some(exe_dir) = executable.parent()
    {
        let bundled = exe_dir.join("resources");
        if let Some(repo) = find_repository_root(exe_dir, &bundled) {
            return Some(repo);
        }
    }
    if let Ok(cwd) = env::current_dir()
        && let Some(repo) = find_repository_root_plain(&cwd)
    {
        return Some(repo);
    }
    let manifest_repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    is_repository_dir(&manifest_repo).then_some(manifest_repo)
}

fn is_repository_dir(dir: &Path) -> bool {
    dir.join("src/bp/adrb_scripts/common/worlds.py").is_file()
        && dir.join("src/rp/shaders/glsl/adrb_screen.fragment").is_file()
}

fn find_repository_root_plain(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| is_repository_dir(dir))
        .map(Path::to_path_buf)
}

fn find_repository_root(start: &Path, bundled: &Path) -> Option<PathBuf> {
    let canonical_bundled = fs::canonicalize(bundled).ok();
    start.ancestors().find_map(|dir| {
        if dir == bundled {
            return None;
        }
        if let Some(target) = &canonical_bundled
            && fs::canonicalize(dir).ok().as_ref() == Some(target)
        {
            return None;
        }
        let is_repo = dir.join("editor/preview.py").is_file()
            && dir
                .join("src/rp/shaders/glsl/adrb_screen.fragment")
                .is_file()
            && dir.join("tools/convert_chart.py").is_file();
        is_repo.then(|| dir.to_path_buf())
    })
}

pub fn sync_resources(repo: &Path, bundled: &Path) -> Result<SyncOutcome, String> {
    let expected = collect_expected_files(repo)?;
    let existing = collect_managed_bundled_files(repo, bundled)?;

    let mut removed_paths = Vec::new();
    for (rel, dst) in &existing {
        if !expected.contains_key(rel) {
            removed_paths.push((rel.clone(), dst.clone()));
        }
    }

    let mut added_paths = Vec::new();
    let mut updated_paths = Vec::new();
    for (rel, src) in &expected {
        let dst = bundled.join(rel);
        if !dst.is_file() {
            added_paths.push((rel.clone(), src.clone(), dst));
        } else if !files_equal(src, &dst)? {
            updated_paths.push((rel.clone(), src.clone(), dst));
        }
    }

    if removed_paths.is_empty() && added_paths.is_empty() && updated_paths.is_empty() {
        return Ok(SyncOutcome::UpToDate);
    }

    let mut changed_py_files = Vec::new();

    // 先清理过期文件与对应字节码，兼容大小写重命名并能顺带回收空目录。
    for (_, dst) in &removed_paths {
        fs::remove_file(dst)
            .map_err(|error| format!("删除过期模组资源 {} 失败：{error}", dst.display()))?;
        if is_python_file(dst) {
            remove_stale_pyc(dst);
        }
        prune_empty_ancestors(dst.parent(), bundled);
    }

    for (_, src, dst) in added_paths.iter().chain(updated_paths.iter()) {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建资源目录 {} 失败：{error}", parent.display()))?;
        }
        fs::copy(src, dst)
            .map_err(|error| format!("同步模组资源 {} 失败：{error}", src.display()))?;
        if is_python_file(dst) {
            remove_stale_pyc(dst);
            changed_py_files.push(dst.clone());
        }
    }

    if !changed_py_files.is_empty() {
        let python = bundled_python_path(bundled);
        if python.is_file() {
            compile_changed_python(&python, &changed_py_files);
        }
    }

    Ok(SyncOutcome::Synced {
        added: added_paths.len(),
        updated: updated_paths.len(),
        removed: removed_paths.len(),
    })
}

fn collect_expected_files(repo: &Path) -> Result<BTreeMap<PathBuf, PathBuf>, String> {
    let mut files = BTreeMap::new();
    for rel in STATIC_PATHS {
        let src = repo.join(rel);
        if src.is_dir() {
            collect_dir_files(repo, &src, false, &mut files)?;
        } else if src.is_file() {
            files.insert(PathBuf::from(rel), src);
        } else {
            return Err(format!("仓库缺少模组资源：{}", src.display()));
        }
    }
    for root in MOD_PY_ROOTS {
        let dir = repo.join(root);
        if dir.is_dir() {
            collect_dir_files(repo, &dir, true, &mut files)?;
        }
    }
    Ok(files)
}

fn collect_managed_bundled_files(
    repo: &Path,
    bundled: &Path,
) -> Result<BTreeMap<PathBuf, PathBuf>, String> {
    let mut files = BTreeMap::new();
    for rel in STATIC_PATHS {
        if repo.join(rel).is_dir() {
            let dst = bundled.join(rel);
            if dst.is_dir() {
                collect_dir_files(bundled, &dst, false, &mut files)?;
            }
        }
    }
    for root in MOD_PY_ROOTS {
        let dir = bundled.join(root);
        if dir.is_dir() {
            collect_dir_files(bundled, &dir, true, &mut files)?;
        }
    }
    Ok(files)
}

fn collect_dir_files(
    base: &Path,
    dir: &Path,
    only_py: bool,
    out: &mut BTreeMap<PathBuf, PathBuf>,
) -> Result<(), String> {
    for entry in
        fs::read_dir(dir).map_err(|error| format!("读取目录 {} 失败：{error}", dir.display()))?
    {
        let entry = entry.map_err(|error| format!("遍历目录 {} 失败：{error}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case("__pycache__"))
            {
                continue;
            }
            collect_dir_files(base, &path, only_py, out)?;
        } else if path.is_file() {
            if only_py && !is_python_file(&path) {
                continue;
            }
            if !only_py && is_pyc_file(&path) {
                continue;
            }
            let rel = path
                .strip_prefix(base)
                .map_err(|error| format!("计算资源相对路径失败：{error}"))?
                .to_path_buf();
            out.insert(rel, path);
        }
    }
    Ok(())
}

fn files_equal(src: &Path, dst: &Path) -> Result<bool, String> {
    let src_meta = fs::metadata(src)
        .map_err(|error| format!("读取文件信息 {} 失败：{error}", src.display()))?;
    let dst_meta = fs::metadata(dst)
        .map_err(|error| format!("读取文件信息 {} 失败：{error}", dst.display()))?;
    if src_meta.len() != dst_meta.len() {
        return Ok(false);
    }
    let src_bytes =
        fs::read(src).map_err(|error| format!("读取文件 {} 失败：{error}", src.display()))?;
    let dst_bytes =
        fs::read(dst).map_err(|error| format!("读取文件 {} 失败：{error}", dst.display()))?;
    Ok(src_bytes == dst_bytes)
}

fn is_python_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
}

fn is_pyc_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pyc"))
}

fn remove_stale_pyc(py_path: &Path) {
    let Some(parent) = py_path.parent() else {
        return;
    };
    let Some(stem) = py_path.file_stem().and_then(|s| s.to_str()) else {
        return;
    };
    let pycache = parent.join("__pycache__");
    let Ok(entries) = fs::read_dir(&pycache) else {
        return;
    };
    let prefix = format!("{stem}.");
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_pyc_file(&path) {
            continue;
        }
        let matches = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.len() > prefix.len() && name[..prefix.len()].eq_ignore_ascii_case(&prefix));
        if matches {
            let _ = fs::remove_file(&path);
        }
    }
    let _ = fs::remove_dir(&pycache);
}

fn prune_empty_ancestors(mut dir: Option<&Path>, stop_at: &Path) {
    while let Some(current) = dir {
        if current == stop_at {
            break;
        }
        if fs::remove_dir(current).is_err() {
            break;
        }
        dir = current.parent();
    }
}

fn compile_changed_python(python: &Path, files: &[PathBuf]) {
    let mut command = Command::new(python);
    command.args(["-m", "py_compile"]).args(files);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = command.output();
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use tempfile::tempdir;

    use super::{MOD_PY_ROOTS, STATIC_PATHS, SyncOutcome, find_repository_root, sync_resources};

    fn write_file(path: &Path, content: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn seed_repo(repo: &Path) {
        for rel in STATIC_PATHS {
            if *rel == "src/rp/shaders/glsl" {
                write_file(
                    &repo.join("src/rp/shaders/glsl/adrb_screen.fragment"),
                    b"// screen v1",
                );
                write_file(
                    &repo.join("src/rp/shaders/glsl/adrb_planets.h"),
                    b"// planets v1",
                );
            } else {
                write_file(&repo.join(rel), format!("content:{rel}").as_bytes());
            }
        }
        for root in MOD_PY_ROOTS {
            write_file(&repo.join(root).join("init_mod.py"), b"VALUE = 1\n");
        }
    }

    #[test]
    fn syncs_added_updated_removed_and_cleans_pyc() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        let bundled = repo.join("editor/release/resources");
        seed_repo(&repo);

        // 模拟发布包内自带的 python 目录，验证不会被触碰。
        let bundled_python_marker = bundled.join("python/marker.txt");
        write_file(&bundled_python_marker, b"keep");

        // 1. 首次全量同步
        let first = sync_resources(&repo, &bundled).unwrap();
        assert_eq!(
            first,
            SyncOutcome::Synced {
                added: 14,
                updated: 0,
                removed: 0,
            }
        );

        // 2. 再次校验应完全一致，无需写入
        assert_eq!(sync_resources(&repo, &bundled).unwrap(), SyncOutcome::UpToDate);

        // 3. 模拟修改模组脚本与着色器，并放一个过期 .pyc 与多余旧文件
        write_file(
            &repo.join("src/bp/adrb_scripts/common/init_mod.py"),
            b"VALUE = 2\n",
        );
        write_file(
            &repo.join("src/rp/shaders/glsl/adrb_planets.h"),
            b"// planets v2",
        );
        let stale_pyc = bundled.join("src/bp/adrb_scripts/common/__pycache__/init_mod.cpython-312.pyc");
        write_file(&stale_pyc, b"stale pyc");
        let extra_shader = bundled.join("src/rp/shaders/glsl/obsolete.h");
        write_file(&extra_shader, b"old");
        let extra_py = bundled.join("src/bp/adrb_scripts/lib/removed_chart.py");
        write_file(&extra_py, b"old");
        let extra_py_pyc = bundled.join("src/bp/adrb_scripts/lib/__pycache__/removed_chart.cpython-312.pyc");
        write_file(&extra_py_pyc, b"old pyc");

        let second = sync_resources(&repo, &bundled).unwrap();
        assert_eq!(
            second,
            SyncOutcome::Synced {
                added: 0,
                updated: 2,
                removed: 2,
            }
        );
        assert_eq!(
            fs::read(bundled.join("src/bp/adrb_scripts/common/init_mod.py")).unwrap(),
            b"VALUE = 2\n"
        );
        assert_eq!(
            fs::read(bundled.join("src/rp/shaders/glsl/adrb_planets.h")).unwrap(),
            b"// planets v2"
        );
        assert!(!stale_pyc.exists());
        assert!(!extra_shader.exists());
        assert!(!extra_py.exists());
        assert!(!extra_py_pyc.exists());
        assert!(bundled_python_marker.is_file());
        assert_eq!(sync_resources(&repo, &bundled).unwrap(), SyncOutcome::UpToDate);
    }

    #[test]
    fn locates_repository_only_for_in_repo_release() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        seed_repo(&repo);
        let release_dir = repo.join("editor/release");
        let bundled = release_dir.join("resources");
        fs::create_dir_all(&bundled).unwrap();

        assert_eq!(find_repository_root(&release_dir, &bundled), Some(repo.clone()));

        let standalone = dir.path().join("standalone");
        let standalone_bundled = standalone.join("resources");
        write_file(&standalone_bundled.join("editor/preview.py"), b"x");
        write_file(
            &standalone_bundled.join("src/rp/shaders/glsl/adrb_screen.fragment"),
            b"x",
        );
        write_file(&standalone_bundled.join("tools/convert_chart.py"), b"x");
        assert_eq!(find_repository_root(&standalone, &standalone_bundled), None);
    }
}
