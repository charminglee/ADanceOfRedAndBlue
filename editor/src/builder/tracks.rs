use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::{self, File},
    io::BufWriter,
    path::{Path, PathBuf},
};

use image::{
    ColorType, ImageEncoder, RgbImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};

use super::{
    model::{
        CLOCK_MAX, CLOCK_RATE, CLOCK_ZERO, Chart, EFFECT_CHANNELS, ScreenEffects, StartMapLayout,
        TILE_HALF_WIDTH, TILE_SIZE, TRACK_CHART_BASE, TRACK_FLOOR_BASE, TRACK_WORD_BASE,
        TrackLayout, Tween, direction_code, ease_index, py_round, song_tick,
    },
    py_literal::format_py_float,
};

pub const ATLAS_REL_PATH: &str = "textures/entity/adrb/track_data.png";
pub const LAYOUT_REL_PATH: &str = "shaders/glsl/adrb_track_layout.h";
pub const ATLAS_WIDTH: usize = 512;
pub const MAX_ATLAS_HEIGHT: usize = 4096;
pub const CELL_BIAS: i64 = 1 << 23;
pub const POSE_STEPS: i64 = 4096;
pub const CHART_HEADER: usize = 6;
pub const TILE_HALF_LENGTH: f64 = 0.519;
pub const TILE_SHADOW: f64 = 0.042;
pub const CELL_HASHES: [(i64, i64); 11] = [
    (7, 13),
    (13, 31),
    (31, 13),
    (7, 67),
    (7, 433),
    (13, 101),
    (19, 137),
    (31, 37),
    (31, 313),
    (37, 557),
    (853, 137),
];

#[derive(Clone, Debug)]
pub struct TracksBuildInfo {
    pub atlas_width: usize,
    pub atlas_height: usize,
    pub texel_count: usize,
    pub max_probes: usize,
    pub max_tiles: usize,
    pub max_tweens: usize,
}

fn pose_word(value: f64) -> Result<u32, String> {
    let word = py_round(value * (POSE_STEPS as f64)) + CELL_BIAS;
    if !(0..(1 << 24)).contains(&word) {
        return Err(format!("轨道姿态超出图集数据范围：{value}"));
    }
    Ok(word as u32)
}

fn clock_word(seconds: f64) -> Result<u32, String> {
    let tick = py_round(seconds * (CLOCK_RATE as f64)) + CLOCK_ZERO;
    if !(0..=CLOCK_MAX).contains(&tick) {
        return Err(format!("地砖动作时间超出图集时钟范围：{seconds}"));
    }
    Ok(tick as u32)
}

fn channel_bounds(
    initial: f64,
    variants: &[&[(usize, Vec<Tween>)]],
    channel: usize,
) -> (f64, f64) {
    let mut min_val = initial;
    let mut max_val = initial;
    for variant in variants {
        if let Some((_, tweens)) = variant.iter().find(|(ch, _)| *ch == channel) {
            for tween in tweens {
                let margin = if tween.ease.contains("Elastic") {
                    1.0
                } else if tween.ease.contains("Back") {
                    0.2
                } else {
                    0.0
                };
                let span = (tween.target - tween.initial).abs() * margin;
                min_val = min_val.min(tween.initial.min(tween.target) - span);
                max_val = max_val.max(tween.initial.max(tween.target) + span);
            }
        }
    }
    (min_val, max_val)
}

fn encode_tweens(
    texels: &mut Vec<u32>,
    variants: &[&[(usize, Vec<Tween>)]],
    width: usize,
) -> Result<(u32, usize), String> {
    if variants.iter().all(|v| v.is_empty()) {
        return Ok((0, 0));
    }
    let start = texels.len();
    texels.resize(start + variants.len() * width, 0);
    let mut longest = 0usize;
    for (index, variant) in variants.iter().enumerate() {
        for (channel, transitions) in *variant {
            texels[start + index * width + *channel] = texels.len() as u32;
            texels.push(transitions.len() as u32);
            longest = longest.max(transitions.len());
            for motion in transitions {
                texels.push(clock_word(motion.at)?);
                texels.push(clock_word(motion.end)?);
                texels.push(pose_word(motion.initial)?);
                texels.push(pose_word(motion.target)?);
                texels.push(ease_index(&motion.ease)? as u32);
            }
        }
    }
    Ok((start as u32, longest))
}

fn encode_effects(texels: &mut Vec<u32>, layout: &TrackLayout) -> Result<(u32, usize), String> {
    if layout.effects.is_empty() {
        return Ok((0, 0));
    }
    let start = texels.len();
    texels.resize(start + layout.poses.len(), 0);
    let mut longest = 0usize;
    for (&tile, effect) in &layout.effects {
        let mut tracks = Vec::new();
        for (channel, &name) in EFFECT_CHANNELS.iter().enumerate() {
            if let Some(list) = effect.tracks.get(name) {
                tracks.push((channel, list.clone()));
            }
        }
        let (channels, count) = encode_tweens(texels, &[&tracks], EFFECT_CHANNELS.len())?;
        longest = longest.max(count);
        texels[start + tile] = texels.len() as u32;
        let [red, green, blue, alpha] = effect.color.unwrap_or([0, 0, 0, -1]);
        let mode = effect.appear + 4 * effect.disappear + 16 * usize::from(effect.bridge_visible);
        texels.push(mode as u32);
        texels.push(channels);
        texels.push((red + 256 * green + 65536 * blue) as u32);
        texels.push((alpha + 1) as u32);
        for val in [
            effect.arrival[0],
            effect.arrival[1],
            effect.departure[0],
            effect.departure[1],
            effect.target[0],
            effect.target[1],
            effect.spin,
        ] {
            texels.push(pose_word(val)?);
        }
    }
    Ok((start as u32, longest))
}

fn encode_flashes(
    texels: &mut Vec<u32>,
    chart: &Chart,
    effects: Option<&ScreenEffects>,
) -> Result<u32, String> {
    let Some(effects) = effects else {
        return Ok(0);
    };
    let Some((start_bound, end_bound)) = effects.flash_range else {
        return Ok(0);
    };
    let mut channels = Vec::with_capacity(4);
    for flashes in &effects.flash {
        channels.push(texels.len() as u32);
        channels.push(flashes.len() as u32);
        for flash in flashes {
            let [r0, g0, b0, a0] = flash.initial;
            let [r1, g1, b1, a1] = flash.target;
            texels.push(song_tick(flash.at, start_bound, end_bound) as u32);
            texels.push(song_tick(flash.end, start_bound, end_bound) as u32);
            texels.push((r0 as i64 + 256 * g0 as i64 + 65536 * b0 as i64) as u32);
            texels.push((r1 as i64 + 256 * g1 as i64 + 65536 * b1 as i64) as u32);
            let a0_q = (255.0 * a0 + 0.5).floor() as i64;
            let a1_q = (255.0 * a1 + 0.5).floor() as i64;
            let ease_idx = ease_index(&flash.ease)? as i64;
            texels.push((a0_q + 256 * a1_q + 65536 * ease_idx) as u32);
        }
    }
    let background_end = chart
        .background
        .as_ref()
        .map_or(0.0, |(_, dur)| *dur);
    let address = texels.len() as u32;
    texels.extend_from_slice(&channels);
    texels.push(song_tick(0.0, start_bound, end_bound) as u32);
    texels.push(song_tick(background_end, start_bound, end_bound) as u32);
    Ok(address)
}

fn encode_effect_index(texels: &mut Vec<u32>, tracks: &[u32], flashes: &[u32]) -> u32 {
    if tracks.iter().all(|&v| v == 0) && flashes.iter().all(|&v| v == 0) {
        return 0;
    }
    let index = texels.len() as u32;
    texels.extend_from_slice(tracks);
    texels.resize(texels.len() + TRACK_CHART_BASE - tracks.len(), 0);
    texels.extend_from_slice(flashes);
    index
}

fn tile_cells(
    chart: &Chart,
    layout: &TrackLayout,
    texels: &mut Vec<u32>,
) -> Result<(BTreeMap<(i64, i64), Vec<u32>>, Vec<u32>, usize), String> {
    let mut cells: BTreeMap<(i64, i64), Vec<u32>> = BTreeMap::new();
    let mut addresses = Vec::with_capacity(layout.poses.len());
    let mut directions = Vec::with_capacity(chart.directions.len() + 2);
    directions.push(0);
    for &angle in &chart.directions {
        directions.push(direction_code(angle));
    }
    directions.push(0);

    let outline = (TILE_HALF_LENGTH + TILE_SHADOW).hypot(layout.half_width + TILE_SHADOW);
    let mut max_tweens = 1usize;

    for (tile, pose) in layout.poses.iter().enumerate() {
        let marker = chart.marks.get(&tile).copied().unwrap_or(0);
        let midspin = if tile < chart.length && chart.arcs[tile].auto {
            1
        } else {
            0
        };
        let entry = directions[tile];
        let leave = directions[tile + 1];
        let geometry = (entry + 1024 * (leave + 1024 * (marker + 8 * midspin))) as u32;

        let variants: Vec<&[(usize, Vec<Tween>)]> =
            layout.variants.iter().map(|v| v[tile].as_slice()).collect();
        let (motion, longest) = encode_tweens(texels, &variants, 6)?;
        max_tweens = max_tweens.max(longest);
        let address = texels.len() as u32;
        addresses.push(address);
        texels.push(geometry);
        for &v in pose {
            texels.push(pose_word(v)?);
        }
        texels.push(motion);

        let (mut x0, mut x1) = channel_bounds(pose[0], &variants, 0);
        let (mut y0, mut y1) = channel_bounds(pose[1], &variants, 1);
        if let Some(effect) = layout.effects.get(&tile) {
            for v in [effect.arrival[0], effect.departure[0]] {
                x0 += v.min(0.0);
                x1 += v.max(0.0);
            }
            for v in [effect.arrival[1], effect.departure[1]] {
                y0 += v.min(0.0);
                y1 += v.max(0.0);
            }
            if effect.tracks.contains_key("collect") {
                x0 = x0.min(effect.target[0]);
                x1 = x1.max(effect.target[0]);
                y0 = y0.min(effect.target[1]);
                y1 = y1.max(effect.target[1]);
            }
        }
        let (sx0, sx1) = channel_bounds(pose[3], &variants, 3);
        let (sy0, sy1) = channel_bounds(pose[4], &variants, 4);
        let max_scale = [sx0.abs(), sx1.abs(), sy0.abs(), sy1.abs()]
            .into_iter()
            .fold(0.0_f64, f64::max);
        let reach = max_scale * outline + 2.0 / (POSE_STEPS as f64);

        let col_start = (x0 - reach).floor() as i64;
        let col_end = (x1 + reach).floor() as i64;
        let row_start = (y0 - reach).floor() as i64;
        let row_end = (y1 + reach).floor() as i64;
        for col in col_start..=col_end {
            for row in row_start..=row_end {
                let entry = cells.entry((col, row)).or_default();
                entry.push(tile as u32);
                entry.push(address);
            }
        }
    }
    Ok((cells, addresses, max_tweens))
}

fn hash_cells(
    keys: &[(i64, i64)],
    size: usize,
    factors: (i64, i64),
) -> (usize, (i64, i64), Vec<Option<(i64, i64)>>) {
    let mut table = vec![None; size];
    let (col_factor, row_factor) = factors;
    for &(x, y) in keys {
        let mut slot = (x * col_factor + y * row_factor).rem_euclid(size as i64) as usize;
        while table[slot].is_some() {
            slot = (slot + 1) % size;
        }
        table[slot] = Some((x, y));
    }

    let empty = table.iter().position(Option::is_none).unwrap();
    let mut longest = 0usize;
    let mut occupied = 0usize;
    for index in 1..=size {
        if table[(empty + index) % size].is_none() {
            occupied = 0;
        } else {
            occupied += 1;
            longest = longest.max(occupied);
        }
    }
    (longest + 1, factors, table)
}

fn next_pow2_at_least(n: usize) -> usize {
    if n <= 1 {
        1
    } else {
        n.next_power_of_two()
    }
}

/// 生成包含谱面空间索引和开始地图的图集及采样布局（对应 `tools/build_tracks.py`）。
pub fn build_tracks(
    track_paths: &[String],
    charts: &BTreeMap<String, Chart>,
    world_ids: &[String],
    start_map: &StartMapLayout,
    resource_stage: &Path,
) -> Result<TracksBuildInfo, String> {
    if track_paths.len() >= TRACK_CHART_BASE {
        return Err("曲目数量超出轨道时钟字的曲目编号范围".into());
    }

    // 曲目头部按编号上限固定预留，新增曲目只写入空闲槽位并在末尾追加轨道数据。
    let mut texels = vec![0u32; CHART_HEADER * (TRACK_CHART_BASE - 1)];
    let mut effect_roots = Vec::with_capacity(track_paths.len());
    let mut screen_effects = Vec::with_capacity(track_paths.len());
    let (mut max_probes, mut max_tiles, mut max_tweens, mut max_effect_tweens) = (1, 1, 1, 1);

    for (index, path) in track_paths.iter().enumerate() {
        let chart = charts
            .get(path)
            .ok_or_else(|| format!("缺少已编译谱面：{path}"))?;
        let layout = TrackLayout::compile(chart)?;
        let (root, effect_tweens) = encode_effects(&mut texels, &layout)?;
        effect_roots.push(root);
        let (cells, addresses, tweens) = tile_cells(chart, &layout, &mut texels)?;
        max_tweens = max_tweens.max(tweens);
        max_effect_tweens = max_effect_tweens.max(effect_tweens);
        screen_effects.push((path.clone(), layout.screen_effects.clone()));

        let keys: Vec<(i64, i64)> = cells.keys().copied().collect();
        let size = next_pow2_at_least(2 * keys.len());
        let (probes, factors, buckets) = CELL_HASHES
            .iter()
            .copied()
            .filter(|&(c, r)| ((size - 1) as i64) * c.max(r) < (1 << 24))
            .map(|factors| hash_cells(&keys, size, factors))
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
            .ok_or("找不到满足精度约束的空间哈希系数")?;

        let offset = texels.len();
        texels.resize(offset + 3 * size, 0);
        max_probes = max_probes.max(probes);

        for (bucket, key_opt) in buckets.into_iter().enumerate() {
            let Some(key) = key_opt else {
                continue;
            };
            let floors = &cells[&key];
            let count = floors.len() / 2;
            let entry = offset + 3 * bucket;
            texels[entry] = texels.len() as u32;
            texels[entry + 1] = (key.0 + CELL_BIAS) as u32;
            texels[entry + 2] = (key.1 + CELL_BIAS) as u32;
            texels.push(count as u32);
            texels.extend_from_slice(floors);
            max_tiles = max_tiles.max(count);
        }

        let ranks = texels.len() as u32;
        for floor in 0..addresses.len() {
            texels.push(layout.judgment_ranks.get(&floor).copied().unwrap_or(0) as u32);
        }
        let poses = texels.len() as u32;
        for &floor in &layout.judgment_floors {
            texels.push(addresses[floor]);
        }

        let header = index * CHART_HEADER;
        texels[header] = size as u32;
        texels[header + 1] = offset as u32;
        texels[header + 2] = factors.0 as u32;
        texels[header + 3] = factors.1 as u32;
        texels[header + 4] = ranks;
        texels[header + 5] = poses;
    }

    let min_x = start_map.map_tiles.iter().map(|t| t.0).min().unwrap_or(0);
    let max_x = start_map.map_tiles.iter().map(|t| t.0).max().unwrap_or(0);
    let min_y = start_map.map_tiles.iter().map(|t| t.1).min().unwrap_or(0);
    let max_y = start_map.map_tiles.iter().map(|t| t.1).max().unwrap_or(0);
    let map_width = max_x - min_x + 1;
    let map_height = max_y - min_y + 1;
    let map_offset = texels.len();

    let world_codes: BTreeMap<&str, u32> = world_ids
        .iter()
        .enumerate()
        .map(|(idx, id)| (id.as_str(), (idx + 2) as u32))
        .collect();
    let mut tile_codes: BTreeMap<(i64, i64), u32> =
        start_map.map_tiles.iter().map(|&t| (t, 1u32)).collect();
    for (tile, world_id) in &start_map.world_tiles {
        tile_codes.insert(*tile, world_codes[world_id.as_str()]);
    }
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            texels.push(tile_codes.get(&(x, y)).copied().unwrap_or(0));
        }
    }

    let mut flash_roots = Vec::with_capacity(track_paths.len());
    for (path, se) in &screen_effects {
        let chart = &charts[path];
        flash_roots.push(encode_flashes(&mut texels, chart, se.as_ref())?);
    }
    let effect_index = encode_effect_index(&mut texels, &effect_roots, &flash_roots);

    let rows = (texels.len() + ATLAS_WIDTH - 1).div_ceil(ATLAS_WIDTH).max(1);
    let height = next_pow2_at_least(rows);
    if height > MAX_ATLAS_HEIGHT {
        return Err(format!(
            "全轨道数据贴图超过 {ATLAS_WIDTH}×{MAX_ATLAS_HEIGHT}，共 {} 个数据像素",
            texels.len()
        ));
    }

    let mut pixels = vec![0u8; ATLAS_WIDTH * height * 3];
    for (index, &value) in texels.iter().enumerate() {
        let bytes = value.to_le_bytes();
        let offset = 3 * index;
        pixels[offset] = bytes[0];
        pixels[offset + 1] = bytes[1];
        pixels[offset + 2] = bytes[2];
    }

    let atlas_rel = PathBuf::from(ATLAS_REL_PATH);
    let target = resource_stage.join(&atlas_rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建轨道图集目录失败：{e}"))?;
    }
    let img = RgbImage::from_raw(ATLAS_WIDTH as u32, height as u32, pixels)
        .ok_or("构造轨道图集 RGB 缓冲失败")?;
    let file = File::create(&target).map_err(|e| format!("创建轨道图集文件失败：{e}"))?;
    let writer = BufWriter::new(file);
    PngEncoder::new_with_quality(writer, CompressionType::Best, FilterType::Adaptive)
        .write_image(img.as_raw(), img.width(), img.height(), ColorType::Rgb8.into())
        .map_err(|e| format!("写入轨道图集 PNG 失败：{e}"))?;

    let mut layout_text = String::new();
    let _ = writeln!(layout_text, "// 由 tools/build_tracks.py 生成。");
    let _ = writeln!(
        layout_text,
        "const highp vec2 TRACK_ATLAS_SIZE = vec2({ATLAS_WIDTH}.0, {height}.0);"
    );
    let _ = writeln!(layout_text, "const int TRACK_BUCKET_PROBES = {max_probes};");
    let _ = writeln!(layout_text, "const int TRACK_CELL_TILES = {max_tiles};");
    let _ = writeln!(layout_text, "const int TRACK_CHANNEL_TWEENS = {max_tweens};");
    let _ = writeln!(
        layout_text,
        "const int TRACK_EFFECT_TWEENS = {max_effect_tweens};"
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_CHART_HEADER = {CHART_HEADER}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_WORLD_REFERENCE_SIZE = {};",
        format_py_float(TILE_SIZE)
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_LONG_HALF_WIDTH = {:.9};",
        TILE_HALF_WIDTH
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_POSE_STEPS = {POSE_STEPS}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_CHART_BASE = {TRACK_CHART_BASE}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_WORD_BASE = {TRACK_WORD_BASE}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_FLOOR_BASE = {TRACK_FLOOR_BASE}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp float TRACK_EFFECT_INDEX = {effect_index}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp float MENU_MAP_OFFSET = {map_offset}.0;"
    );
    let _ = writeln!(
        layout_text,
        "const highp vec2 MENU_MAP_ORIGIN = vec2({min_x}.0, {min_y}.0);"
    );
    let _ = writeln!(
        layout_text,
        "const highp vec2 MENU_MAP_SIZE = vec2({map_width}.0, {map_height}.0);"
    );
    for (name, tile) in [
        ("RESUME", start_map.continue_tile),
        ("CALIBRATION", start_map.calibration_tile),
        ("EXIT", start_map.exit_tile),
    ] {
        let (x, y, z) = match tile {
            Some((tx, ty)) => (tx, ty, 1),
            None => (0, 0, 0),
        };
        let _ = writeln!(
            layout_text,
            "const highp vec3 MENU_MAP_{name} = vec3({x}.0, {y}.0, {z}.0);"
        );
    }

    let layout_rel = PathBuf::from(LAYOUT_REL_PATH);
    let layout_target = resource_stage.join(&layout_rel);
    if let Some(parent) = layout_target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建轨道布局头文件目录失败：{e}"))?;
    }
    fs::write(&layout_target, super::normalize_crlf(&layout_text))
        .map_err(|e| format!("写入轨道布局头文件失败：{e}"))?;

    Ok(TracksBuildInfo {
        atlas_width: ATLAS_WIDTH,
        atlas_height: height,
        texel_count: texels.len(),
        max_probes,
        max_tiles,
        max_tweens,
    })
}

pub struct PreviewTrackAtlas {
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
    pub limits: [i32; 4],
    pub effects: f32,
    pub tile_addresses: Vec<u32>,
}

/// 为编辑器实时预览编译单张谱面的轨道图集，返回原始 RGB 像素与寻址参数。
pub fn compile_preview_track_atlas(
    chart: &Chart,
    number: usize,
) -> Result<PreviewTrackAtlas, String> {
    if number == 0 {
        return Err("预览曲目编号必须大于 0".into());
    }
    let mut texels = vec![0u32; CHART_HEADER * number];
    let layout = TrackLayout::compile(chart)?;
    let (effect_root, effect_tweens) = encode_effects(&mut texels, &layout)?;
    let (cells, addresses, tweens) = tile_cells(chart, &layout, &mut texels)?;

    let keys: Vec<(i64, i64)> = cells.keys().copied().collect();
    let bucket_count = next_pow2_at_least(2 * keys.len());
    let (probes, factors, buckets) = CELL_HASHES
        .iter()
        .copied()
        .filter(|&(c, r)| ((bucket_count - 1) as i64) * c.max(r) < (1 << 24))
        .map(|factors| hash_cells(&keys, bucket_count, factors))
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
        .ok_or("找不到满足精度约束的空间哈希系数")?;

    let bucket_offset = texels.len();
    texels.resize(bucket_offset + 3 * bucket_count, 0);
    let mut max_tiles = 1usize;
    for (bucket, key_opt) in buckets.into_iter().enumerate() {
        let Some(key) = key_opt else {
            continue;
        };
        let floors = &cells[&key];
        let count = floors.len() / 2;
        let entry = bucket_offset + 3 * bucket;
        texels[entry] = texels.len() as u32;
        texels[entry + 1] = (key.0 + CELL_BIAS) as u32;
        texels[entry + 2] = (key.1 + CELL_BIAS) as u32;
        texels.push(count as u32);
        texels.extend_from_slice(floors);
        max_tiles = max_tiles.max(count);
    }

    let ranks = texels.len() as u32;
    for floor in 0..addresses.len() {
        texels.push(layout.judgment_ranks.get(&floor).copied().unwrap_or(0) as u32);
    }
    let poses = texels.len() as u32;
    for &floor in &layout.judgment_floors {
        texels.push(addresses[floor]);
    }
    let header = (number - 1) * CHART_HEADER;
    texels[header] = bucket_count as u32;
    texels[header + 1] = bucket_offset as u32;
    texels[header + 2] = factors.0 as u32;
    texels[header + 3] = factors.1 as u32;
    texels[header + 4] = ranks;
    texels[header + 5] = poses;

    let flash_root = encode_flashes(&mut texels, chart, layout.screen_effects.as_ref())?;
    let mut effect_roots = vec![0u32; number - 1];
    effect_roots.push(effect_root);
    let mut flash_roots = vec![0u32; number - 1];
    flash_roots.push(flash_root);
    let effects = encode_effect_index(&mut texels, &effect_roots, &flash_roots) as f32;

    let rows = (texels.len() + ATLAS_WIDTH - 1).div_ceil(ATLAS_WIDTH).max(1);
    let height = next_pow2_at_least(rows);
    if height > MAX_ATLAS_HEIGHT {
        return Err(format!("预览轨道图集超过 {ATLAS_WIDTH}×{MAX_ATLAS_HEIGHT}"));
    }
    let mut pixels = vec![0u8; ATLAS_WIDTH * height * 3];
    for (index, &value) in texels.iter().enumerate() {
        let bytes = value.to_le_bytes();
        let base = index * 3;
        pixels[base] = bytes[0];
        pixels[base + 1] = bytes[1];
        pixels[base + 2] = bytes[2];
    }
    Ok(PreviewTrackAtlas {
        size: [ATLAS_WIDTH as u32, height as u32],
        pixels,
        limits: [
            probes as i32,
            max_tiles as i32,
            tweens as i32,
            effect_tweens.max(1) as i32,
        ],
        effects,
        tile_addresses: addresses,
    })
}

pub fn collect_track_paths(worlds: &[super::py_literal::WorldInfo]) -> Vec<String> {
    let mut paths = Vec::new();
    let mut seen = BTreeSet::new();
    for world in worlds {
        for (_, path) in &world.charts {
            if seen.insert(path.as_str()) {
                paths.push(path.clone());
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, path::Path};

    use image::ImageReader;
    use tempfile::tempdir;

    use super::{ATLAS_REL_PATH, LAYOUT_REL_PATH, build_tracks, collect_track_paths};
    use crate::builder::{
        model::{Chart, parse_start_map_layout},
        py_literal::{extract_top_level_assignment, parse_worlds_py, py_value_to_json},
    };

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("editor parent is repo")
    }

    #[test]
    fn matches_golden_track_layout_and_atlas_pixels() {
        let root = repo_root();
        let worlds_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/common/worlds.py")).unwrap();
        let (layout_lines, worlds) = parse_worlds_py(&worlds_src).unwrap();
        let world_ids: Vec<String> = worlds.iter().map(|w| w.id.clone()).collect();
        let start_map = parse_start_map_layout(&layout_lines, &world_ids).unwrap();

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
            let json = py_value_to_json(&val);
            let chart = Chart::compile(path, &json).unwrap();
            charts.insert(path.clone(), chart);
        }

        let stage = tempdir().unwrap();
        let info = build_tracks(&track_paths, &charts, &world_ids, &start_map, stage.path()).unwrap();

        let expected_layout =
            fs::read_to_string(root.join("src/rp").join(LAYOUT_REL_PATH)).unwrap();
        let actual_layout =
            fs::read_to_string(stage.path().join(LAYOUT_REL_PATH)).unwrap();
        assert_eq!(actual_layout, expected_layout);

        let expected_img = ImageReader::open(root.join("src/rp").join(ATLAS_REL_PATH))
            .unwrap()
            .decode()
            .unwrap()
            .to_rgb8();
        let actual_img = ImageReader::open(stage.path().join(ATLAS_REL_PATH))
            .unwrap()
            .decode()
            .unwrap()
            .to_rgb8();
        assert_eq!(actual_img.dimensions(), expected_img.dimensions());
        assert_eq!(info.atlas_height as u32, expected_img.height());
        let act = actual_img.as_raw();
        let exp = expected_img.as_raw();
        if act != exp {
            let diff_byte = act.iter().zip(exp.iter()).position(|(a, b)| a != b).unwrap();
            let texel = diff_byte / 3;
            let a_val = u32::from_le_bytes([act[texel * 3], act[texel * 3 + 1], act[texel * 3 + 2], 0]);
            let e_val = u32::from_le_bytes([exp[texel * 3], exp[texel * 3 + 1], exp[texel * 3 + 2], 0]);
            panic!(
                "track_data mismatch at texel {texel} (byte {diff_byte}): actual={a_val} (0x{a_val:06x}), expected={e_val} (0x{e_val:06x}), total_texels={}",
                info.texel_count
            );
        }
    }
}
