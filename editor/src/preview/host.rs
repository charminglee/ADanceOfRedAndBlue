use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::{Atlas, FrameRequest};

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
    pub fn new(root: &Path) -> Result<Self, String> {
        let bundled = root.join("python/python.exe");
        let mut command = if bundled.is_file() {
            Command::new(bundled)
        } else if cfg!(target_os = "windows") {
            let mut command = Command::new("py");
            command.arg("-3");
            command
        } else {
            Command::new("python3")
        };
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

    pub fn frame(&mut self, frame: FrameRequest) -> Result<[[f32; 4]; 4], String> {
        self.request(json!({
            "action": "frame", "time": frame.view.time, "run": frame.view.run, "playtest": frame.view.playtest,
            "camera": frame.view.camera, "inputs": frame.inputs,
        }))
    }
}

impl Drop for ChartHost {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
