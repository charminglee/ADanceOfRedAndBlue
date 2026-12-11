use std::{fs, io::Write, path::Path};

use glow::{HasContext, NativeProgram};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

pub const LIMITS: [&str; 4] = [
    "TRACK_BUCKET_PROBES",
    "TRACK_CELL_TILES",
    "TRACK_CHANNEL_TWEENS",
    "TRACK_EFFECT_TWEENS",
];
pub const OFFSETS: [&str; 2] = ["TRACK_EFFECT_INDEX", "MENU_MAP_OFFSET"];
pub const CUSTOM_BG_TIME_UNIFORM: &str = "ADRB_CUSTOM_BG_TIME";
const PREAMBLE: &str = "#version 330 core\n#define highp\n#define mediump\n#define lowp\n";
const EMPTY_BACKGROUND: &str = "\
vec3 drawSongBackground(vec3 color, float chart, highp float tick, vec2 uv, highp vec2 world) {
    return color;
}
";

// Desktop bindings for the engine headers included by the untouched mod shaders.
const ENTITY_VERTEX: &str = "
#define POS4 vec4
out vec2 uv;
vec2 adrbTexCoord;
#define TEXCOORD_0 adrbTexCoord
const mat4 WORLDVIEWPROJ = mat4(1.0);
void getEntitySpacePositionAndNormal(out vec4 position, out vec4 normal) {
    adrbTexCoord = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    position = vec4(adrbTexCoord * 2.0 - 1.0, 0.0, 1.0);
    normal = vec4(0.0, 0.0, 1.0, 0.0);
}
void calculateOverlayColor() {}
void calculateGlint() {}
void entityCommonVert() {}
vec4 getLightColor(vec4 position, vec4 normal) { return vec4(1.0); }
void applyUVAnim(inout vec2 uv) {}
void calculateSpecificProcess(inout vec4 position, inout vec4 normal) {}
vec4 getFogColor(vec4 position) { return vec4(0.0); }
";
const FRAGMENT_BINDINGS: &str = "
#define LAYOUT_BINDING(index)
#define texture2D texture
#define gl_FragColor adrbColor
in vec2 uv;
out vec4 adrbColor;
";
const ENTITY_FRAGMENT: &str = "\
uniform float TIME;
void applyFog(inout vec4 color, vec4 fog) {}
";
const FULLSCREEN_VERTEX: &str = "
out vec2 uv;
void main() {
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(uv * 2.0 - 1.0, 0.0, 1.0);
}
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackgroundEntry {
    DrawBackground(String),
    DrawSongBackground,
}

impl BackgroundEntry {
    pub fn display_name(&self) -> &str {
        match self {
            Self::DrawBackground(name) => name,
            Self::DrawSongBackground => "drawSongBackground",
        }
    }
}

pub fn find_background_entry(source: &str) -> Option<BackgroundEntry> {
    let cleaned = strip_glsl_comments(source);
    let tokens = tokenize_signatures(&cleaned);
    let mut last_draw_bg: Option<String> = None;
    let mut has_song_bg = false;

    let mut i = 0;
    while i < tokens.len() {
        let mut idx = i;
        if matches!(tokens[idx].as_str(), "highp" | "mediump" | "lowp") {
            idx += 1;
        }
        if idx + 2 < tokens.len()
            && tokens[idx] == "vec3"
            && is_identifier(&tokens[idx + 1])
            && tokens[idx + 2] == "("
        {
            let name = &tokens[idx + 1];
            let is_draw_bg = name == "drawBackground" || name.starts_with("drawBackground_");
            let is_song_bg = name == "drawSongBackground";
            if is_draw_bg || is_song_bg {
                let mut depth = 0i32;
                let mut j = idx + 2;
                while j < tokens.len() {
                    if tokens[j] == "(" {
                        depth += 1;
                    } else if tokens[j] == ")" {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    j += 1;
                }
                if j + 1 < tokens.len() && tokens[j + 1] == "{" {
                    if is_draw_bg {
                        last_draw_bg = Some(name.clone());
                    } else {
                        has_song_bg = true;
                    }
                    i = j + 2;
                    continue;
                }
            }
        }
        i += 1;
    }

    last_draw_bg
        .map(BackgroundEntry::DrawBackground)
        .or_else(|| has_song_bg.then_some(BackgroundEntry::DrawSongBackground))
}

pub fn extract_error_line(error: &str, max_line: usize) -> Option<usize> {
    if max_line == 0 {
        return None;
    }
    let bytes = error.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start_first = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b':' || bytes[i] == b'(') {
                let sep = bytes[i];
                let num_start = i + 1;
                let mut num_end = num_start;
                while num_end < bytes.len() && bytes[num_end].is_ascii_digit() {
                    num_end += 1;
                }
                if num_end > num_start {
                    let valid_suffix = if sep == b'(' {
                        num_end < bytes.len() && bytes[num_end] == b')'
                    } else {
                        true
                    };
                    let valid_prefix = start_first == 0 || !bytes[start_first - 1].is_ascii_alphanumeric();
                    if valid_suffix
                        && valid_prefix
                        && let Ok(line) = error[num_start..num_end].parse::<usize>()
                        && (1..=max_line).contains(&line)
                    {
                        return Some(line);
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn strip_glsl_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '/' {
            match chars.peek().copied() {
                Some('/') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\n' {
                            out.push('\n');
                            break;
                        }
                    }
                }
                Some('*') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\n' {
                            out.push('\n');
                        } else if c == '*' && chars.peek() == Some(&'/') {
                            chars.next();
                            out.push(' ');
                            break;
                        }
                    }
                }
                _ => out.push(ch),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn tokenize_signatures(source: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = source.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let mut ident = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_alphanumeric() || c == '_' {
                    ident.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            tokens.push(ident);
        } else if matches!(ch, '(' | ')' | '{' | '}' | ';') {
            tokens.push(ch.to_string());
            chars.next();
        } else {
            chars.next();
        }
    }
    tokens
}

fn is_identifier(token: &str) -> bool {
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn build_custom_background(
    directory: &Path,
    custom_source: &str,
    stack: &mut Vec<String>,
) -> Result<(String, String), String> {
    let normalized = custom_source.replace("\r\n", "\n").replace('\r', "\n");
    let entry = find_background_entry(&normalized).ok_or_else(|| {
        "未找到背景入口函数：请定义 vec3 drawBackground_<名称>(vec2 uv, highp vec2 world, highp float songTime)".to_owned()
    })?;
    let mut expanded = String::with_capacity(normalized.len() + 256);
    expanded.push_str(&format!("uniform highp float {CUSTOM_BG_TIME_UNIFORM};\n#line 1\n"));
    for (index, line) in normalized.lines().enumerate() {
        if let Some(include) = line.trim_start().strip_prefix("#include ") {
            let include = include.trim().trim_matches('"');
            expanded.push_str(&expand(directory, include, stack, None)?);
            expanded.push_str(&format!("#line {}\n", index + 2));
        } else {
            expanded.push_str(line);
            expanded.push('\n');
        }
    }
    expanded.push_str("#line 100000\n");
    match &entry {
        BackgroundEntry::DrawBackground(name) => {
            expanded.push_str(&format!(
                "vec3 drawSongBackground(vec3 color, float chart, highp float tick, vec2 uv, highp vec2 world) {{\n    return {name}(uv, world, {CUSTOM_BG_TIME_UNIFORM});\n}}\n"
            ));
        }
        BackgroundEntry::DrawSongBackground => {}
    }
    Ok((expanded, entry.display_name().to_owned()))
}

fn expand(
    directory: &Path,
    filename: &str,
    stack: &mut Vec<String>,
    custom_background: Option<&str>,
) -> Result<String, String> {
    if stack.iter().any(|entry| entry == filename) {
        return Err(format!("着色器重复包含 {filename}"));
    }
    let path = directory.join(filename);
    let contents =
        fs::read_to_string(&path).map_err(|error| format!("{} · {error}", path.display()))?;
    stack.push(filename.to_owned());
    let mut source = String::new();
    for line in contents.lines() {
        if let Some(include) = line.trim_start().strip_prefix("#include ") {
            let include = include.trim().trim_matches('"');
            match include {
                "entityVertexUtil.h" => source.push_str(ENTITY_VERTEX),
                "entityFragmentUtil.h" => {
                    source.push_str(FRAGMENT_BINDINGS);
                    source.push_str(ENTITY_FRAGMENT);
                }
                "fragmentVersionCentroidUV.h" => source.push_str(FRAGMENT_BINDINGS),
                "adrb_backgrounds.h" if custom_background.is_some() => {
                    source.push_str(custom_background.unwrap());
                }
                _ => source.push_str(&expand(directory, include, stack, custom_background)?),
            }
        } else if filename == "adrb_track_layout.h"
            && let Some((declaration, _)) = line
                .trim_start()
                .strip_prefix("const ")
                .and_then(|line| line.split_once(" = "))
            && declaration.split_whitespace().last().is_some_and(|name| {
                name == "TRACK_ATLAS_SIZE" || LIMITS.contains(&name) || OFFSETS.contains(&name)
            })
        {
            // The builder emits the layout for the active atlas. Changing charts updates data at runtime.
            source.push_str("uniform ");
            source.push_str(declaration);
            source.push_str(";\n");
        } else {
            source.push_str(line);
            source.push('\n');
        }
    }
    stack.pop();
    Ok(source)
}

pub fn program(
    gl: &glow::Context,
    directory: &Path,
    cache: &Path,
) -> Result<NativeProgram, String> {
    program_with_background(gl, directory, cache, None).map(|(program, _)| program)
}

pub fn program_with_background(
    gl: &glow::Context,
    directory: &Path,
    cache: &Path,
    custom_background: Option<&str>,
) -> Result<(NativeProgram, Option<String>), String> {
    let custom = custom_background.filter(|source| !source.trim().is_empty());
    let (injected, entry_name) = match custom {
        Some(source) => {
            let (expanded, entry) = build_custom_background(directory, source, &mut Vec::new())?;
            (expanded, Some(entry))
        }
        None => (EMPTY_BACKGROUND.to_owned(), None),
    };
    let vertex = format!(
        "{PREAMBLE}#define varying out\n{}",
        expand(directory, "adrb_screen.vertex", &mut Vec::new(), None)?
    );
    let fragment = format!(
        "{PREAMBLE}#define varying in\n{}",
        expand(
            directory,
            "adrb_screen.fragment",
            &mut Vec::new(),
            Some(&injected),
        )?
    );
    let cache_dir = custom.is_none().then_some(cache);
    let program = link(
        gl,
        cache_dir,
        ("adrb_screen.vertex", &vertex),
        ("adrb_screen.fragment", &fragment),
    )?;
    Ok((program, entry_name))
}

#[cfg(test)]
pub fn builtin_mod_program(
    gl: &glow::Context,
    directory: &Path,
    cache: &Path,
) -> Result<NativeProgram, String> {
    let vertex = format!(
        "{PREAMBLE}#define varying out\n{}",
        expand(directory, "adrb_screen.vertex", &mut Vec::new(), None)?
    );
    let fragment = format!(
        "{PREAMBLE}#define varying in\n{}",
        expand(directory, "adrb_screen.fragment", &mut Vec::new(), None)?
    );
    link(
        gl,
        Some(cache),
        ("adrb_screen.vertex", &vertex),
        ("adrb_screen.fragment", &fragment),
    )
}

pub fn post_program(
    gl: &glow::Context,
    directory: &Path,
    cache: &Path,
    filename: &str,
    define: &str,
) -> Result<NativeProgram, String> {
    let vertex = format!("{PREAMBLE}{FULLSCREEN_VERTEX}");
    let fragment = format!(
        "{PREAMBLE}{define}{}",
        expand(directory, filename, &mut Vec::new(), None)?
    );
    link(gl, Some(cache), ("全屏三角形", &vertex), (filename, &fragment))
}

pub fn tile_pose_program(
    gl: &glow::Context,
    directory: &Path,
    cache: &Path,
) -> Result<NativeProgram, String> {
    let vertex = format!(
        "{PREAMBLE}#define varying out\n{}",
        expand(directory, "adrb_screen.vertex", &mut Vec::new(), None)?
    );
    let board = expand(
        directory,
        "adrb_screen.fragment",
        &mut Vec::new(),
        Some(EMPTY_BACKGROUND),
    )?;
    let fragment =
        format!("{PREAMBLE}#define varying in\n#define main drawScreen\n{board}\n{TILE_POSES}");
    link(
        gl,
        Some(cache),
        ("adrb_screen.vertex", &vertex),
        ("tile_poses.fragment", &fragment),
    )
}

const TILE_POSES: &str = r#"
#undef main
uniform usampler2D previewTileAddresses;
uniform int previewTileCount;
uniform int previewPoseWidth;

void main() {
    int pixel = int(gl_FragCoord.x) + int(gl_FragCoord.y) * previewPoseWidth;
    int floorIndex = pixel / 2 - 1;
    gl_FragColor = vec4(0.0);
    if (floorIndex >= previewTileCount || EXTRA_ACTOR_UNIFORM1.x >= 0.0) return;

    vec3 screen = decodeRenderWord(EXTRA_ACTOR_UNIFORM1.x);
    float mode = mod(screen.z, 8.0);
    if (mode < 3.0 || mode >= 6.0) return;
    vec4 scene = EXTRA_ACTOR_UNIFORM2;
    vec4 track = EXTRA_ACTOR_UNIFORM3;
    vec4 orbit = EXTRA_ACTOR_UNIFORM4;
    float packedCamera = EXTRA_ACTOR_UNIFORM1.z;
    vec3 camera = decodeRenderWord(packedCamera);
    vec4 labels;
    float lastLabel, backgroundTick;
    decodeBoardFields(packedCamera, camera, scene, track, orbit, labels, lastLabel, backgroundTick);
    BoardView view = decodeBoardView(camera, orbit.zw, TRACK_WORLD_REFERENCE_SIZE);

    // 前两个像素保存本帧 GLSL 实际使用的镜头，其后每块砖使用两个像素。
    if (floorIndex < 0) {
        vec2 origin = view.origin;
        if (mode == 5.0) origin -= failureShake(failureAge(screen));
        vec2 focus = (track.xy + view.focus) / view.tileSize;
        float rotation = degrees(atan(view.axis.y, view.axis.x));
        gl_FragColor = pixel == 0 ? vec4(focus, rotation, view.zoom) : vec4(origin, BOARD_GRID_SCALE);
        return;
    }
    float chart = mod(track.z, TRACK_CHART_BASE);
    if (view.zoom <= 0.0 || chart < 0.5) return;
    float variant = floor(mod(track.z, TRACK_WORD_BASE) / TRACK_CHART_BASE);
    float tick = floor(track.z / TRACK_WORD_BASE);
    ivec2 addressPixel = ivec2(floorIndex % previewPoseWidth, floorIndex / previewPoseWidth);
    float address = float(texelFetch(previewTileAddresses, addressPixel, 0).r);
    float pose = address + 1.0;
    float channels = trackPoseChannels(address, variant);
    vec2 center = trackCenter(pose, channels, tick);
    vec2 scale = vec2(trackAnimatedPose(pose, channels, 3.0, tick), trackAnimatedPose(pose, channels, 4.0, tick));
    float angle = 0.0;
    float opacity = 1.0;
    float root = TRACK_EFFECT_INDEX > 0.0 ? trackTexel(TRACK_EFFECT_INDEX + chart - 1.0) : 0.0;
    if (root > 0.0) {
        float effect = trackTexel(root + float(floorIndex));
        vec4 tint, flash;
        if (effect > 0.0) applyTrackEffect(effect, tick, center, scale, angle, opacity, tint, flash);
    }
    angle += radians(trackAnimatedPose(pose, channels, 2.0, tick));
    opacity *= clamp(trackAnimatedPose(pose, channels, 5.0, tick), 0.0, 1.0);
    gl_FragColor = pixel % 2 == 0 ? vec4(center.x, -center.y, scale) :
        vec4(angle, opacity, trackTexel(address), TRACK_LONG_HALF_WIDTH);
}
"#;

fn link(
    gl: &glow::Context,
    cache: Option<&Path>,
    (vertex_name, vertex): (&str, &str),
    (fragment_name, fragment): (&str, &str),
) -> Result<NativeProgram, String> {
    unsafe {
        let version = gl.version();
        let binary_supported = cache.is_some()
            && ((version.major, version.minor) >= (4, 1)
                || gl
                    .supported_extensions()
                    .contains("GL_ARB_get_program_binary"))
            && gl.get_parameter_i32(glow::NUM_PROGRAM_BINARY_FORMATS) > 0;
        let cache_file = if let (true, Some(cache)) = (binary_supported, cache) {
            let mut hash = Sha256::new();
            for parameter in [
                glow::VENDOR,
                glow::RENDERER,
                glow::VERSION,
                glow::SHADING_LANGUAGE_VERSION,
            ] {
                hash.update(gl.get_parameter_string(parameter));
                hash.update([0]);
            }
            hash.update(vertex.as_bytes());
            hash.update([0]);
            hash.update(fragment.as_bytes());
            let label = fragment_name.trim_end_matches(".fragment");
            Some(cache.join(format!("{label}-{:x}.bin", hash.finalize())))
        } else {
            None
        };

        let program = gl.create_program()?;
        if let Some(path) = &cache_file
            && let Ok(bytes) = fs::read(path)
            && bytes.len() > 4
        {
            let format = u32::from_le_bytes(bytes[..4].try_into().unwrap());
            gl.program_binary(
                program,
                &glow::ProgramBinary {
                    format,
                    buffer: bytes[4..].to_vec(),
                },
            );
            if gl.get_program_link_status(program) {
                return Ok(program);
            }
            gl.get_error();
        }

        let linked = (|| {
            for (name, kind, source) in [
                (vertex_name, glow::VERTEX_SHADER, vertex),
                (fragment_name, glow::FRAGMENT_SHADER, fragment),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                let compiled = gl.get_shader_compile_status(shader);
                let error = (!compiled).then(|| gl.get_shader_info_log(shader));
                if compiled {
                    gl.attach_shader(program, shader);
                }
                gl.delete_shader(shader);
                if let Some(error) = error {
                    return Err(format!("{name} · {}", error.trim()));
                }
            }
            if binary_supported {
                gl.program_binary_retrievable_hint(program, true);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program).trim().to_owned());
            }
            Ok(())
        })();
        if let Err(error) = linked {
            gl.delete_program(program);
            return Err(error);
        }
        if let (Some(cache), Some(path)) = (cache, cache_file)
            && let Some(binary) = gl.get_program_binary(program)
        {
            let written = (|| -> Result<(), Box<dyn std::error::Error>> {
                fs::create_dir_all(cache)?;
                let mut output = NamedTempFile::new_in(cache)?;
                output.write_all(&binary.format.to_le_bytes())?;
                output.write_all(&binary.buffer)?;
                output.persist(&path)?;
                Ok(())
            })();
            if let Err(error) = written {
                eprintln!("{} · {error}", path.display());
            }
        }
        Ok(program)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{BackgroundEntry, extract_error_line, find_background_entry};

    #[test]
    fn finds_artificial_chariot_background_entry() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../src/rp/shaders/glsl/adrb_bg_artificial_chariot.h");
        let source = std::fs::read_to_string(path).unwrap();
        assert_eq!(
            find_background_entry(&source),
            Some(BackgroundEntry::DrawBackground(
                "drawBackground_artificial_chariot".into()
            ))
        );
    }

    #[test]
    fn parses_multiline_and_commented_background_signatures() {
        let source = r#"
            // vec3 drawBackground_ignored(vec2 uv, highp vec2 world, highp float songTime) { return vec3(0.0); }
            /* vec3 drawBackground_block(vec2 uv, highp vec2 world, highp float songTime) { return vec3(0.0); } */
            vec3 drawBackground_forward(vec2 uv, highp vec2 world, highp float songTime);
            highp vec3 drawBackground_custom(
                vec2 uv,
                highp vec2 world,
                highp float songTime
            ) {
                return vec3(uv, fract(songTime));
            }
        "#;
        assert_eq!(
            find_background_entry(source),
            Some(BackgroundEntry::DrawBackground(
                "drawBackground_custom".into()
            ))
        );
    }

    #[test]
    fn extracts_line_numbers_from_vendor_glsl_errors() {
        assert_eq!(
            extract_error_line("adrb_screen.fragment · 0(42) : error C0000: syntax error", 200),
            Some(42)
        );
        assert_eq!(
            extract_error_line("ERROR: 0:17: 'foo' : undeclared identifier", 200),
            Some(17)
        );
        assert_eq!(
            extract_error_line("adrb_screen.fragment · 0(100002) : error", 200),
            None
        );
    }
}
