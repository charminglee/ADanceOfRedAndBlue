use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::{self, File},
    io::BufWriter,
    path::Path,
};

use image::{
    ColorType, ImageEncoder, ImageReader, Rgba, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use sha2::{Digest, Sha256};
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
    zeno::Format,
};

use super::{
    model::Chart,
    py_literal::{
        PyValue, WorldInfo, extract_top_level_assignment, format_py_float, py_ascii_unicode_literal,
    },
};

pub const FONT_REL_PATH: &str = "assets/font/TerrarumSansBitmap.otf";
pub const TEXTS_REL_PATH: &str = "bp/adrb_scripts/modules/particle/ui/texts.py";
pub const ATLAS_REL_PATH: &str = "rp/textures/entity/adrb/font_atlas.png";
pub const UV_REL_PATH: &str = "bp/adrb_scripts/modules/particle/ui/font_layout.py";
pub const SHADER_REL_PATH: &str = "rp/shaders/glsl/adrb_font_layout.h";

pub const CELL_SIZE: usize = 64;
pub const COLUMNS: usize = 16;
pub const ATLAS_WIDTH: usize = COLUMNS * CELL_SIZE;
pub const ATLAS_HEIGHT: usize = 32 * CELL_SIZE;
pub const FONT_SIZE: usize = CELL_SIZE;
pub const LEFT: i32 = 4;
pub const BASELINE: i32 = 52;

#[derive(Clone, Debug)]
pub struct FontBuildInfo {
    pub total_glyphs: usize,
    pub added_glyphs: usize,
    pub used_cache: bool,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// 近似等价 Python `"{:.6g}".format(value)`，用于提取 BPM 字符集。
fn format_g6(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let s = format!("{value:.6}");
    if let Some((int_part, frac_part)) = s.split_once('.') {
        let trimmed_frac = frac_part.trim_end_matches('0');
        if trimmed_frac.is_empty() {
            int_part.to_owned()
        } else {
            format!("{int_part}.{trimmed_frac}")
        }
    } else {
        s
    }
}

struct UiTexts {
    title: String,
    map_labels: Vec<String>,
    dynamic_glyphs: String,
    judgments: Vec<String>,
    texts: BTreeMap<String, String>,
    calibration_ranks: String,
}

fn load_ui_texts(texts_path: &Path) -> Result<UiTexts, String> {
    let source = fs::read_to_string(texts_path)
        .map_err(|e| format!("读取粒子 UI 文本定义失败（{}）：{e}", texts_path.display()))?;

    let title = extract_top_level_assignment(&source, "TITLE")?
        .as_str()
        .ok_or("texts.py TITLE 必须是字符串")?
        .to_owned();
    let map_labels = extract_top_level_assignment(&source, "MAP_LABELS")?
        .as_seq()
        .ok_or("texts.py MAP_LABELS 必须是序列")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "MAP_LABELS 项必须是字符串".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let dynamic_glyphs = extract_top_level_assignment(&source, "DYNAMIC_GLYPHS")?
        .as_str()
        .ok_or("texts.py DYNAMIC_GLYPHS 必须是字符串")?
        .to_owned();
    let judgments = extract_top_level_assignment(&source, "JUDGMENTS")?
        .as_seq()
        .ok_or("texts.py JUDGMENTS 必须是序列")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "JUDGMENTS 项必须是字符串".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let texts_dict = extract_top_level_assignment(&source, "TEXTS")?
        .as_dict()
        .ok_or("texts.py TEXTS 必须是字典")?
        .to_vec();
    let mut texts = BTreeMap::new();
    for (k, v) in texts_dict {
        let key = k.as_str().ok_or("TEXTS 键必须是字符串")?.to_owned();
        let val = v.as_str().ok_or("TEXTS 值必须是字符串")?.to_owned();
        texts.insert(key, val);
    }
    let calibration_ranks = extract_top_level_assignment(&source, "CALIBRATION_RANKS")?
        .as_str()
        .ok_or("texts.py CALIBRATION_RANKS 必须是字符串")?
        .to_owned();

    Ok(UiTexts {
        title,
        map_labels,
        dynamic_glyphs,
        judgments,
        texts,
        calibration_ranks,
    })
}

fn expected_signature_matches(sig: &PyValue, font_sha: &str) -> bool {
    let Some(items) = sig.as_seq() else {
        return false;
    };
    if items.len() != 6 {
        return false;
    }
    let Some(size_seq) = items[1].as_seq() else {
        return false;
    };
    items[0].as_str() == Some(font_sha)
        && size_seq.len() == 2
        && size_seq[0].as_i64() == Some(ATLAS_WIDTH as i64)
        && size_seq[1].as_i64() == Some(ATLAS_HEIGHT as i64)
        && items[2].as_i64() == Some(FONT_SIZE as i64)
        && items[3].as_i64() == Some(CELL_SIZE as i64)
        && items[4].as_i64() == Some(LEFT as i64)
        && items[5].as_i64() == Some(BASELINE as i64)
}

fn load_cache(
    source_dir: &Path,
    font_sha: &str,
) -> (RgbaImage, BTreeMap<char, (f64, f64, f64)>, bool) {
    let atlas_path = source_dir.join(ATLAS_REL_PATH);
    let uv_path = source_dir.join(UV_REL_PATH);
    if atlas_path.is_file()
        && uv_path.is_file()
        && let Ok(atlas_bytes) = fs::read(&atlas_path)
        && let Ok(uv_src) = fs::read_to_string(&uv_path)
        && let Ok(sig) = extract_top_level_assignment(&uv_src, "FONT_SIGNATURE")
        && expected_signature_matches(&sig, font_sha)
        && let Ok(saved_sha) = extract_top_level_assignment(&uv_src, "ATLAS_SHA256")
        && saved_sha.as_str() == Some(sha256_hex(&atlas_bytes).as_str())
        && let Ok(uv_val) = extract_top_level_assignment(&uv_src, "GLYPH_UVS")
        && let Some(entries) = uv_val.as_dict()
        && let Ok(decoded) = ImageReader::open(&atlas_path).and_then(|r| Ok(r.decode()))
        && let Ok(img) = decoded
    {
        let mut glyphs = BTreeMap::new();
        let mut valid = true;
        for (k, v) in entries {
            let Some(s) = k.as_str() else {
                valid = false;
                break;
            };
            let mut chars = s.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                valid = false;
                break;
            };
            let Some(tuple) = v.as_seq().filter(|t| t.len() == 3) else {
                valid = false;
                break;
            };
            let (Some(u), Some(vv), Some(adv)) =
                (tuple[0].as_f64(), tuple[1].as_f64(), tuple[2].as_f64())
            else {
                valid = false;
                break;
            };
            glyphs.insert(ch, (u, vv, adv));
        }
        if valid {
            return (img.to_rgba8(), glyphs, true);
        }
    }

    let blank = RgbaImage::from_pixel(ATLAS_WIDTH as u32, ATLAS_HEIGHT as u32, Rgba([255, 255, 255, 0]));
    (blank, BTreeMap::new(), false)
}

fn add_glyphs(
    atlas: &mut RgbaImage,
    glyphs: &mut BTreeMap<char, (f64, f64, f64)>,
    requested: &BTreeSet<char>,
    font_bytes: &[u8],
) -> Result<usize, String> {
    let missing: Vec<char> = requested
        .iter()
        .copied()
        .filter(|ch| !glyphs.contains_key(ch))
        .collect();
    if missing.is_empty() {
        return Ok(0);
    }
    let max_slots = COLUMNS * (ATLAS_HEIGHT / CELL_SIZE);
    if glyphs.len() + missing.len() > max_slots {
        return Err("字体图集无法容纳全部字形".into());
    }

    let font = FontRef::from_index(font_bytes, 0).ok_or("解析 TerrarumSansBitmap.otf 失败")?;
    let charmap = font.charmap();
    let metrics = font.glyph_metrics(&[]).scale(FONT_SIZE as f32);
    let mut scale_ctx = ScaleContext::new();
    let mut scaler = scale_ctx
        .builder(font)
        .size(FONT_SIZE as f32)
        .hint(true)
        .build();

    for &ch in &missing {
        let gid = charmap.map(ch);
        if gid == 0 {
            return Err(format!("TerrarumSansBitmap 缺少字形 {ch:?}"));
        }
        let advance = f64::from(metrics.advance_width(gid).round());
        let slot = glyphs.len();
        let cell_x = (slot % COLUMNS) * CELL_SIZE;
        let cell_y = (slot / COLUMNS) * CELL_SIZE;

        if let Some(rendered) = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .render(&mut scaler, gid)
        {
            let w = rendered.placement.width as i32;
            let h = rendered.placement.height as i32;
            if w > 0 && h > 0 {
                let x0 = LEFT + rendered.placement.left;
                let y0 = BASELINE - rendered.placement.top;
                for row in 0..h {
                    for col in 0..w {
                        let alpha = rendered.data[(row * w + col) as usize];
                        if alpha == 0 {
                            continue;
                        }
                        let lx = x0 + col;
                        let ly = y0 + row;
                        if lx < 0
                            || lx >= CELL_SIZE as i32
                            || ly < 0
                            || ly >= CELL_SIZE as i32
                        {
                            return Err(format!("字形 {ch:?} 超出统一图格"));
                        }
                        let px = (cell_x as i32 + lx) as u32;
                        let py = (cell_y as i32 + ly) as u32;
                        atlas.put_pixel(px, py, Rgba([255, 255, 255, alpha]));
                    }
                }
            }
        }

        glyphs.insert(
            ch,
            (
                cell_x as f64 / ATLAS_WIDTH as f64,
                cell_y as f64 / ATLAS_HEIGHT as f64,
                advance,
            ),
        );
    }

    Ok(missing.len())
}

fn glyph_slot(entry: (f64, f64, f64)) -> i64 {
    let (u, v, _) = entry;
    ((v * (ATLAS_HEIGHT as f64) / (CELL_SIZE as f64)) as i64) * (COLUMNS as i64)
        + ((u * (COLUMNS as f64)) as i64)
}

fn shader_run(text: &str, glyphs: &BTreeMap<char, (f64, f64, f64)>, indent: &str) -> Vec<String> {
    let length: f64 = text.chars().map(|ch| glyphs[&ch].2).sum();
    let mut lines = vec![
        format!("{indent}x += {:.6};", length / 2.0),
        format!("{indent}if (x < 0.0) return vec3(-1.0);"),
    ];
    let mut cursor = 0.0;
    for (index, ch) in text.chars().enumerate() {
        let entry = glyphs[&ch];
        let advance = entry.2;
        let slot = glyph_slot(entry);
        lines.push(format!(
            "{indent}if (x < {:.6}) return vec3({slot}.0, x - {cursor:.6}, {index}.0);",
            cursor + advance
        ));
        cursor += advance;
    }
    lines.push(format!("{indent}return vec3(-1.0);"));
    lines
}

fn shader_layout(ui: &UiTexts, glyphs: &BTreeMap<char, (f64, f64, f64)>) -> String {
    let mut lines = vec![
        "// 由 tools/build_font.py 生成。".to_owned(),
        format!("const highp vec2 FONT_ATLAS_SIZE = vec2({ATLAS_WIDTH}.0, {ATLAS_HEIGHT}.0);"),
        format!("const highp float FONT_COLUMNS = {COLUMNS}.0;"),
        format!("const highp float FONT_CELL_SIZE = {CELL_SIZE}.0;"),
        format!("const highp vec2 FONT_ORIGIN = vec2({LEFT}.0, {BASELINE}.0);"),
        String::new(),
        "highp vec3 titleFontGlyph(highp float x) {".to_owned(),
    ];
    lines.extend(shader_run(&ui.title, glyphs, "    "));
    lines.push("}".to_owned());
    lines.push(String::new());
    lines.push("highp vec3 judgmentFontGlyph(highp float x, float grade) {".to_owned());

    let mut unique_judgments = Vec::new();
    for label in &ui.judgments {
        if !unique_judgments.contains(label) {
            unique_judgments.push(label.clone());
        }
    }
    for text in unique_judgments {
        let cond: Vec<String> = ui
            .judgments
            .iter()
            .enumerate()
            .filter_map(|(idx, label)| (label == &text).then(|| format!("grade == {}.0", idx + 1)))
            .collect();
        lines.push(format!("    if ({}) {{", cond.join(" || ")));
        lines.extend(shader_run(&text, glyphs, "        "));
        lines.push("    }".to_owned());
    }
    lines.push("    return vec3(-1.0);".to_owned());
    lines.push("}".to_owned());

    for key in &ui.map_labels {
        let text = &ui.texts[key];
        let mut slots: Vec<i64> = text.chars().map(|ch| glyph_slot(glyphs[&ch])).collect();
        let mut advances: Vec<f64> = text.chars().map(|ch| glyphs[&ch].2).collect();
        let width: f64 = advances.iter().sum();
        while slots.len() < 4 {
            slots.push(-1);
        }
        while advances.len() < 4 {
            advances.push(0.0);
        }
        let name = key.to_ascii_uppercase();
        let slots_str: Vec<String> = slots.iter().map(|s| format!("{s}.0")).collect();
        let adv_str: Vec<String> = advances.iter().map(|a| format!("{a:.6}")).collect();
        lines.push(format!(
            "const highp vec4 MAP_{name}_GLYPHS = vec4({});",
            slots_str.join(", ")
        ));
        lines.push(format!(
            "const highp vec4 MAP_{name}_ADVANCES = vec4({});",
            adv_str.join(", ")
        ));
        lines.push(format!(
            "const highp float MAP_{name}_WIDTH = {width:.6};"
        ));
    }

    lines.push(String::new());
    lines.join("\r\n")
}

/// 生成共用字形图集、Python 静态度量文件与 GLSL 字形布局（对应 `tools/build_font.py`）。
pub fn build_font(
    repo_root: &Path,
    worlds: &[WorldInfo],
    charts: &BTreeMap<String, Chart>,
    source_dir: &Path,
    stage_dir: &Path,
) -> Result<FontBuildInfo, String> {
    let font_path = repo_root.join(FONT_REL_PATH);
    let font_bytes =
        fs::read(&font_path).map_err(|e| format!("读取字体文件失败（{}）：{e}", font_path.display()))?;
    let font_sha = sha256_hex(&font_bytes);

    let texts_path = source_dir.join(TEXTS_REL_PATH);
    let ui = load_ui_texts(&texts_path)?;

    let mut requested = BTreeSet::new();
    for ch in ui
        .title
        .chars()
        .chain(ui.dynamic_glyphs.chars())
        .chain(ui.calibration_ranks.chars())
        .chain(ui.judgments.iter().flat_map(|s| s.chars()))
        .chain(ui.texts.values().flat_map(|s| s.chars()))
    {
        requested.insert(ch);
    }
    for world in worlds {
        for ch in world.name.chars() {
            requested.insert(ch);
        }
        for (name, path) in &world.charts {
            let chart = charts
                .get(path)
                .ok_or_else(|| format!("构建字形时缺少谱面：{path}"))?;
            for ch in name
                .chars()
                .chain(chart.artist.chars())
                .chain(format!("BPM {}", format_g6(60.0 / chart.base_beat)).chars())
            {
                requested.insert(ch);
            }
        }
    }

    let (mut atlas, mut glyphs, used_cache) = load_cache(source_dir, &font_sha);
    let added_glyphs = add_glyphs(&mut atlas, &mut glyphs, &requested, &font_bytes)?;

    for rel in [ATLAS_REL_PATH, UV_REL_PATH, SHADER_REL_PATH] {
        if let Some(parent) = stage_dir.join(rel).parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建字体产物目录失败：{e}"))?;
        }
    }

    let atlas_target = stage_dir.join(ATLAS_REL_PATH);
    if added_glyphs == 0 && used_cache && source_dir.join(ATLAS_REL_PATH).is_file() {
        // 缓存完全命中且无新增字形时，保留原图集字节避免不必要的 SHA 变化。
        fs::copy(source_dir.join(ATLAS_REL_PATH), &atlas_target)
            .map_err(|e| format!("复制缓存字体图集失败：{e}"))?;
    } else {
        let file = File::create(&atlas_target).map_err(|e| format!("创建字体图集文件失败：{e}"))?;
        let writer = BufWriter::new(file);
        PngEncoder::new_with_quality(writer, CompressionType::Best, FilterType::Adaptive)
            .write_image(
                atlas.as_raw(),
                atlas.width(),
                atlas.height(),
                ColorType::Rgba8.into(),
            )
            .map_err(|e| format!("写入字体图集 PNG 失败：{e}"))?;
    }
    let atlas_bytes =
        fs::read(&atlas_target).map_err(|e| format!("读取字体图集校验失败：{e}"))?;
    let atlas_sha = sha256_hex(&atlas_bytes);

    let mut uv_lines = vec![
        "# -*- coding: utf-8 -*-".to_owned(),
        "# 由 tools/build_font.py 生成。UV 为图格左上角坐标，进位以生成时的像素计。".to_owned(),
        String::new(),
        "\"\"\"".to_owned(),
        "登记字体图集签名、尺寸、基线、字形 UV 与字宽，为粒子文字和数字排版提供生成后的静态度量数据。".to_owned(),
        "\"\"\"".to_owned(),
        String::new(),
        String::new(),
        format!(
            "FONT_SIGNATURE = ('{font_sha}', ({ATLAS_WIDTH}, {ATLAS_HEIGHT}), {FONT_SIZE}, {CELL_SIZE}, {LEFT}, {BASELINE})"
        ),
        format!("ATLAS_SHA256 = '{atlas_sha}'"),
        format!("ATLAS_SIZE = ({ATLAS_WIDTH}, {ATLAS_HEIGHT})"),
        format!("FONT_SIZE = {FONT_SIZE}"),
        format!("CELL_SIZE = {CELL_SIZE}"),
        format!("LEFT = {LEFT}"),
        format!("BASELINE = {BASELINE}"),
        "GLYPH_UVS = {".to_owned(),
    ];
    for (&ch, &(u, v, adv)) in &glyphs {
        uv_lines.push(format!(
            "    {}: ({}, {}, {}),",
            py_ascii_unicode_literal(ch),
            format_py_float(u),
            format_py_float(v),
            format_py_float(adv)
        ));
    }
    uv_lines.push("}".to_owned());
    uv_lines.push(String::new());

    fs::write(stage_dir.join(UV_REL_PATH), uv_lines.join("\r\n"))
        .map_err(|e| format!("写入 font_layout.py 失败：{e}"))?;
    fs::write(stage_dir.join(SHADER_REL_PATH), shader_layout(&ui, &glyphs))
        .map_err(|e| format!("写入 adrb_font_layout.h 失败：{e}"))?;

    Ok(FontBuildInfo {
        total_glyphs: glyphs.len(),
        added_glyphs,
        used_cache,
    })
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, path::Path};

    use tempfile::tempdir;

    use super::{SHADER_REL_PATH, UV_REL_PATH, build_font};
    use crate::builder::{
        model::Chart,
        py_literal::{extract_top_level_assignment, parse_worlds_py, py_value_to_json},
        tracks::collect_track_paths,
    };

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("editor parent is repo")
    }

    #[test]
    fn matches_golden_font_shader_and_rasterizes_new_glyph() {
        let root = repo_root();
        let source_dir = root.join("src");
        let worlds_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/common/worlds.py")).unwrap();
        let (_, mut worlds) = parse_worlds_py(&worlds_src).unwrap();
        let track_paths = collect_track_paths(&worlds);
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

        let stage1 = tempdir().unwrap();
        let info1 = build_font(root, &worlds, &charts, &source_dir, stage1.path()).unwrap();
        assert!(info1.used_cache);
        assert_eq!(info1.added_glyphs, 0);

        let expected_shader = fs::read_to_string(source_dir.join(SHADER_REL_PATH)).unwrap();
        let actual_shader = fs::read_to_string(stage1.path().join(SHADER_REL_PATH)).unwrap();
        assert_eq!(actual_shader, expected_shader);

        let expected_uv = fs::read_to_string(source_dir.join(UV_REL_PATH)).unwrap();
        let actual_uv = fs::read_to_string(stage1.path().join(UV_REL_PATH)).unwrap();
        assert_eq!(actual_uv, expected_uv);

        // 追加一个现有图集里尚未出现的汉字 '构'，测试 swash 光栅化与不越界。
        let first_chart_path = worlds[0].charts[0].1.clone();
        worlds[0].charts.push(("构".to_owned(), first_chart_path));
        let stage2 = tempdir().unwrap();
        let info2 = build_font(root, &worlds, &charts, &source_dir, stage2.path()).unwrap();
        assert_eq!(info2.total_glyphs, info1.total_glyphs + 1);
        assert_eq!(info2.added_glyphs, 1);

        let uv_text = fs::read_to_string(stage2.path().join(UV_REL_PATH)).unwrap();
        let uv_dict = extract_top_level_assignment(&uv_text, "GLYPH_UVS").unwrap();
        let entry = uv_dict.dict_get("构").expect("新增字形 '构' 应已写入 GLYPH_UVS");
        let adv = entry.as_seq().unwrap()[2].as_f64().unwrap();
        assert!(adv > 0.0);
    }
}
