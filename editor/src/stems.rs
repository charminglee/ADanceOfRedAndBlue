use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Deserialize;

use crate::audio::{PEAKS_PER_SECOND, Track};

const SKILL_SCRIPT: &str = ".agents/skills/adrb-chart-design/scripts/extract_stem_waveforms.py";

#[derive(Deserialize)]
struct WaveformPayload {
    duration: f64,
    fps: usize,
    stems: Vec<StemEntry>,
}

#[derive(Deserialize)]
struct StemEntry {
    id: String,
    audio_path: String,
    peaks: Vec<f32>,
}

struct PythonLauncher {
    program: PathBuf,
    prefix_args: Vec<&'static str>,
    explicit_path: Option<PathBuf>,
}

pub fn separate(audio: &Path) -> Result<Vec<Track>, String> {
    if !audio.is_file() {
        return Err(format!("未找到音频文件：{}", audio.display()));
    }
    let repo_root = find_repo_root();
    let script = find_script(repo_root.as_deref())?;
    let launcher = find_python(repo_root.as_deref())?;
    let output_dir = resolve_output_dir(audio, repo_root.as_deref());
    let json_path = output_dir.join("waveforms.json");

    let mut command = Command::new(&launcher.program);
    command.args(&launcher.prefix_args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW.0);
    }
    command
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .arg("-B")
        .arg(&script)
        .arg(audio)
        .arg("-o")
        .arg(&output_dir)
        .arg("--json-out")
        .arg(&json_path)
        .arg("--fps")
        .arg(PEAKS_PER_SECOND.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(python) = &launcher.explicit_path {
        command.arg("--python").arg(python);
    }

    let output = command
        .output()
        .map_err(|error| format!("启动 Demucs 分轨进程失败 · {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = extract_error_line(&stderr)
            .or_else(|| extract_error_line(&stdout))
            .unwrap_or_else(|| format!("退出码 {}", output.status));
        return Err(detail);
    }

    let raw = fs::read(&json_path)
        .map_err(|error| format!("读取分轨波形数据失败（{}）· {error}", json_path.display()))?;
    let payload: WaveformPayload =
        serde_json::from_slice(&raw).map_err(|error| format!("解析分轨波形数据失败 · {error}"))?;
    if payload.stems.is_empty() {
        return Err("分轨脚本未输出任何音轨".into());
    }

    let mut tracks = Vec::with_capacity(payload.stems.len());
    for stem in payload.stems {
        let path = PathBuf::from(&stem.audio_path);
        if !path.is_file() {
            return Err(format!("未找到分轨音频文件：{}", path.display()));
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .unwrap_or(&stem.id)
            .to_owned();
        let track = if payload.fps == PEAKS_PER_SECOND && !stem.peaks.is_empty() {
            let duration = if payload.duration > 0.0 {
                payload.duration
            } else {
                stem.peaks.len() as f64 / PEAKS_PER_SECOND as f64
            };
            Track::from_peaks(path, name, duration, stem.peaks)
        } else {
            Track::read(path)?
        };
        tracks.push(track);
    }
    Ok(tracks)
}

fn find_repo_root() -> Option<PathBuf> {
    let mut seeds = Vec::new();
    if let Ok(executable) = env::current_exe()
        && let Some(parent) = executable.parent()
    {
        seeds.push(parent.to_path_buf());
    }
    if let Ok(cwd) = env::current_dir() {
        seeds.push(cwd);
    }
    seeds.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));

    for seed in seeds {
        for ancestor in seed.ancestors() {
            if ancestor.join(SKILL_SCRIPT).is_file() {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    None
}

fn find_script(repo_root: Option<&Path>) -> Result<PathBuf, String> {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        let bundled = directory.join("resources/scripts/extract_stem_waveforms.py");
        if bundled.is_file() {
            return Ok(bundled);
        }
    }
    if let Some(root) = repo_root {
        let script = root.join(SKILL_SCRIPT);
        if script.is_file() {
            return Ok(script);
        }
    }
    Err("未找到 extract_stem_waveforms.py 分轨脚本".into())
}

fn find_python(repo_root: Option<&Path>) -> Result<PythonLauncher, String> {
    if let Ok(custom) = env::var("ADRB_DEMUCS_PYTHON")
        && !custom.trim().is_empty()
    {
        let path = PathBuf::from(custom.trim());
        if path.is_file() {
            return Ok(PythonLauncher {
                program: path.clone(),
                prefix_args: Vec::new(),
                explicit_path: Some(path),
            });
        }
        return Err(format!(
            "环境变量 ADRB_DEMUCS_PYTHON 指向的解释器不存在：{}",
            path.display()
        ));
    }

    let venv_rel = if cfg!(target_os = "windows") {
        ".venv/Scripts/python.exe"
    } else {
        ".venv/bin/python"
    };

    if let Some(root) = repo_root {
        let candidate = root.join(venv_rel);
        if candidate.is_file() {
            return Ok(PythonLauncher {
                program: candidate.clone(),
                prefix_args: Vec::new(),
                explicit_path: Some(candidate),
            });
        }
    }

    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for ancestor in directory.ancestors() {
            let candidate = ancestor.join(venv_rel);
            if candidate.is_file() {
                return Ok(PythonLauncher {
                    program: candidate.clone(),
                    prefix_args: Vec::new(),
                    explicit_path: Some(candidate),
                });
            }
        }
    }

    if cfg!(target_os = "windows") {
        Ok(PythonLauncher {
            program: PathBuf::from("py"),
            prefix_args: vec!["-3"],
            explicit_path: None,
        })
    } else {
        Ok(PythonLauncher {
            program: PathBuf::from("python3"),
            prefix_args: Vec::new(),
            explicit_path: None,
        })
    }
}

fn resolve_output_dir(audio: &Path, repo_root: Option<&Path>) -> PathBuf {
    let stem = audio
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("audio");
    if let Some(root) = repo_root {
        return root.join(".tmp").join(format!("{stem}_stems"));
    }
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/stems").join(stem);
    }
    env::temp_dir().join("adrb-stems").join(stem)
}

fn extract_error_line(output: &str) -> Option<String> {
    output
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}
