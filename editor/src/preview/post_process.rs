use std::path::Path;

use glow::{HasContext, NativeProgram, NativeTexture, NativeUniformLocation, PixelUnpackData};
use serde::{Deserialize, Serialize};

use super::shader;

#[derive(Default, Deserialize, Serialize)]
pub struct FrameEffects {
    #[serde(rename = "adrb_chart_bloom")]
    bloom: Option<[[f32; 4]; 2]>,
    #[serde(rename = "adrb_chart_distortion")]
    distortion: Option<[[f32; 4]; 3]>,
    #[serde(rename = "adrb_chart_color")]
    color: Option<[[f32; 4]; 3]>,
    #[serde(rename = "adrb_chart_atmosphere")]
    atmosphere: Option<[[f32; 4]; 3]>,
}

impl FrameEffects {
    pub fn is_empty(&self) -> bool {
        self.bloom.is_none()
            && self.distortion.is_none()
            && self.color.is_none()
            && self.atmosphere.is_none()
    }
}

pub(super) struct TargetTexture {
    texture: NativeTexture,
    format: u32,
    size: [u32; 2],
    attached: bool,
}

impl TargetTexture {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        Self::with_format(gl, glow::RGBA8)
    }

    pub fn with_format(gl: &glow::Context, format: u32) -> Result<Self, String> {
        unsafe {
            let texture = gl.create_texture()?;
            gl.active_texture(glow::TEXTURE3);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for parameter in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::LINEAR as i32);
            }
            for parameter in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, glow::CLAMP_TO_EDGE as i32);
            }
            Ok(Self {
                texture,
                format,
                size: [0, 0],
                attached: false,
            })
        }
    }

    pub fn attach(
        &mut self,
        gl: &glow::Context,
        [width, height]: [u32; 2],
        force_attach: bool,
    ) -> Result<bool, String> {
        let resize = self.size != [width, height];
        if !resize && !force_attach && self.attached {
            return Ok(false);
        }
        unsafe {
            if resize {
                gl.active_texture(glow::TEXTURE3);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    self.format as i32,
                    width as i32,
                    height as i32,
                    0,
                    glow::RGBA,
                    if self.format == glow::RGBA32F {
                        glow::FLOAT
                    } else {
                        glow::UNSIGNED_BYTE
                    },
                    PixelUnpackData::Slice(None),
                );
            }
            if resize || force_attach || !self.attached {
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(self.texture),
                    0,
                );
                self.attached = true;
            }
            if resize {
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    return Err("无法创建谱面预览帧缓冲".into());
                }
                self.size = [width, height];
            }
            gl.viewport(0, 0, width as i32, height as i32);
        }
        Ok(resize)
    }

    pub fn delete(&self, gl: &glow::Context) {
        unsafe { gl.delete_texture(self.texture) };
    }
}

struct Pass {
    program: NativeProgram,
    uniforms: [Option<NativeUniformLocation>; 3],
}

impl Pass {
    fn new(gl: &glow::Context, program: NativeProgram) -> Self {
        unsafe {
            gl.use_program(Some(program));
            for (slot, sampler) in [(0, "TEXTURE_0"), (1, "TEXTURE_1")] {
                gl.uniform_1_i32(gl.get_uniform_location(program, sampler).as_ref(), slot);
            }
            let uniforms = std::array::from_fn(|i| {
                gl.get_uniform_location(program, &format!("EXTRA_VECTOR{}", i + 1))
            });
            Self { program, uniforms }
        }
    }

    fn draw(
        &self,
        gl: &glow::Context,
        target: &mut TargetTexture,
        size: [u32; 2],
        values: &[[f32; 4]],
        source: NativeTexture,
        original: Option<NativeTexture>,
    ) -> Result<(), String> {
        target.attach(gl, size, true)?;
        unsafe {
            gl.use_program(Some(self.program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(source));
            if let Some(original) = original {
                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, Some(original));
            }
            for (location, value) in self.uniforms.iter().zip(values) {
                gl.uniform_4_f32_slice(location.as_ref(), value);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        Ok(())
    }
}

pub(super) struct PostProcess {
    passes: [Pass; 7],
    scratch: TargetTexture,
    half: [TargetTexture; 2],
}

impl PostProcess {
    pub fn new(gl: &glow::Context, directory: &Path, cache: &Path) -> Result<Self, String> {
        let mut passes = Vec::new();
        let mut targets = Vec::new();
        let prepared = (|| {
            for (filename, define) in [
                ("adrb_chart_bloom.fragment", "#define ADRB_BLOOM_PICK\n"),
                ("adrb_chart_bloom.fragment", "#define ADRB_BLOOM_HORIZONTAL\n"),
                ("adrb_chart_bloom.fragment", "#define ADRB_BLOOM_VERTICAL\n"),
                ("adrb_chart_bloom.fragment", "#define ADRB_BLOOM_COMBINE\n"),
                ("adrb_chart_distortion.fragment", ""),
                ("adrb_chart_color.fragment", ""),
                ("adrb_chart_atmosphere.fragment", ""),
            ] {
                let program = shader::post_program(gl, directory, cache, filename, define)?;
                passes.push(Pass::new(gl, program));
            }
            for _ in 0..3 {
                targets.push(TargetTexture::new(gl)?);
            }
            Ok::<_, String>(())
        })();
        if let Err(error) = prepared {
            for pass in passes {
                unsafe { gl.delete_program(pass.program) };
            }
            for target in targets {
                target.delete(gl);
            }
            return Err(error);
        }
        let [scratch, first, second] = targets.try_into().ok().unwrap();
        Ok(Self {
            passes: passes.try_into().ok().unwrap(),
            scratch,
            half: [first, second],
        })
    }

    pub fn render(
        &mut self,
        gl: &glow::Context,
        main: &mut TargetTexture,
        size: [u32; 2],
        effects: &FrameEffects,
    ) -> Result<(), String> {
        let [pick, horizontal, vertical, combine, distortion, color, atmosphere] = &self.passes;
        let mut in_main = true;
        if let Some(values) = &effects.bloom {
            let half_size = size.map(|axis| axis.div_ceil(2));
            let [first, second] = &mut self.half;
            pick.draw(gl, first, half_size, values, main.texture, None)?;
            horizontal.draw(gl, second, half_size, values, first.texture, None)?;
            vertical.draw(gl, first, half_size, values, second.texture, None)?;
            combine.draw(gl, &mut self.scratch, size, values, first.texture, Some(main.texture))?;
            in_main = false;
        }

        // 按游戏中的顺序串联滤镜，每一遍使用另一张全尺寸纹理作为输出。
        for (pass, values) in [
            (distortion, &effects.distortion),
            (color, &effects.color),
            (atmosphere, &effects.atmosphere),
        ] {
            if let Some(values) = values {
                let (source, target) = if in_main {
                    (main.texture, &mut self.scratch)
                } else {
                    (self.scratch.texture, &mut *main)
                };
                pass.draw(gl, target, size, values, source, None)?;
                in_main = !in_main;
            }
        }
        Ok(())
    }

    pub fn delete(&self, gl: &glow::Context) {
        for pass in &self.passes {
            unsafe { gl.delete_program(pass.program) };
        }
        for target in self.half.iter().chain([&self.scratch]) {
            target.delete(gl);
        }
    }
}
