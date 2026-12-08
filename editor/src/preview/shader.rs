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
const PREAMBLE: &str = "#version 330 core\n#define highp\n#define mediump\n#define lowp\n";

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

fn expand(directory: &Path, filename: &str, stack: &mut Vec<String>) -> Result<String, String> {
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
                _ => source.push_str(&expand(directory, include, stack)?),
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
    let vertex = format!(
        "{PREAMBLE}#define varying out\n{}",
        expand(directory, "adrb_screen.vertex", &mut Vec::new())?
    );
    let fragment = format!(
        "{PREAMBLE}#define varying in\n{}",
        expand(directory, "adrb_screen.fragment", &mut Vec::new())?
    );
    link(
        gl,
        cache,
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
    let fragment = format!("{PREAMBLE}{define}{}", expand(directory, filename, &mut Vec::new())?);
    link(gl, cache, ("全屏三角形", &vertex), (filename, &fragment))
}

fn link(
    gl: &glow::Context,
    cache: &Path,
    (vertex_name, vertex): (&str, &str),
    (fragment_name, fragment): (&str, &str),
) -> Result<NativeProgram, String> {
    unsafe {
        let version = gl.version();
        let binary_supported = ((version.major, version.minor) >= (4, 1)
            || gl
                .supported_extensions()
                .contains("GL_ARB_get_program_binary"))
            && gl.get_parameter_i32(glow::NUM_PROGRAM_BINARY_FORMATS) > 0;
        let cache_file = if binary_supported {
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
                    return Err(format!("{name} · {error}"));
                }
            }
            if binary_supported {
                gl.program_binary_retrievable_hint(program, true);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            Ok(())
        })();
        if let Err(error) = linked {
            gl.delete_program(program);
            return Err(error);
        }
        if let Some(path) = cache_file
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
