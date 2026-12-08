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

pub struct Gpu {
    gl: glow::Context,
    _context: context::PreviewContext,
    program: glow::NativeProgram,
    uniforms: [Option<NativeUniformLocation>; 4],
    clock: Option<NativeUniformLocation>,
    framebuffer: glow::NativeFramebuffer,
    vertex_array: glow::NativeVertexArray,
    color: TargetTexture,
    textures: [NativeTexture; 3],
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
                let name = format!("TEXTURE_{index}");
                gl.uniform_1_i32(
                    gl.get_uniform_location(program, &name).as_ref(),
                    slot as i32,
                );
            }
            let uniforms = std::array::from_fn(|index| {
                gl.get_uniform_location(program, &format!("EXTRA_ACTOR_UNIFORM{}", index + 1))
            });
            let clock = gl.get_uniform_location(program, "TIME");
            let vertex_array = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vertex_array));
            let color = TargetTexture::new(&gl)?;
            let framebuffer = gl.create_framebuffer()?;
            let max_size = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            Ok(Self {
                gl,
                _context: context,
                program,
                uniforms,
                clock,
                framebuffer,
                vertex_array,
                color,
                textures: textures.try_into().unwrap(),
                shader_directory,
                shader_cache: cache.to_path_buf(),
                post_process: None,
                max_size,
            })
        }
    }

    pub fn upload(&mut self, atlas: &Atlas, rgb: &[u8]) -> Result<(), String> {
        let gl = &self.gl;
        let [width, height] = atlas.size;
        unsafe {
            gl.use_program(Some(self.program));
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
            gl.uniform_2_f32(
                gl.get_uniform_location(self.program, "TRACK_ATLAS_SIZE")
                    .as_ref(),
                width as f32,
                height as f32,
            );
            for (name, value) in shader::LIMITS.into_iter().zip(atlas.limits) {
                gl.uniform_1_i32(gl.get_uniform_location(self.program, name).as_ref(), value);
            }
            for (name, value) in shader::OFFSETS.into_iter().zip([atlas.effects, atlas.menu]) {
                gl.uniform_1_f32(gl.get_uniform_location(self.program, name).as_ref(), value);
            }
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("上传轨道图集失败 · OpenGL {error:#x}"));
            }
        }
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
        words: [[f32; 4]; 4],
        effects: &FrameEffects,
    ) -> Result<Arc<RenderImage>, String> {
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
        unsafe {
            // 后处理使用同一组纹理槽，回到棋盘前重新绑定它的图集。
            gl.use_program(Some(self.program));
            for (slot, texture) in self.textures.into_iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + slot as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            }
            gl.uniform_1_f32(self.clock.as_ref(), time.rem_euclid(210.0) as f32);
            for (location, word) in self.uniforms.iter().zip(words) {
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
                glow::BGRA,
                glow::UNSIGNED_BYTE,
                PixelPackData::Slice(Some(&mut pixels)),
            );
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("绘制谱面失败 · OpenGL {error:#x}"));
            }
        }
        let frame = Frame::new(RgbaImage::from_raw(width, height, pixels).unwrap());
        Ok(Arc::new(RenderImage::new([frame])))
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
            self.gl.delete_program(self.program);
        }
    }
}
