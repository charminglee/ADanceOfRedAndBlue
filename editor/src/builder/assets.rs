use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::py_literal::format_py_float;

pub const COVER_TEXTURES_REL: &str = "textures/particle/adrb/song_cover";
pub const COVER_PARTICLES_REL: &str = "particles/adrb/song_cover";
pub const SELECT_PARTICLE_REL: &str = "particles/adrb/song_select.particle.json";
pub const GLSL_REL: &str = "shaders/glsl";
pub const BACKGROUND_DISPATCH_REL: &str = "shaders/glsl/adrb_backgrounds.h";
pub const SONG_COVER_EFFECT_PREFIX: &str = "nuoyan:adrb_ui_song_cover_";

/// 为每首曲目生成使用同名 PNG 的独立粒子定义（对应 `build_charts.py::build_song_cover_particles`）。
pub fn build_song_cover_particles(
    names: &BTreeMap<String, String>,
    rp_root: &Path,
    resource_stage: &Path,
) -> Result<Vec<PathBuf>, String> {
    let template_path = rp_root.join(SELECT_PARTICLE_REL);
    let template = fs::read_to_string(&template_path)
        .map_err(|e| format!("读取选曲粒子模板失败（{}）：{e}", template_path.display()))?;
    let parsed: Value = serde_json::from_str(&template)
        .map_err(|e| format!("解析选曲粒子模板 JSON 失败：{e}"))?;
    let description = parsed
        .get("particle_effect")
        .and_then(|v| v.get("description"))
        .ok_or("选曲粒子模板缺少 particle_effect.description")?;
    let template_id_str = description
        .get("identifier")
        .and_then(Value::as_str)
        .ok_or("选曲粒子模板缺少 identifier")?;
    let template_tex_str = description
        .get("basic_render_parameters")
        .and_then(|v| v.get("texture"))
        .and_then(Value::as_str)
        .ok_or("选曲粒子模板缺少 texture")?;

    let template_id = serde_json::to_string(template_id_str).map_err(|e| e.to_string())?;
    let template_texture = serde_json::to_string(template_tex_str).map_err(|e| e.to_string())?;

    let out_dir = resource_stage.join(COVER_PARTICLES_REL);
    fs::create_dir_all(&out_dir).map_err(|e| format!("创建封面粒子目录失败：{e}"))?;

    let mut outputs = Vec::with_capacity(names.len());
    for (chart_path, name) in names {
        let chart_id = chart_path.rsplit('.').next().unwrap_or(chart_path.as_str());
        let cover_rel = PathBuf::from(COVER_TEXTURES_REL).join(format!("{name}.png"));
        let staged_cover = resource_stage.join(&cover_rel);
        let repo_cover = rp_root.join(&cover_rel);
        if !staged_cover.is_file() && !repo_cover.is_file() {
            return Err(format!("找不到曲目封面 PNG：{}", repo_cover.display()));
        }

        let texture = format!("{COVER_TEXTURES_REL}/{name}");
        let identifier = format!("{SONG_COVER_EFFECT_PREFIX}{chart_id}");
        let quoted_id = serde_json::to_string(&identifier).map_err(|e| e.to_string())?;
        let quoted_tex = serde_json::to_string(&texture).map_err(|e| e.to_string())?;

        let contents = template
            .replacen(&template_id, &quoted_id, 1)
            .replacen(&template_texture, &quoted_tex, 1);
        let rel = PathBuf::from(COVER_PARTICLES_REL).join(format!("{chart_id}.particle.json"));
        fs::write(resource_stage.join(&rel), contents)
            .map_err(|e| format!("写入封面粒子定义失败（{}）：{e}", rel.display()))?;
        outputs.push(rel);
    }
    Ok(outputs)
}

pub fn is_valid_shader_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// 校验已登记的逐曲着色器，按轨道编号生成背景分发（对应 `build_charts.py::build_backgrounds`）。
pub fn build_backgrounds(
    charts: &BTreeMap<String, crate::builder::model::Chart>,
    track_numbers: &BTreeMap<String, usize>,
    background_time_steps: i64,
    rp_root: &Path,
    resource_stage: &Path,
) -> Result<PathBuf, String> {
    let mut includes: Vec<(String, String)> = Vec::new();
    let mut seen_names = BTreeMap::<String, ()>::new();
    let mut cases = Vec::new();

    for (path, chart) in charts {
        let Some((name, duration)) = &chart.background else {
            continue;
        };
        let Some(&track_number) = track_numbers.get(path) else {
            return Err(format!("背景引用了未登记的曲目谱面：{path}"));
        };
        if !is_valid_shader_name(name) || !duration.is_finite() || *duration <= 0.0 {
            return Err(format!("背景名称或原曲时长无效：{path}"));
        }
        if !seen_names.contains_key(name) {
            seen_names.insert(name.clone(), ());
            let source = format!("adrb_bg_{name}.h");
            let staged_shader = resource_stage.join(GLSL_REL).join(&source);
            let repo_shader = rp_root.join(GLSL_REL).join(&source);
            if !staged_shader.is_file() && !repo_shader.is_file() {
                return Err(format!("缺少逐曲背景着色器文件：{}", repo_shader.display()));
            }
            includes.push((name.clone(), format!("#include \"{source}\"")));
        }
        cases.push(format!(
            "    if (chart == {track_number}.0) return drawBackground_{name}(uv, world, tick * ({} / {background_time_steps}.0));",
            format_py_float(*duration)
        ));
    }

    let mut out = String::from("// Generated by tools/build_charts.py.\n");
    for (_, inc) in &includes {
        let _ = writeln!(out, "{inc}");
    }
    out.push('\n');
    out.push_str(
        "vec3 drawSongBackground(vec3 color, float chart, highp float tick, vec2 uv, highp vec2 world) {\n",
    );
    for case in &cases {
        let _ = writeln!(out, "{case}");
    }
    out.push_str("    return color;\n}\n");

    let rel = PathBuf::from(BACKGROUND_DISPATCH_REL);
    let target = resource_stage.join(&rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建背景分发目录失败：{e}"))?;
    }
    fs::write(&target, out).map_err(|e| format!("写入背景分发头文件失败：{e}"))?;
    Ok(rel)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, path::Path};

    use tempfile::tempdir;

    use super::{BACKGROUND_DISPATCH_REL, build_backgrounds, build_song_cover_particles};
    use crate::builder::{
        model::{BACKGROUND_TIME_STEPS, Chart},
        py_literal::{extract_top_level_assignment, parse_worlds_py, py_value_to_json},
        tracks::collect_track_paths,
    };

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("editor parent is repo")
    }

    #[test]
    fn matches_golden_backgrounds_and_cover_particles() {
        let root = repo_root();
        let rp = root.join("src/rp");
        let worlds_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/common/worlds.py")).unwrap();
        let (_, worlds) = parse_worlds_py(&worlds_src).unwrap();

        let mut names = BTreeMap::new();
        for world in &worlds {
            for (title, path) in &world.charts {
                names.entry(path.clone()).or_insert_with(|| title.clone());
            }
        }
        let track_paths = collect_track_paths(&worlds);
        let track_numbers: BTreeMap<String, usize> = track_paths
            .iter()
            .enumerate()
            .map(|(i, p)| (p.clone(), i + 1))
            .collect();

        let mut charts = BTreeMap::new();
        for path in &track_paths {
            let stem = path.rsplit('.').next().unwrap();
            let chart_src = fs::read_to_string(
                root.join("src/bp/adrb_scripts/lib/charts")
                    .join(format!("{stem}.py")),
            )
            .unwrap();
            let val = extract_top_level_assignment(&chart_src, "CHART").unwrap();
            let chart = Chart::compile(path, &py_value_to_json(&val)).unwrap();
            charts.insert(path.clone(), chart);
        }

        let stage = tempdir().unwrap();
        let particles = build_song_cover_particles(&names, &rp, stage.path()).unwrap();
        assert_eq!(particles.len(), names.len());
        for rel in particles {
            let expected = fs::read_to_string(rp.join(&rel)).unwrap();
            let actual = fs::read_to_string(stage.path().join(&rel)).unwrap();
            assert_eq!(actual, expected);
        }

        build_backgrounds(&charts, &track_numbers, BACKGROUND_TIME_STEPS, &rp, stage.path())
            .unwrap();
        let expected_bg = fs::read_to_string(rp.join(BACKGROUND_DISPATCH_REL))
            .unwrap()
            .replace("\r\n", "\n");
        let actual_bg = fs::read_to_string(stage.path().join(BACKGROUND_DISPATCH_REL))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(actual_bg, expected_bg);
    }
}
