use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use glow::{HasContext, NativeTexture, NativeUniformLocation, PixelPackData, PixelUnpackData};
use gpui::RenderImage;
use image::{Frame, ImageReader, RgbaImage};

use super::{
    Atlas, context,
    post_process::{FrameEffects, PostProcess, TargetTexture},
    shader,
};

#[derive(Clone, Copy)]
struct AtlasLayout {
    size: [u32; 2],
    limits: [i32; 4],
    effects: f32,
    menu: f32,
}

struct ProgramBindings {
    program: glow::NativeProgram,
    uniforms: [Option<NativeUniformLocation>; 4],
    clock: Option<NativeUniformLocation>,
    custom_bg_time: Option<NativeUniformLocation>,
}

impl ProgramBindings {
    unsafe fn new(gl: &glow::Context, program: glow::NativeProgram) -> Self {
        unsafe {
            gl.use_program(Some(program));
            for slot in 0..3 {
                let name = format!("TEXTURE_{slot}");
                gl.uniform_1_i32(
                    gl.get_uniform_location(program, &name).as_ref(),
                    slot as i32,
                );
            }
            let uniforms = std::array::from_fn(|index| {
                gl.get_uniform_location(program, &format!("EXTRA_ACTOR_UNIFORM{}", index + 1))
            });
            let clock = gl.get_uniform_location(program, "TIME");
            let custom_bg_time = gl.get_uniform_location(program, shader::CUSTOM_BG_TIME_UNIFORM);
            Self {
                program,
                uniforms,
                clock,
                custom_bg_time,
            }
        }
    }

    unsafe fn apply_atlas(&self, gl: &glow::Context, layout: AtlasLayout) {
        let [width, height] = layout.size;
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(
                gl.get_uniform_location(self.program, "TRACK_ATLAS_SIZE")
                    .as_ref(),
                width as f32,
                height as f32,
            );
            for (name, value) in shader::LIMITS.into_iter().zip(layout.limits) {
                gl.uniform_1_i32(gl.get_uniform_location(self.program, name).as_ref(), value);
            }
            for (name, value) in shader::OFFSETS
                .into_iter()
                .zip([layout.effects, layout.menu])
            {
                gl.uniform_1_f32(gl.get_uniform_location(self.program, name).as_ref(), value);
            }
        }
    }
}

pub struct Gpu {
    gl: glow::Context,
    _context: context::PreviewContext,
    default_program: ProgramBindings,
    custom_program: Option<ProgramBindings>,
    framebuffer: glow::NativeFramebuffer,
    vertex_array: glow::NativeVertexArray,
    color: TargetTexture,
    textures: [NativeTexture; 3],
    atlas_layout: Option<AtlasLayout>,
    shader_directory: PathBuf,
    shader_cache: PathBuf,
    post_process: Option<PostProcess>,
    max_size: u32,
}

impl Gpu {
    pub fn new(root: &Path, cache: &Path) -> Result<Self, String> {
        let (context, gl) =
            context::create().map_err(|error| format!("初始化 OpenGL 失败 · {error}"))?;
        let shader_directory = root.join("src/rp/shaders/glsl");
        let program = shader::program(&gl, &shader_directory, cache)?;
        let textures_path = root.join("src/rp/textures/entity/adrb");
        let read_texture = |filename| -> Result<RgbaImage, String> {
            let path = textures_path.join(filename);
            ImageReader::open(&path)
                .map_err(|error| format!("{} · {error}", path.display()))?
                .decode()
                .map(|image| image.into_rgba8())
                .map_err(|error| error.to_string())
        };
        let font = read_texture("font_atlas.png")?;
        let graphics = read_texture("graphics_atlas.png")?;

        unsafe {
            gl.use_program(Some(program));
            gl.disable(glow::DITHER);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let mut textures = Vec::with_capacity(3);
            for (index, (data, filter)) in [
                (Some(font), glow::NEAREST),
                (Some(graphics), glow::LINEAR),
                (None, glow::NEAREST),
            ]
            .into_iter()
            .enumerate()
            {
                let slot = index as u32;
                let texture = gl.create_texture()?;
                textures.push(texture);
                gl.active_texture(glow::TEXTURE0 + slot);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                for parameter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, filter as i32);
                }
                for parameter in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::CLAMP_TO_EDGE as i32);
                }
                if let Some(data) = data {
                    gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        glow::RGBA8 as i32,
                        data.width() as i32,
                        data.height() as i32,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        PixelUnpackData::Slice(Some(&data)),
                    );
                }
            }
            let default_program = ProgramBindings::new(&gl, program);
            let vertex_array = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vertex_array));
            let color = TargetTexture::new(&gl)?;
            let framebuffer = gl.create_framebuffer()?;
            let max_size = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            Ok(Self {
                gl,
                _context: context,
                default_program,
                custom_program: None,
                framebuffer,
                vertex_array,
                color,
                textures: textures.try_into().unwrap(),
                atlas_layout: None,
                shader_directory,
                shader_cache: cache.to_path_buf(),
                post_process: None,
                max_size,
            })
        }
    }

    fn active_program(&self) -> &ProgramBindings {
        self.custom_program.as_ref().unwrap_or(&self.default_program)
    }

    pub fn set_background_shader(
        &mut self,
        source: Option<&str>,
    ) -> Result<Option<String>, String> {
        let custom = source.filter(|code| !code.trim().is_empty());
        unsafe {
            while self.gl.get_error() != glow::NO_ERROR {}
        }
        let Some(code) = custom else {
            if let Some(old) = self.custom_program.take() {
                unsafe {
                    self.gl.delete_program(old.program);
                }
            }
            if let Some(layout) = self.atlas_layout {
                unsafe {
                    self.default_program.apply_atlas(&self.gl, layout);
                }
            }
            return Ok(None);
        };

        let (program, entry) = shader::program_with_background(
            &self.gl,
            &self.shader_directory,
            &self.shader_cache,
            Some(code),
        )?;
        let bindings = unsafe { ProgramBindings::new(&self.gl, program) };
        if let Some(layout) = self.atlas_layout {
            unsafe {
                bindings.apply_atlas(&self.gl, layout);
            }
        }
        if let Some(old) = self.custom_program.replace(bindings) {
            unsafe {
                self.gl.delete_program(old.program);
            }
        }
        let error = unsafe { self.gl.get_error() };
        if error != glow::NO_ERROR {
            return Err(format!("绑定背景着色器失败 · OpenGL {error:#x}"));
        }
        Ok(entry)
    }

    pub fn upload(&mut self, atlas: &Atlas, rgb: &[u8]) -> Result<(), String> {
        let layout = AtlasLayout {
            size: atlas.size,
            limits: atlas.limits,
            effects: atlas.effects,
            menu: atlas.menu,
        };
        let gl = &self.gl;
        let [width, height] = layout.size;
        unsafe {
            gl.active_texture(glow::TEXTURE2);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.textures[2]));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGB8 as i32,
                width as i32,
                height as i32,
                0,
                glow::RGB,
                glow::UNSIGNED_BYTE,
                PixelUnpackData::Slice(Some(rgb)),
            );
            self.default_program.apply_atlas(gl, layout);
            if let Some(custom) = &self.custom_program {
                custom.apply_atlas(gl, layout);
            }
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("上传轨道图集失败 · OpenGL {error:#x}"));
            }
        }
        self.atlas_layout = Some(layout);
        Ok(())
    }

    pub fn frame_size(&self, requested: [u32; 2]) -> [u32; 2] {
        let scale = self.max_size / 3;
        [
            requested[0].clamp(1, scale * 3),
            requested[1].clamp(1, scale * 2),
        ]
    }

    pub fn render(
        &mut self,
        size: [u32; 2],
        time: f64,
        song_time: f32,
        words: [[f32; 4]; 4],
        effects: &FrameEffects,
    ) -> Result<Arc<RenderImage>, String> {
        let [width, height] = size;
        let pixels = self.render_pixels(size, time, song_time, words, effects, glow::BGRA)?;
        let frame = Frame::new(RgbaImage::from_raw(width, height, pixels).unwrap());
        Ok(Arc::new(RenderImage::new([frame])))
    }

    pub fn render_rgba(
        &mut self,
        size: [u32; 2],
        time: f64,
        song_time: f32,
        words: [[f32; 4]; 4],
        effects: &FrameEffects,
    ) -> Result<RgbaImage, String> {
        let [width, height] = size;
        let pixels = self.render_pixels(size, time, song_time, words, effects, glow::RGBA)?;
        RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "组装预览图像缓冲失败".to_owned())
    }

    fn render_pixels(
        &mut self,
        size: [u32; 2],
        time: f64,
        song_time: f32,
        words: [[f32; 4]; 4],
        effects: &FrameEffects,
        pixel_format: u32,
    ) -> Result<Vec<u8>, String> {
        let gl = &self.gl;
        let [width, height] = size;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        if !effects.is_empty() && self.post_process.is_none() {
            self.post_process = Some(PostProcess::new(
                gl,
                &self.shader_directory,
                &self.shader_cache,
            )?);
        }
        self.color.attach(gl, size)?;
        let active = self.active_program();
        unsafe {
            // 后处理使用同一组纹理槽，回到棋盘前重新绑定它的图集。
            gl.use_program(Some(active.program));
            for (slot, texture) in self.textures.into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + slot as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            }
            gl.uniform_1_f32(active.clock.as_ref(), time.rem_euclid(210.0) as f32);
            gl.uniform_1_f32(active.custom_bg_time.as_ref(), song_time);
            for (location, word) in active.uniforms.iter().zip(words) {
                gl.uniform_4_f32_slice(location.as_ref(), &word);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        if !effects.is_empty() && let Some(post_process) = &mut self.post_process {
            post_process.render(gl, &mut self.color, size, effects)?;
        }
        unsafe {
            gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                pixel_format,
                glow::UNSIGNED_BYTE,
                PixelPackData::Slice(Some(&mut pixels)),
            );
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("绘制谱面失败 · OpenGL {error:#x}"));
            }
        }
        Ok(pixels)
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        if let Some(post_process) = &self.post_process {
            post_process.delete(&self.gl);
        }
        self.color.delete(&self.gl);
        unsafe {
            for texture in self.textures {
                self.gl.delete_texture(texture);
            }
            self.gl.delete_framebuffer(self.framebuffer);
            self.gl.delete_vertex_array(self.vertex_array);
            if let Some(custom) = self.custom_program.take() {
                self.gl.delete_program(custom.program);
            }
            self.gl.delete_program(self.default_program.program);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tempfile::tempdir;

    use super::Gpu;
    use crate::preview::{FrameRequest, FrameView, host::ChartHost};

    #[test]
    fn compiles_artificial_chariot_as_custom_background_and_recovers_on_error() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let cache = tempdir().unwrap();
        let mut gpu = Gpu::new(&root, cache.path()).expect("init OpenGL context");

        let chariot_path = root.join("src/rp/shaders/glsl/adrb_bg_artificial_chariot.h");
        let chariot_code = std::fs::read_to_string(&chariot_path).unwrap();
        let entry = gpu
            .set_background_shader(Some(&chariot_code))
            .expect("artificial chariot shader should compile cleanly");
        assert_eq!(entry.as_deref(), Some("drawBackground_artificial_chariot"));

        // 语法错误时应返回错误且不破坏当前有效程序
        let invalid = "vec3 drawBackground_bad(vec2 uv, highp vec2 world, highp float songTime) { return unknown_symbol; }";
        let err = gpu.set_background_shader(Some(invalid)).unwrap_err();
        assert!(!err.is_empty());

        // 清空自定义代码后可恢复默认背景着色器
        let restored = gpu
            .set_background_shader(None)
            .expect("default background shader should restore cleanly");
        assert_eq!(restored, None);
    }

    #[test]
    fn renders_artificial_chariot_matching_builtin_background() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let python = if cfg!(target_os = "windows") {
            root.join(".venv/Scripts/python.exe")
        } else {
            root.join(".venv/bin/python")
        };
        let chart_path = root.join("src/bp/adrb_scripts/lib/charts/test_chart12.py");
        if !python.is_file() || !chart_path.is_file() {
            return;
        }
        let cache = tempdir().unwrap();
        let mut host = ChartHost::new(&root, &python).expect("start preview host");
        let mut gpu = Gpu::new(&root, cache.path()).expect("init OpenGL context");

        let source = host.read_py(&chart_path).expect("read test_chart12.py");
        let (atlas, rgb) = host
            .compile(source, "test_chart12".into())
            .expect("compile test_chart12");
        gpu.upload(&atlas, &rgb).expect("upload atlas");

        let size = [360, 240];
        let payload = host
            .frame(
                FrameRequest {
                    view: FrameView {
                        size,
                        time: 42.0,
                        camera: None,
                        run: 1,
                        playtest: false,
                        shader_revision: 0,
                    },
                    inputs: Vec::new(),
                },
                size,
            )
            .expect("frame payload");
        assert!(payload.song_time > 40.0);

        let empty_bg = gpu
            .render(size, 42.0, payload.song_time, payload.uniforms, &payload.effects)
            .expect("render empty background");

        let chariot_code =
            std::fs::read_to_string(root.join("src/rp/shaders/glsl/adrb_bg_artificial_chariot.h"))
                .unwrap();
        gpu.set_background_shader(Some(&chariot_code))
            .expect("apply artificial chariot custom background");

        let custom = gpu
            .render(size, 42.0, payload.song_time, payload.uniforms, &payload.effects)
            .expect("render custom");

        // 着色器为空时即使加载 test_chart12 也不应偷偷绘制模组内置背景
        assert_ne!(
            empty_bg.as_bytes(0).unwrap(),
            custom.as_bytes(0).unwrap(),
            "空着色器不应绘制内置背景"
        );

        // 与模组原版 adrb_backgrounds.h 的渲染输出逐像素一致
        let builtin_program =
            crate::preview::shader::builtin_mod_program(&gpu.gl, &gpu.shader_directory, &gpu.shader_cache)
                .expect("compile mod builtin program");
        let builtin_bindings = unsafe { super::ProgramBindings::new(&gpu.gl, builtin_program) };
        if let Some(layout) = gpu.atlas_layout {
            unsafe {
                builtin_bindings.apply_atlas(&gpu.gl, layout);
            }
        }
        let old_custom = gpu.custom_program.replace(builtin_bindings);
        let builtin = gpu
            .render(size, 42.0, payload.song_time, payload.uniforms, &payload.effects)
            .expect("render mod builtin");
        if let Some(old_builtin) = gpu.custom_program.take() {
            unsafe {
                glow::HasContext::delete_program(&gpu.gl, old_builtin.program);
            }
        }
        gpu.custom_program = old_custom;

        let a = builtin.as_bytes(0).unwrap();
        let b = custom.as_bytes(0).unwrap();
        assert_eq!(a.len(), b.len());
        let total_diff: u64 = a
            .iter()
            .zip(b.iter())
            .map(|(&x, &y)| u64::from(x.abs_diff(y)))
            .sum();
        let mean_diff = total_diff as f64 / a.len() as f64;
        assert!(
            mean_diff < 0.5,
            "自定义背景与内置背景平均像素差过大：{mean_diff:.4}"
        );

        // 清空着色器后，test_chart12 也应恢复为纯底色（与 empty_bg 完全一致）
        gpu.set_background_shader(None)
            .expect("clear custom background");
        let after_clear = gpu
            .render(size, 42.0, payload.song_time, payload.uniforms, &payload.effects)
            .expect("render after clear");
        assert_eq!(
            empty_bg.as_bytes(0).unwrap(),
            after_clear.as_bytes(0).unwrap(),
            "清空着色器后应与初始空着色器画面完全一致"
        );
    }
}
