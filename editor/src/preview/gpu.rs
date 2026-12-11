use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use glow::{
    HasContext, NativeBuffer, NativeFence, NativeTexture, NativeUniformLocation, PixelPackData,
    PixelUnpackData,
};
use gpui::RenderImage;
use image::{Frame, ImageReader, RgbaImage};

use super::{
    Atlas, FrameOutput, TilePose, ViewCamera, context,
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

fn allocate_uninit_rgba_buffer(byte_len: usize) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(byte_len);
    // 调用方会通过 OpenGL read_pixels 或 ptr::copy_nonoverlapping 完整覆盖全部字节。
    #[allow(clippy::uninit_vec)]
    unsafe {
        buffer.set_len(byte_len);
    }
    buffer
}

struct PendingReadback {
    generation: u64,
    pbo_index: usize,
    size: [u32; 2],
    camera: ViewCamera,
    tile_count: usize,
    countdown: (u64, u8),
    started: Instant,
    sync: Option<NativeFence>,
}

struct PboReadback {
    buffers: Option<[NativeBuffer; 2]>,
    byte_len: i32,
    write_index: usize,
    pending: Option<PendingReadback>,
}

impl Default for PboReadback {
    fn default() -> Self {
        Self {
            buffers: None,
            byte_len: 0,
            write_index: 0,
            pending: None,
        }
    }
}

impl PboReadback {
    fn ensure_buffers(
        &mut self,
        gl: &glow::Context,
        byte_len: usize,
    ) -> Result<[NativeBuffer; 2], String> {
        let byte_len_i32 = i32::try_from(byte_len).map_err(|_| "预览帧像素尺寸过大".to_owned())?;
        let buffers = match self.buffers {
            Some(buffers) => buffers,
            None => unsafe {
                let first = gl.create_buffer()?;
                let second = match gl.create_buffer() {
                    Ok(second) => second,
                    Err(error) => {
                        gl.delete_buffer(first);
                        return Err(error);
                    }
                };
                self.buffers = Some([first, second]);
                [first, second]
            },
        };
        if self.byte_len != byte_len_i32 {
            unsafe {
                for buffer in buffers {
                    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buffer));
                    gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, byte_len_i32, glow::STREAM_READ);
                }
                gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            }
            self.byte_len = byte_len_i32;
            self.write_index = 0;
        }
        Ok(buffers)
    }

    fn delete(&mut self, gl: &glow::Context) {
        if let Some(pending) = self.pending.take()
            && let Some(sync) = pending.sync
        {
            unsafe {
                gl.delete_sync(sync);
            }
        }
        if let Some(buffers) = self.buffers.take() {
            unsafe {
                gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
                for buffer in buffers {
                    gl.delete_buffer(buffer);
                }
            }
        }
        self.byte_len = 0;
        self.write_index = 0;
    }
}

const TILE_POSE_WIDTH: usize = 256;
const TILE_POSE_BYTES: usize = 8 * size_of::<f32>();

fn tile_pose_rows(tile_count: usize) -> usize {
    if tile_count == 0 {
        0
    } else {
        ((tile_count + 1) * 2).div_ceil(TILE_POSE_WIDTH)
    }
}

struct TilePosePass {
    bindings: ProgramBindings,
    target: TargetTexture,
    addresses: NativeTexture,
    count: Option<NativeUniformLocation>,
}

pub struct Gpu {
    gl: glow::Context,
    _context: context::PreviewContext,
    default_program: ProgramBindings,
    custom_program: Option<ProgramBindings>,
    framebuffer: glow::NativeFramebuffer,
    vertex_array: glow::NativeVertexArray,
    color: TargetTexture,
    tile_poses: TilePosePass,
    tile_count: usize,
    textures: [NativeTexture; 3],
    atlas_layout: Option<AtlasLayout>,
    shader_directory: PathBuf,
    shader_cache: PathBuf,
    post_process: Option<PostProcess>,
    board_state_dirty: bool,
    pbo: PboReadback,
    max_size: u32,
}

impl Gpu {
    pub fn new(root: &Path, cache: &Path) -> Result<Self, String> {
        let (context, gl) =
            context::create().map_err(|error| format!("初始化 OpenGL 失败 · {error}"))?;
        let shader_directory = root.join("src/rp/shaders/glsl");
        let program = shader::program(&gl, &shader_directory, cache)?;
        let pose_program = shader::tile_pose_program(&gl, &shader_directory, cache)?;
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
            let tile_poses = TilePosePass {
                bindings: ProgramBindings::new(&gl, pose_program),
                target: TargetTexture::with_format(&gl, glow::RGBA32F)?,
                addresses: gl.create_texture()?,
                count: gl.get_uniform_location(pose_program, "previewTileCount"),
            };
            gl.uniform_1_i32(
                gl.get_uniform_location(pose_program, "previewTileAddresses")
                    .as_ref(),
                4,
            );
            gl.uniform_1_i32(
                gl.get_uniform_location(pose_program, "previewPoseWidth")
                    .as_ref(),
                TILE_POSE_WIDTH as i32,
            );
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
                tile_poses,
                tile_count: 0,
                textures: textures.try_into().unwrap(),
                atlas_layout: None,
                shader_directory,
                shader_cache: cache.to_path_buf(),
                post_process: None,
                board_state_dirty: true,
                pbo: PboReadback::default(),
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
        self.discard_stream_pending();
        self.board_state_dirty = true;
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
        self.discard_stream_pending();
        self.board_state_dirty = true;
        let layout = AtlasLayout {
            size: atlas.size,
            limits: atlas.limits,
            effects: atlas.effects,
            menu: atlas.menu,
        };
        let gl = &self.gl;
        let [width, height] = layout.size;
        let tile_count = atlas.tile_addresses.len();
        let rows = tile_count.div_ceil(TILE_POSE_WIDTH).max(1);
        let mut address_bytes: Vec<u8> = atlas.tile_addresses[..tile_count]
            .iter()
            .flat_map(|address| address.to_ne_bytes())
            .collect();
        address_bytes.resize(rows * TILE_POSE_WIDTH * size_of::<u32>(), 0);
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
            gl.active_texture(glow::TEXTURE4);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.tile_poses.addresses));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R32UI as i32,
                TILE_POSE_WIDTH as i32,
                rows as i32,
                0,
                glow::RED_INTEGER,
                glow::UNSIGNED_INT,
                PixelUnpackData::Slice(Some(&address_bytes)),
            );
            self.default_program.apply_atlas(gl, layout);
            self.tile_poses.bindings.apply_atlas(gl, layout);
            if let Some(custom) = &self.custom_program {
                custom.apply_atlas(gl, layout);
            }
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("上传轨道图集失败 · OpenGL {error:#x}"));
            }
        }
        self.atlas_layout = Some(layout);
        self.tile_count = tile_count;
        Ok(())
    }

    pub fn frame_size(&self, requested: [u32; 2]) -> [u32; 2] {
        let scale = self.max_size / 3;
        [
            requested[0].clamp(1, scale * 3),
            requested[1].clamp(1, scale * 2),
        ]
    }

    pub fn discard_stream_pending(&mut self) {
        if let Some(pending) = self.pbo.pending.take()
            && let Some(sync) = pending.sync
        {
            unsafe {
                self.gl.delete_sync(sync);
            }
        }
        unsafe {
            self.gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        }
    }

    pub fn has_stream_pending(&self) -> bool {
        self.pbo.pending.is_some()
    }

    fn draw_board_to_target(
        &mut self,
        size: [u32; 2],
        time: f64,
        song_time: f32,
        words: [[f32; 4]; 4],
        effects: &FrameEffects,
    ) -> Result<(), String> {
        let gl = &self.gl;
        if !effects.is_empty() && self.post_process.is_none() {
            self.post_process = Some(PostProcess::new(
                gl,
                &self.shader_directory,
                &self.shader_cache,
            )?);
            self.board_state_dirty = true;
        }
        let resized = self.color.attach(gl, size, self.board_state_dirty)?;
        let need_bind = self.board_state_dirty || resized;
        let active = self.active_program();
        unsafe {
            if need_bind {
                // 后处理或上传图集后会改写程序或纹理槽，回到棋盘前重新绑定它的程序与图集。
                gl.use_program(Some(active.program));
                for (slot, texture) in self.textures.into_iter().enumerate() {
                    gl.active_texture(glow::TEXTURE0 + slot as u32);
                    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                }
            }
            gl.uniform_1_f32(active.clock.as_ref(), time.rem_euclid(210.0) as f32);
            gl.uniform_1_f32(active.custom_bg_time.as_ref(), song_time);
            for (location, word) in active.uniforms.iter().zip(words) {
                gl.uniform_4_f32_slice(location.as_ref(), &word);
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        self.board_state_dirty = false;
        if !effects.is_empty()
            && let Some(post_process) = &mut self.post_process
        {
            post_process.render(gl, &mut self.color, size, effects)?;
            self.board_state_dirty = true;
        }
        Ok(())
    }

    fn read_pbo_slot(
        &self,
        pending: PendingReadback,
        started: Instant,
    ) -> Result<(u64, FrameOutput), String> {
        let gl = &self.gl;
        let buffers = self
            .pbo
            .buffers
            .ok_or_else(|| "PBO 读回缓冲尚未初始化".to_owned())?;
        let buffer = buffers[pending.pbo_index];
        let [width, height] = pending.size;
        let byte_len = width as usize * height as usize * 4;
        let pose_bytes = if pending.tile_count > 0 {
            (pending.tile_count + 1) * TILE_POSE_BYTES
        } else {
            0
        };
        let byte_len_i32 =
            i32::try_from(byte_len + pose_bytes).map_err(|_| "预览帧像素尺寸过大".to_owned())?;
        unsafe {
            if let Some(sync) = pending.sync {
                let wait = gl.client_wait_sync(sync, glow::SYNC_FLUSH_COMMANDS_BIT, 1_000_000_000);
                gl.delete_sync(sync);
                if wait == glow::WAIT_FAILED {
                    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
                    return Err("等待 GPU 预览帧同步失败".to_owned());
                }
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buffer));
            let ptr = gl.map_buffer_range(
                glow::PIXEL_PACK_BUFFER,
                0,
                byte_len_i32,
                glow::MAP_READ_BIT,
            );
            if ptr.is_null() {
                gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
                return Err("映射 PBO 预览帧像素失败".to_owned());
            }
            let mut pixels = allocate_uninit_rgba_buffer(byte_len);
            std::ptr::copy_nonoverlapping(ptr, pixels.as_mut_ptr(), byte_len);
            let mut camera = pending.camera;
            let mut tiles = Vec::with_capacity(pending.tile_count);
            if pose_bytes > 0 {
                let poses = std::slice::from_raw_parts(
                    ptr.add(byte_len).cast::<f32>(),
                    pose_bytes / size_of::<f32>(),
                );
                let mut records = poses.chunks_exact(8);
                let view = records.next().unwrap();
                camera = ViewCamera {
                    focus: [view[0], view[1]],
                    rotation: view[2],
                    zoom: view[3],
                    origin: [view[4], view[5]],
                    grid_scale: [view[6], view[7]],
                };
                tiles.extend(records.map(|pose| TilePose {
                    center: [pose[0], pose[1]],
                    scale: [pose[2], pose[3]],
                    angle: pose[4],
                    opacity: pose[5],
                    geometry: pose[6] as u32,
                    half_width: pose[7],
                }));
            }
            gl.unmap_buffer(glow::PIXEL_PACK_BUFFER);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            let frame = Frame::new(RgbaImage::from_raw(width, height, pixels).unwrap());
            Ok((
                pending.generation,
                FrameOutput {
                    image: Arc::new(RenderImage::new([frame])),
                    camera,
                    tiles: tiles.into(),
                    countdown: pending.countdown,
                    render_time: started.elapsed(),
                },
            ))
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn submit_stream_frame(
        &mut self,
        generation: u64,
        size: [u32; 2],
        time: f64,
        song_time: f32,
        words: [[f32; 4]; 4],
        effects: &FrameEffects,
        camera: ViewCamera,
        sample_tiles: bool,
        countdown: (u64, u8),
        started: Instant,
    ) -> Result<Option<(u64, FrameOutput)>, String> {
        let tile_count = if sample_tiles { self.tile_count } else { 0 };
        if self.pbo.pending.as_ref().is_some_and(|pending| {
            pending.generation != generation
                || pending.size != size
                || pending.tile_count != tile_count
        }) {
            self.discard_stream_pending();
        }
        self.draw_board_to_target(size, time, song_time, words, effects)?;
        let [width, height] = size;
        let image_bytes = width as usize * height as usize * 4;
        let pose_rows = tile_pose_rows(tile_count);
        let buffers = self.pbo.ensure_buffers(
            &self.gl,
            image_bytes + pose_rows * TILE_POSE_WIDTH * 4 * size_of::<f32>(),
        )?;
        let pbo_index = self.pbo.write_index;
        let gl = &self.gl;
        let sync = unsafe {
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buffers[pbo_index]));
            gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                glow::BGRA,
                glow::UNSIGNED_BYTE,
                PixelPackData::BufferOffset(0),
            );
            if pose_rows > 0 {
                self.board_state_dirty = true;
                gl.active_texture(glow::TEXTURE2);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.textures[2]));
                let pass = &mut self.tile_poses;
                if let Err(error) =
                    pass.target
                        .attach(gl, [TILE_POSE_WIDTH as u32, pose_rows as u32], true)
                {
                    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
                    return Err(error);
                }
                gl.use_program(Some(pass.bindings.program));
                gl.uniform_1_i32(pass.count.as_ref(), tile_count as i32);
                for (location, word) in pass.bindings.uniforms.iter().zip(words) {
                    gl.uniform_4_f32_slice(location.as_ref(), &word);
                }
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.read_pixels(
                    0,
                    0,
                    TILE_POSE_WIDTH as i32,
                    pose_rows as i32,
                    glow::RGBA,
                    glow::FLOAT,
                    PixelPackData::BufferOffset(image_bytes as u32),
                );
            }
            let sync = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0).ok();
            gl.flush();
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            #[cfg(debug_assertions)]
            {
                let error = gl.get_error();
                if error != glow::NO_ERROR {
                    if let Some(sync) = sync {
                        gl.delete_sync(sync);
                    }
                    return Err(format!("绘制谱面失败 · OpenGL {error:#x}"));
                }
            }
            sync
        };

        let next = PendingReadback {
            generation,
            pbo_index,
            size,
            camera,
            tile_count,
            countdown,
            started,
            sync,
        };
        let prev = self.pbo.pending.replace(next);
        self.pbo.write_index ^= 1;

        let Some(prev) = prev else {
            return Ok(None);
        };
        self.read_pbo_slot(prev, started).map(Some)
    }

    pub fn flush_stream_pending(&mut self) -> Result<Option<(u64, FrameOutput)>, String> {
        let Some(pending) = self.pbo.pending.take() else {
            return Ok(None);
        };
        let started = pending.started;
        self.read_pbo_slot(pending, started).map(Some)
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
        self.discard_stream_pending();
        self.draw_board_to_target(size, time, song_time, words, effects)?;
        let gl = &self.gl;
        let [width, height] = size;
        let mut pixels = allocate_uninit_rgba_buffer(width as usize * height as usize * 4);
        unsafe {
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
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
        self.pbo.delete(&self.gl);
        if let Some(post_process) = &self.post_process {
            post_process.delete(&self.gl);
        }
        self.color.delete(&self.gl);
        self.tile_poses.target.delete(&self.gl);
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
            self.gl.delete_program(self.tile_poses.bindings.program);
            self.gl.delete_texture(self.tile_poses.addresses);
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
        let python = root.join(".venv/Scripts/python.exe");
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
                        playtest_opening: None,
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

    #[test]
    fn double_pbo_stream_matches_synchronous_render_and_resets_cleanly() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let python = root.join(".venv/Scripts/python.exe");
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
        let mut expected_frames = Vec::new();
        let mut payloads = Vec::new();
        for time in [10.0, 20.0, 30.0] {
            let payload = host
                .frame(
                    FrameRequest {
                        view: FrameView {
                            size,
                            time,
                            camera: None,
                            run: 1,
                            playtest: false,
                            playtest_opening: None,
                            shader_revision: 0,
                        },
                        inputs: Vec::new(),
                    },
                    size,
                )
                .expect("frame payload");
            let expected = gpu
                .render(size, time, payload.song_time, payload.uniforms, &payload.effects)
                .expect("sync render");
            expected_frames.push(expected);
            payloads.push((time, payload));
        }

        // 第 1 帧进入 PBO0，尚未读回
        let (t0, p0) = &payloads[0];
        let r0 = gpu
            .submit_stream_frame(
                1,
                size,
                *t0,
                p0.song_time,
                p0.uniforms,
                &p0.effects,
                p0.camera,
                true,
                (1, 3),
                std::time::Instant::now(),
            )
            .expect("submit frame 0");
        assert!(r0.is_none());
        assert!(gpu.has_stream_pending());

        // 第 2 帧进入 PBO1，读回第 1 帧
        let (t1, p1) = &payloads[1];
        let (gen0, out0) = gpu
            .submit_stream_frame(
                1,
                size,
                *t1,
                p1.song_time,
                p1.uniforms,
                &p1.effects,
                p1.camera,
                true,
                (1, 2),
                std::time::Instant::now(),
            )
            .expect("submit frame 1")
            .expect("should return frame 0");
        assert_eq!(gen0, 1);
        assert_eq!(out0.countdown, (1, 3));
        assert_eq!(out0.image.as_bytes(0), expected_frames[0].as_bytes(0));

        // 第 3 帧进入 PBO0，读回第 2 帧
        let (t2, p2) = &payloads[2];
        let (gen1, out1) = gpu
            .submit_stream_frame(
                1,
                size,
                *t2,
                p2.song_time,
                p2.uniforms,
                &p2.effects,
                p2.camera,
                true,
                (1, 1),
                std::time::Instant::now(),
            )
            .expect("submit frame 2")
            .expect("should return frame 1");
        assert_eq!(gen1, 1);
        assert_eq!(out1.countdown, (1, 2));
        assert_eq!(out1.image.as_bytes(0), expected_frames[1].as_bytes(0));

        // flush 读回第 3 帧
        let (gen2, out2) = gpu
            .flush_stream_pending()
            .expect("flush frame 2")
            .expect("should flush frame 2");
        assert_eq!(gen2, 1);
        assert_eq!(out2.countdown, (1, 1));
        assert_eq!(out2.image.as_bytes(0), expected_frames[2].as_bytes(0));
        assert!(!gpu.has_stream_pending());

        // 挂起状态被 discard 后，同步 render_rgba 仍需完全正常
        let _ = gpu
            .submit_stream_frame(
                2,
                size,
                *t0,
                p0.song_time,
                p0.uniforms,
                &p0.effects,
                p0.camera,
                true,
                (1, 3),
                std::time::Instant::now(),
            )
            .expect("submit pending before render_rgba");
        assert!(gpu.has_stream_pending());
        let rgba = gpu
            .render_rgba(size, *t1, p1.song_time, p1.uniforms, &p1.effects)
            .expect("render_rgba after pending stream");
        assert!(!gpu.has_stream_pending());
        assert_eq!(rgba.dimensions(), (360, 240));
    }

    #[test]
    fn picking_uses_the_visible_tile_pose_from_each_streamed_frame() {
        use gpui::{Bounds, point, px, size};
        use serde_json::json;

        use crate::{
            board::{pick_in_rect, pick_view, project_view},
            chart::Chart,
        };

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let python = root.join(".venv/Scripts/python.exe");
        if !python.is_file() {
            return;
        }
        let cache = tempdir().unwrap();
        let mut host = ChartHost::new(&root, &python).unwrap();
        let mut gpu = Gpu::new(&root, cache.path()).unwrap();
        let source = json!({
            "angle_data": vec![0; 276],
            "settings": {"bpm": 120, "song_filename": "preview.ogg"},
            "actions": [
                {"floor": 272, "event_type": "PositionTrack", "position_offset": [0, 1],
                 "just_this_tile": true, "stick_to_floors": false},
                {"floor": 273, "event_type": "PositionTrack", "opacity": 0, "just_this_tile": true},
                {"floor": 271, "event_type": "MoveTrack", "start_tile": [272, "Start"],
                 "end_tile": [272, "Start"], "position_offset": [2, 2], "rotation_offset": 90,
                 "scale": [180, 50], "duration": 1},
                {"floor": 276, "event_type": "MoveTrack", "position_offset": [0, 1], "duration": 0},
                {"floor": 0, "event_type": "SetFilter", "filter": "Aberration", "intensity": 100}
            ]
        });
        let (atlas, rgb) = host
            .compile(source.clone(), "selection-test".into())
            .unwrap();
        gpu.upload(&atlas, &rgb).unwrap();
        let chart = Chart::from_source(source, None, atlas.geometry);
        let terminal = chart.steps.len();
        let (end_center, end_time) = chart.tile_location(terminal);
        let dimensions = [360, 240];
        let mut submit = |time| {
            let frame = host
                .frame(
                    FrameRequest {
                        view: FrameView {
                            size: dimensions,
                            time,
                            camera: Some(([273.0, 1.5], 28.0, 1.5)),
                            run: 1,
                            playtest: false,
                            playtest_opening: None,
                            shader_revision: 0,
                        },
                        inputs: Vec::new(),
                    },
                    dimensions,
                )
                .unwrap();
            gpu.submit_stream_frame(
                1,
                dimensions,
                time,
                frame.song_time,
                frame.uniforms,
                &frame.effects,
                frame.camera,
                true,
                (1, 0),
                std::time::Instant::now(),
            )
            .unwrap()
        };
        assert!(submit(135.0).is_none());
        let (_, before) = submit(136.25).unwrap();
        let (_, after) = submit(end_time + 0.05).unwrap();
        let (_, finished) = gpu.flush_stream_pending().unwrap().unwrap();
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(360.0), px(240.0)));
        assert_eq!(before.tiles[272].center, [272.0, -1.0]);
        assert_eq!(after.tiles[272].center, [274.0, -3.0]);
        let old = project_view(after.camera, before.tiles[272].center, bounds);
        assert_eq!(
            pick_view(before.camera, &before.tiles, bounds, old),
            Some(272)
        );
        assert_eq!(pick_view(after.camera, &after.tiles, bounds, old), None);
        let hidden = project_view(after.camera, after.tiles[273].center, bounds);
        assert_eq!(pick_view(after.camera, &after.tiles, bounds, hidden), None);
        let long_edge = project_view(after.camera, [274.0, -3.75], bounds);
        assert_eq!(
            pick_view(after.camera, &after.tiles, bounds, long_edge),
            Some(272)
        );
        let center = project_view(after.camera, after.tiles[272].center, bounds);
        let selection = Bounds::new(center - point(px(5.0), px(5.0)), size(px(10.0), px(10.0)));
        assert_eq!(
            pick_in_rect(&after.tiles, bounds, after.camera, selection),
            vec![272]
        );
        assert_eq!(after.tiles[terminal].center, end_center);
        assert_eq!(
            finished.tiles[terminal].center,
            [end_center[0], end_center[1] - 1.0]
        );
        let visible_end = project_view(finished.camera, finished.tiles[terminal].center, bounds);
        assert_eq!(
            pick_view(finished.camera, &finished.tiles, bounds, visible_end),
            Some(terminal)
        );
    }
}
