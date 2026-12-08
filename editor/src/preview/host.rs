use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::{Atlas, FrameRequest, ViewCamera, post_process::FrameEffects};

#[derive(Default, Clone, Debug, Deserialize, Serialize)]
pub struct FrameState {
    pub step: usize,
    pub finished: bool,
    pub bpm: f64,
    pub anchor: [f32; 2],
    pub orbit: [f32; 2],
}

#[derive(Deserialize)]
pub struct FramePayload {
    pub uniforms: [[f32; 4]; 4],
    pub camera: ViewCamera,
    #[serde(default)]
    pub effects: FrameEffects,
    #[serde(default)]
    pub song_time: f32,
    #[serde(default)]
    pub state: FrameState,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply<T> {
    Data { data: T },
    Error { error: String },
}

pub struct ChartHost {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl ChartHost {
    pub fn new(root: &Path, python: &Path) -> Result<Self, String> {
        if !python.is_file() {
            return Err(format!("未找到虚拟环境 Python：{}", python.display()));
        }
        let mut command = Command::new(python);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            use windows::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW.0);
        }
        let mut child = command
            .args(["-I", "-B", "-u"])
            .arg(root.join("editor/preview.py"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("启动模组谱面编译器失败 · {error}"))?;
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self {
            child,
            input,
            output,
        })
    }

    fn request<T: DeserializeOwned>(&mut self, value: Value) -> Result<T, String> {
        serde_json::to_writer(&mut self.input, &value).map_err(|error| error.to_string())?;
        self.input
            .write_all(b"\n")
            .map_err(|error| error.to_string())?;
        let mut line = Vec::new();
        if self
            .output
            .read_until(b'\n', &mut line)
            .map_err(|error| error.to_string())?
            == 0
        {
            return Err("模组谱面编译器已退出".into());
        }
        match serde_json::from_slice(&line)
            .map_err(|error| format!("读取模组编译结果失败 · {error}"))?
        {
            Reply::Data { data } => Ok(data),
            Reply::Error { error } => Err(error),
        }
    }

    pub fn read_py(&mut self, path: &Path) -> Result<Value, String> {
        let path = path
            .to_str()
            .ok_or_else(|| "谱面路径包含无效字符".to_owned())?;
        self.request(json!({ "action": "read_py", "path": path }))
    }

    pub fn format_py(&mut self, source: Value) -> Result<String, String> {
        self.request(json!({ "action": "format_py", "source": source }))
    }

    pub fn compile(&mut self, source: Value, stem: String) -> Result<(Atlas, Vec<u8>), String> {
        let atlas: Atlas =
            self.request(json!({ "action": "compile", "source": source, "stem": stem }))?;
        let [width, height] = atlas.size;
        if width == 0 || height == 0 || width > 512 || height > 4096 || atlas.steps.is_empty() {
            return Err("模组编译器返回了无效的图集或谱面".into());
        }
        let mut rgb = vec![0; width as usize * height as usize * 3];
        self.output
            .read_exact(&mut rgb)
            .map_err(|error| error.to_string())?;
        Ok((atlas, rgb))
    }

    pub fn frame(&mut self, frame: FrameRequest, size: [u32; 2]) -> Result<FramePayload, String> {
        self.request(json!({
            "action": "frame", "time": frame.view.time, "run": frame.view.run, "playtest": frame.view.playtest,
            "camera": frame.view.camera, "inputs": frame.inputs, "size": size,
        }))
    }
}

impl Drop for ChartHost {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
