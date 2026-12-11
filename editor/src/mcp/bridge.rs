use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use gpui::{AsyncWindowContext, Entity};
use serde_json::{Map, Value, json};

use crate::{
    audio::Track,
    chart::{self, Chart},
    convert,
    editor::{
        Editor,
        code_editor::DEFAULT_BACKGROUND_TEMPLATE,
        mcp_api::{build_loaded_project_for_audio, build_loaded_project_for_external_song},
    },
    preview::{FrameRequest, FrameView},
    project::{AdrbProject, EmbeddedAudio, EmbeddedCover, ProjectMetadata},
    stems,
};

use super::{
    ops,
    schema::{enums_schema_document, events_schema_document},
};

pub struct ToolOutput {
    pub content: Vec<Value>,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn ok_json(value: Value) -> Self {
        let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
        Self {
            content: vec![json!({ "type": "text", "text": text })],
            is_error: false,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            content: vec![json!({ "type": "text", "text": message.into() })],
            is_error: true,
        }
    }
}

pub async fn read_resource(
    uri: &str,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<Value, String> {
    let payload = match uri {
        "adrb://schema/events" => events_schema_document(),
        "adrb://schema/enums" => enums_schema_document(),
        "adrb://project/current" => cx
            .update(|_, app| editor.read(app).mcp_summary(app))
            .map_err(|_| "编辑器窗口已关闭".to_owned())?,
        other => return Err(format!("未知的 Resource URI：{other}")),
    };
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    Ok(json!({
        "contents": [{
            "uri": uri,
            "mimeType": "application/json",
            "text": text,
        }]
    }))
}

pub async fn call_tool(
    name: &str,
    args: &Value,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> ToolOutput {
    match dispatch_tool(name, args, editor, cx).await {
        Ok(output) => output,
        Err(error) => ToolOutput::err(error),
    }
}

async fn dispatch_tool(
    name: &str,
    args: &Value,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let empty = Map::new();
    let params = args.as_object().unwrap_or(&empty);

    match name {
        "create_project" => tool_create_project(params, editor, cx).await,
        "open_project" => tool_open_project(params, editor, cx).await,
        "save_project" => tool_save_project(params, editor, cx).await,
        "get_project_summary" => {
            let summary = cx
                .update(|_, app| editor.read(app).mcp_summary(app))
                .map_err(|_| "编辑器窗口已关闭".to_owned())?;
            Ok(ToolOutput::ok_json(summary))
        }
        "update_project_metadata" => tool_update_metadata(params, editor, cx).await,
        "undo_redo" => tool_undo_redo(params, editor, cx).await,
        "export_project" => tool_export_project(params, editor, cx).await,
        "set_project_audio" => tool_set_audio(params, editor, cx).await,
        "set_project_cover" => tool_set_cover(params, editor, cx).await,
        "separate_audio_stems" => tool_separate_stems(editor, cx).await,
        "get_waveform_slice" => tool_waveform_slice(params, editor, cx).await,
        "detect_audio_onsets" => tool_detect_onsets(params, editor, cx).await,
        "get_settings" => {
            let settings = cx
                .update(|_, app| {
                    let chart = editor
                        .read(app)
                        .mcp_chart()
                        .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
                    Ok::<_, String>(chart.source.get("settings").cloned().unwrap_or(json!({})))
                })
                .map_err(|_| "编辑器窗口已关闭".to_owned())??;
            Ok(ToolOutput::ok_json(settings))
        }
        "update_settings" => tool_update_settings(params, editor, cx).await,
        "query_tiles" => tool_query_tiles(params, editor, cx).await,
        "set_tile_angles" => tool_set_tile_angles(params, editor, cx).await,
        "insert_tiles" => tool_insert_tiles(params, editor, cx).await,
        "delete_tiles" => tool_delete_tiles(params, editor, cx).await,
        "manage_sections" => tool_manage_sections(params, editor, cx).await,
        "set_tile_annotations" => tool_set_tile_annotations(params, editor, cx).await,
        "query_actions" => tool_query_actions(params, editor, cx).await,
        "add_actions" => tool_add_actions(params, editor, cx).await,
        "update_actions" => tool_update_actions(params, editor, cx).await,
        "remove_actions" => tool_remove_actions(params, editor, cx).await,
        "get_background_shader" => {
            let state = cx
                .update(|_, app| editor.read(app).mcp_shader_state(app))
                .map_err(|_| "编辑器窗口已关闭".to_owned())?;
            Ok(ToolOutput::ok_json(state))
        }
        "set_background_shader" => tool_set_background_shader(params, editor, cx).await,
        "get_shader_template" => Ok(ToolOutput::ok_json(json!({
            "template": DEFAULT_BACKGROUND_TEMPLATE,
            "signature": "vec3 drawBackground_<song_id>(vec2 uv, highp vec2 world, highp float songTime)",
            "notes": [
                "uv 为归一化屏幕坐标（街机 3:2 画面）",
                "world 为棋盘世界坐标，可随镜头平移与旋转",
                "songTime 为原曲播放绝对秒数，必须为无状态纯函数，禁止依赖全局 TIME",
                "常态背景明度建议控制在 0.04~0.28，避免高饱和纯红/纯蓝吞没双球"
            ]
        }))),
        "validate_chart" => tool_validate_chart(editor, cx).await,
        "inspect_frame_state" => tool_inspect_frame_state(params, editor, cx).await,
        "render_preview_frames" => tool_render_preview_frames(params, editor, cx).await,
        "control_editor_view" => tool_control_view(params, editor, cx).await,
        other => Err(format!("未知工具：{other}")),
    }
}

async fn tool_create_project(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let mut source = chart::blank_source();
    let mut metadata = ProjectMetadata::new_blank();
    if let Some(title) = opt_str(params, "title") {
        metadata.title = title.trim().to_owned();
    }
    if let Some(artist) = opt_str(params, "artist") {
        metadata.artist = artist.trim().to_owned();
        if !metadata.artist.is_empty() {
            source["settings"]["artist"] = json!(metadata.artist);
        }
    }
    if let Some(charter) = opt_str(params, "charter") {
        metadata.charter = charter.trim().to_owned();
    }
    if let Some(bpm) = params.get("bpm").and_then(Value::as_f64) {
        if !bpm.is_finite() || bpm <= 0.0 {
            return Err("bpm 必须为正数".into());
        }
        source["settings"]["bpm"] = json!(bpm);
    }

    let renderer = cx
        .update(|_, app| editor.read(app).mcp_renderer())
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    let geometry = renderer.compile(&source, None).await?;
    let shader_result = renderer.set_background_shader(None).await;
    let mut chart_obj = Chart::from_source(source, None, geometry);
    chart_obj.title = metadata.display_title(&chart_obj.title).to_owned();
    let loaded = build_loaded_project_for_audio(
        chart_obj,
        metadata,
        None,
        None,
        None,
        shader_result,
        false,
        None,
        None,
        None,
    );
    let summary = cx
        .update(|window, app| {
            editor.update(app, |ed, cx| {
                ed.mcp_install_loaded_project(loaded, window, cx);
                ed.mcp_summary(cx)
            })
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    Ok(ToolOutput::ok_json(summary))
}

async fn tool_open_project(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let raw_path = req_str(params, "path")?;
    let path = resolve_path(raw_path);
    if !path.is_file() {
        return Err(format!("文件不存在：{}", path.display()));
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_owned);
    let (renderer, background) = cx
        .update(|_, app| (editor.read(app).mcp_renderer(), app.background_executor().clone()))
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;

    let (loaded, skipped) = if chart::is_adrb_project(&path) {
        let p = path.clone();
        let project = background
            .spawn(async move { AdrbProject::read(&p) })
            .await?;
        let converted = convert::convert_imported_chart(&project.chart, stem.as_deref())?;
        let geometry = renderer.compile(&converted.data, Some(&path)).await?;
        let _ = renderer.set_background_shader(None).await;
        let shader_result = match project.shader.clone() {
            Some(code) if !code.trim().is_empty() => {
                renderer.set_background_shader(Some(code)).await
            }
            _ => Ok(None),
        };
        let mut chart_obj = Chart::from_source(converted.data, Some(path.clone()), geometry);
        chart_obj.title = project.metadata.display_title(&chart_obj.title).to_owned();
        let metadata = project.metadata;
        let audio = project.audio;
        let cover = project.cover;
        let shader = project.shader;
        let suggested_dir = path.parent().map(Path::to_path_buf);
        let recent_path = Some(path.clone());
        let loaded = background
            .spawn(async move {
                build_loaded_project_for_audio(
                    chart_obj,
                    metadata,
                    audio,
                    cover,
                    shader,
                    shader_result,
                    true,
                    suggested_dir,
                    stem,
                    recent_path,
                )
            })
            .await;
        (loaded, converted.skipped)
    } else if chart::is_py_chart(&path) {
        let raw_source = renderer.read_py(&path).await?;
        let converted = convert::convert_imported_chart(&raw_source, stem.as_deref())?;
        let geometry = renderer.compile(&converted.data, Some(&path)).await?;
        let shader_result = renderer.set_background_shader(None).await;
        let metadata = ProjectMetadata::from_imported_source(&raw_source, Some(&path));
        let mut chart_obj = Chart::from_source(converted.data, Some(path.clone()), geometry);
        chart_obj.title = metadata.display_title(&chart_obj.title).to_owned();
        let song_candidate = chart::song_file_from_source(&raw_source, &path);
        let suggested_dir = path.parent().map(Path::to_path_buf);
        let recent_path = Some(path.clone());
        let loaded = background
            .spawn(async move {
                build_loaded_project_for_external_song(
                    chart_obj,
                    metadata,
                    song_candidate,
                    shader_result,
                    true,
                    suggested_dir,
                    stem,
                    recent_path,
                )
            })
            .await;
        (loaded, converted.skipped)
    } else {
        let p = path.clone();
        let raw_source = background
            .spawn(async move { chart::read_document(&p) })
            .await?;
        let metadata = ProjectMetadata::from_imported_source(&raw_source, Some(&path));
        let song_candidate = chart::song_file_from_source(&raw_source, &path);
        let converted = convert::convert_imported_chart(&raw_source, stem.as_deref())?;
        let geometry = renderer.compile(&converted.data, Some(&path)).await?;
        let shader_result = renderer.set_background_shader(None).await;
        let was_converted = converted.converted;
        let chart_path = (!was_converted).then(|| path.clone());
        let mut chart_obj = Chart::from_source(converted.data, chart_path, geometry);
        chart_obj.title = metadata.display_title(&chart_obj.title).to_owned();
        let suggested_dir = path.parent().map(Path::to_path_buf);
        let recent_path = (!was_converted).then(|| path.clone());
        let loaded = background
            .spawn(async move {
                build_loaded_project_for_external_song(
                    chart_obj,
                    metadata,
                    song_candidate,
                    shader_result,
                    !was_converted,
                    suggested_dir,
                    stem,
                    recent_path,
                )
            })
            .await;
        (loaded, converted.skipped)
    };

    let summary = cx
        .update(|window, app| {
            editor.update(app, |ed, cx| {
                ed.mcp_install_loaded_project(loaded, window, cx);
                ed.mcp_summary(cx)
            })
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;

    Ok(ToolOutput::ok_json(json!({
        "summary": summary,
        "skipped_actions": skipped,
    })))
}

async fn tool_save_project(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let explicit = opt_str(params, "path").map(resolve_path);
    let (snapshot, background) = cx
        .update(|_, app| {
            let snap = editor.read(app).mcp_snapshot_for_save(explicit, app)?;
            Ok::<_, String>((snap, app.background_executor().clone()))
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;

    let target_path = snapshot
        .path
        .ok_or("当前工程尚未绑定 .adrb 文件路径，请传入 path 参数")?;
    let write_path = target_path.clone();
    let project = snapshot.project;
    background
        .spawn(async move { project.write(&write_path) })
        .await?;

    let saved_path = target_path.clone();
    let summary = cx
        .update(|window, app| {
            editor.update(app, |ed, cx| {
                ed.mcp_mark_saved(saved_path, window, cx);
                ed.mcp_summary(cx)
            })
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;

    Ok(ToolOutput::ok_json(json!({
        "saved_path": target_path.to_string_lossy(),
        "summary": summary,
    })))
}

async fn tool_update_metadata(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let title = opt_str(params, "title").map(str::to_owned);
    let artist = opt_str(params, "artist").map(str::to_owned);
    let charter = opt_str(params, "charter").map(str::to_owned);
    let difficulty = opt_str(params, "difficulty").map(str::to_owned);
    let world = opt_str(params, "world").map(str::to_owned);
    let description = opt_str(params, "description").map(str::to_owned);
    let tags = params
        .get("tags")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        });

    let meta = cx
        .update(|window, app| {
            editor.update(app, |ed, cx| {
                ed.mcp_update_metadata(
                    title,
                    artist,
                    charter,
                    difficulty,
                    world,
                    description,
                    tags,
                    window,
                    cx,
                )
            })
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;
    Ok(ToolOutput::ok_json(meta))
}

async fn tool_undo_redo(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let action = req_str(params, "action")?;
    let redo = match action {
        "undo" => false,
        "redo" => true,
        other => return Err(format!("action 仅支持 undo 或 redo，收到：{other}")),
    };
    let steps_count = params
        .get("steps")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 50) as usize;

    let mut applied = 0usize;
    for _ in 0..steps_count {
        let (candidate, path, renderer) = cx
            .update(|_, app| {
                let ed = editor.read(app);
                let path = ed.mcp_chart().and_then(|c| c.path.clone());
                (ed.mcp_peek_undo_redo(redo), path, ed.mcp_renderer())
            })
            .map_err(|_| "编辑器窗口已关闭".to_owned())?;
        let Some(source) = candidate else {
            break;
        };
        let compiled = renderer.compile(&source, path.as_deref()).await?;
        cx.update(|window, app| {
            editor.update(app, |ed, cx| {
                ed.mcp_commit_undo_redo(redo, source, compiled, window, cx)
            })
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;
        applied += 1;
    }

    let summary = cx
        .update(|_, app| editor.read(app).mcp_summary(app))
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    Ok(ToolOutput::ok_json(json!({
        "action": action,
        "applied_steps": applied,
        "can_undo": summary["can_undo"],
        "can_redo": summary["can_redo"],
        "tile_count": summary["tile_count"],
        "action_count": summary["action_count"],
    })))
}

async fn tool_export_project(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let format = req_str(params, "format")?;
    let output_path = resolve_path(req_str(params, "output_path")?);
    let include_audio_segments = params
        .get("audio_segments")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let song_id = opt_str(params, "song_id")
        .map(str::to_owned)
        .or_else(|| {
            output_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "custom_song".to_owned());

    let (source, shader_text, renderer, background) = cx
        .update(|_, app| {
            let ed = editor.read(app);
            let chart = ed
                .mcp_chart()
                .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
            let shader = ed.mcp_shader_state(app)["source"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            Ok::<_, String>((
                chart.source.clone(),
                shader,
                ed.mcp_renderer(),
                app.background_executor().clone(),
            ))
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;

    let content = match format {
        "json" => chart::format_chart_json(&source),
        "shader_h" => {
            if shader_text.trim().is_empty() {
                return Err("当前工程没有自定义 GLSL 背景着色器代码".into());
            }
            shader_text
        }
        "py" => {
            let mut export_source = source.clone();
            if include_audio_segments {
                let angles = export_source
                    .get("angle_data")
                    .and_then(Value::as_array)
                    .ok_or("谱面缺少 angle_data")?;
                let note_count = angles
                    .iter()
                    .filter(|v| v.as_f64().is_none_or(|a| (a - 999.0).abs() > 1e-6))
                    .count();
                let last_floor = angles.len();
                let mut checkpoints = BTreeSet::from([0usize]);
                if let Some(actions) = export_source.get("actions").and_then(Value::as_array) {
                    for action in actions {
                        if action.get("event_type").and_then(Value::as_str) == Some("Checkpoint") {
                            let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as i64;
                            let offset = action
                                .get("tile_offset")
                                .and_then(Value::as_i64)
                                .unwrap_or(0);
                            let target = (floor + offset).clamp(0, last_floor as i64) as usize;
                            checkpoints.insert(target);
                        }
                    }
                }
                let segments: Vec<Value> = checkpoints
                    .into_iter()
                    .map(|step| json!([step, format!("adrb.chart.{song_id}.{step}")]))
                    .collect();
                if let Some(settings) = export_source
                    .get_mut("settings")
                    .and_then(Value::as_object_mut)
                {
                    settings.remove("song_filename");
                    settings.insert("note_count".into(), json!(note_count));
                    settings.insert("audio_segment_timing".into(), json!("entry"));
                    settings.insert("audio_segments".into(), Value::Array(segments));
                }
            }
            renderer.format_py(&export_source).await?
        }
        other => return Err(format!("不支持的导出格式：{other}（仅支持 py、json、shader_h）")),
    };

    let write_path = output_path.clone();
    let bytes_len = content.len();
    background
        .spawn(async move {
            if let Some(parent) = write_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("创建导出目录失败 · {e}"))?;
            }
            fs::write(&write_path, content).map_err(|e| format!("写入导出文件失败 · {e}"))
        })
        .await?;

    Ok(ToolOutput::ok_json(json!({
        "format": format,
        "output_path": output_path.to_string_lossy(),
        "bytes": bytes_len,
    })))
}

async fn tool_set_audio(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let action = req_str(params, "action")?;
    let (has_chart, background) = cx
        .update(|_, app| (editor.read(app).mcp_has_chart(), app.background_executor().clone()))
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    if !has_chart {
        return Err("请先新建或打开谱面工程，再操作音频".into());
    }

    match action {
        "remove" => {
            cx.update(|_, app| editor.update(app, |ed, cx| ed.mcp_apply_audio(None, Vec::new(), cx)))
                .map_err(|_| "编辑器窗口已关闭".to_owned())??;
            Ok(ToolOutput::ok_json(json!({ "status": "removed" })))
        }
        "import" => {
            let path = resolve_path(req_str(params, "path")?);
            let (embedded, tracks, used_cached_stems) = background
                .spawn(async move {
                    let embedded = EmbeddedAudio::from_file(&path)?;
                    let cached_path = embedded.materialize_cached()?;
                    if let Some(stems) = stems::load_cached(&cached_path) {
                        Ok::<_, String>((embedded, stems, true))
                    } else {
                        let track = Track::read(cached_path)?;
                        Ok((embedded, vec![track], false))
                    }
                })
                .await?;
            let meta = embedded.meta.clone();
            let track_names: Vec<String> = tracks.iter().map(|t| t.name.clone()).collect();
            let duration = tracks.iter().map(|t| t.duration).fold(0.0, f64::max);
            cx.update(|_, app| {
                editor.update(app, |ed, cx| ed.mcp_apply_audio(Some(embedded), tracks, cx))
            })
            .map_err(|_| "编辑器窗口已关闭".to_owned())??;
            Ok(ToolOutput::ok_json(json!({
                "status": "imported",
                "audio": meta,
                "duration": ops::round4(duration),
                "tracks": track_names,
                "used_cached_stems": used_cached_stems,
            })))
        }
        other => Err(format!("action 仅支持 import 或 remove，收到：{other}")),
    }
}

async fn tool_set_cover(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let action = req_str(params, "action")?;
    let (has_chart, background) = cx
        .update(|_, app| (editor.read(app).mcp_has_chart(), app.background_executor().clone()))
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    if !has_chart {
        return Err("请先新建或打开谱面工程，再操作封面".into());
    }

    match action {
        "remove" => {
            cx.update(|_, app| editor.update(app, |ed, cx| ed.mcp_apply_cover(None, cx)))
                .map_err(|_| "编辑器窗口已关闭".to_owned())??;
            Ok(ToolOutput::ok_json(json!({ "status": "removed" })))
        }
        "import" => {
            let path = resolve_path(req_str(params, "path")?);
            let embedded = background
                .spawn(async move { EmbeddedCover::from_file(&path) })
                .await?;
            let meta = embedded.meta.clone();
            cx.update(|_, app| {
                editor.update(app, |ed, cx| ed.mcp_apply_cover(Some(embedded), cx))
            })
            .map_err(|_| "编辑器窗口已关闭".to_owned())??;
            Ok(ToolOutput::ok_json(json!({
                "status": "imported",
                "cover": meta,
            })))
        }
        other => Err(format!("action 仅支持 import 或 remove，收到：{other}")),
    }
}

async fn tool_separate_stems(
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let (audio, background) = cx
        .update(|_, app| {
            (
                editor.read(app).mcp_project_audio(),
                app.background_executor().clone(),
            )
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    let embedded = audio.ok_or("当前工程尚未导入原曲音频，请先调用 set_project_audio")?;

    let tracks = background
        .spawn(async move {
            let cached = embedded.materialize_cached()?;
            stems::separate(&cached, |_| {})
        })
        .await?;

    let info: Vec<Value> = tracks
        .iter()
        .map(|track| {
            let peaks = track.peaks();
            let max_peak = peaks.iter().copied().fold(0.0_f32, f32::max);
            let rms = if peaks.is_empty() {
                0.0
            } else {
                let sum_sq: f64 = peaks.iter().map(|&p| f64::from(p) * f64::from(p)).sum();
                (sum_sq / peaks.len() as f64).sqrt()
            };
            json!({
                "name": track.name,
                "path": track.path.to_string_lossy(),
                "duration": ops::round4(track.duration),
                "max_peak": ops::round4(f64::from(max_peak)),
                "rms": ops::round4(rms),
            })
        })
        .collect();

    cx.update(|_, app| editor.update(app, |ed, cx| ed.mcp_apply_stems(tracks, cx)))
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;

    Ok(ToolOutput::ok_json(json!({
        "stem_count": info.len(),
        "stems": info,
    })))
}

async fn tool_waveform_slice(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let start_sec = req_f64(params, "start_sec")?;
    let end_sec = req_f64(params, "end_sec")?;
    let stems_filter = opt_string_list(params, "stems");
    let bins = params.get("bins").and_then(Value::as_u64).unwrap_or(120) as usize;
    let tracks = cx
        .update(|_, app| editor.read(app).mcp_tracks())
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    let data = ops::waveform_slice(&tracks, start_sec, end_sec, stems_filter.as_deref(), bins)?;
    Ok(ToolOutput::ok_json(data))
}

async fn tool_detect_onsets(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let start_sec = req_f64(params, "start_sec")?;
    let end_sec = req_f64(params, "end_sec")?;
    let stems_filter = opt_string_list(params, "stems");
    let threshold = params
        .get("threshold")
        .and_then(Value::as_f64)
        .unwrap_or(0.22) as f32;
    let min_gap_ms = params
        .get("min_gap_ms")
        .and_then(Value::as_f64)
        .unwrap_or(60.0);
    let tracks = cx
        .update(|_, app| editor.read(app).mcp_tracks())
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    let data = ops::detect_onsets(
        &tracks,
        start_sec,
        end_sec,
        stems_filter.as_deref(),
        threshold,
        min_gap_ms,
    )?;
    Ok(ToolOutput::ok_json(data))
}

async fn tool_update_settings(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let patch = params
        .get("patch")
        .and_then(Value::as_object)
        .ok_or("缺少 JSON 对象参数 patch")?;
    let (next_source, path, renderer) = read_chart_and_renderer(editor, cx)?;
    let updated = ops::apply_settings_patch(&next_source, patch)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let result = commit_edit(editor, cx, updated.clone(), geometry, true, None)?;
    Ok(ToolOutput::ok_json(json!({
        "settings": updated["settings"],
        "tile_count": result["tile_count"],
        "chart_duration": result["chart_duration"],
    })))
}

async fn tool_query_tiles(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let start_floor = opt_usize(params, "start_floor");
    let end_floor = opt_usize(params, "end_floor");
    let start_sec = params.get("start_sec").and_then(Value::as_f64);
    let end_sec = params.get("end_sec").and_then(Value::as_f64);
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(200)
        .clamp(1, 500) as usize;
    let data = cx
        .update(|_, app| {
            let chart = editor
                .read(app)
                .mcp_chart()
                .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
            Ok::<_, String>(ops::query_tiles(
                chart,
                start_floor,
                end_floor,
                start_sec,
                end_sec,
                limit,
            ))
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;
    Ok(ToolOutput::ok_json(data))
}

async fn tool_set_tile_angles(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let items = params
        .get("edits")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("缺少非空 edits 数组")?;
    let mut edits = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let floor = item
            .get("floor")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| format!("edits[{idx}] 缺少有效整数 floor"))?;
        let angle = item
            .get("angle")
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("edits[{idx}] 缺少有效数值 angle"))?;
        edits.push((floor, angle));
    }
    let last_floor = edits.last().map(|&(f, _)| f);
    let (source, path, renderer) = read_chart_and_renderer(editor, cx)?;
    let updated = ops::set_tile_angles(&source, &edits)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let summary = commit_edit(editor, cx, updated, geometry, true, last_floor)?;
    Ok(ToolOutput::ok_json(json!({
        "edited": edits.len(),
        "tile_count": summary["tile_count"],
        "chart_duration": summary["chart_duration"],
    })))
}

async fn tool_insert_tiles(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let at_floor = opt_usize(params, "at_floor");
    let shift_events = params
        .get("shift_events")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let arr = params
        .get("angles")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("缺少非空 angles 数组")?;
    let mut angles = Vec::with_capacity(arr.len());
    for (idx, v) in arr.iter().enumerate() {
        let angle = v
            .as_f64()
            .ok_or_else(|| format!("angles[{idx}] 必须为数值"))?;
        angles.push(angle);
    }

    let (source, path, renderer) = read_chart_and_renderer(editor, cx)?;
    let (updated, inserted_at) = ops::insert_tiles(&source, at_floor, &angles, shift_events)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let jump = inserted_at + angles.len();
    let summary = commit_edit(editor, cx, updated, geometry, true, Some(jump))?;
    Ok(ToolOutput::ok_json(json!({
        "inserted_at": inserted_at,
        "inserted_count": angles.len(),
        "tile_count": summary["tile_count"],
        "chart_duration": summary["chart_duration"],
    })))
}

async fn tool_delete_tiles(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let start_floor = req_usize(params, "start_floor")?;
    let end_floor = req_usize(params, "end_floor")?;
    let shift_events = params
        .get("shift_events")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let (source, path, renderer) = read_chart_and_renderer(editor, cx)?;
    let (updated, removed) = ops::delete_tiles(&source, start_floor, end_floor, shift_events)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let summary = commit_edit(editor, cx, updated, geometry, true, Some(start_floor))?;
    Ok(ToolOutput::ok_json(json!({
        "deleted_count": removed,
        "tile_count": summary["tile_count"],
        "chart_duration": summary["chart_duration"],
    })))
}

async fn tool_manage_sections(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let op = req_str(params, "op")?;
    let (source, max_floor, path, renderer) = read_chart_meta_and_renderer(editor, cx)?;
    let mut entries = Vec::new();
    if let Some(items) = params.get("sections").and_then(Value::as_array) {
        for (idx, item) in items.iter().enumerate() {
            let floor = item
                .get("floor")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .ok_or_else(|| format!("sections[{idx}] 缺少有效 floor"))?;
            let name = item.get("name").and_then(Value::as_str).map(str::to_owned);
            entries.push((floor, name));
        }
    }
    let (updated, list) = ops::manage_sections(&source, max_floor, op, &entries)?;
    if op != "list" {
        let geometry = renderer.compile(&updated, path.as_deref()).await?;
        let _ = commit_edit(editor, cx, updated, geometry, true, None)?;
    }
    Ok(ToolOutput::ok_json(json!({ "sections": list })))
}

async fn tool_set_tile_annotations(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let items = params
        .get("annotations")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("缺少非空 annotations 数组")?;
    let mut annotations = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let floor = item
            .get("floor")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| format!("annotations[{idx}] 缺少有效 floor"))?;
        let note = item.get("note").and_then(Value::as_str).map(str::to_owned);
        let instrument = item
            .get("instrument")
            .and_then(Value::as_str)
            .map(str::to_owned);
        annotations.push((floor, note, instrument));
    }
    let (source, max_floor, path, renderer) = read_chart_meta_and_renderer(editor, cx)?;
    let updated = ops::set_tile_annotations(&source, max_floor, &annotations)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let _ = commit_edit(editor, cx, updated, geometry, true, None)?;
    Ok(ToolOutput::ok_json(json!({
        "updated_count": annotations.len(),
    })))
}

async fn tool_query_actions(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let start_floor = opt_usize(params, "start_floor");
    let end_floor = opt_usize(params, "end_floor");
    let start_sec = params.get("start_sec").and_then(Value::as_f64);
    let end_sec = params.get("end_sec").and_then(Value::as_f64);
    let event_types = opt_string_list(params, "event_types");
    let event_tag = opt_str(params, "event_tag");
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(200)
        .clamp(1, 500) as usize;
    let data = cx
        .update(|_, app| {
            let chart = editor
                .read(app)
                .mcp_chart()
                .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
            Ok::<_, String>(ops::query_actions(
                chart,
                start_floor,
                end_floor,
                start_sec,
                end_sec,
                event_types.as_deref(),
                event_tag,
                limit,
            ))
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;
    Ok(ToolOutput::ok_json(data))
}

async fn tool_add_actions(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let items = params
        .get("actions")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("缺少非空 actions 数组")?;
    let (source, max_floor, path, renderer) = read_chart_meta_and_renderer(editor, cx)?;
    let (updated, ids) = ops::add_actions(&source, max_floor, items)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let summary = commit_edit(editor, cx, updated, geometry, true, None)?;
    Ok(ToolOutput::ok_json(json!({
        "added_ids": ids,
        "total_actions": summary["action_count"],
        "chart_duration": summary["chart_duration"],
    })))
}

async fn tool_update_actions(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let items = params
        .get("updates")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("缺少非空 updates 数组")?;
    let mut updates = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| format!("updates[{idx}] 缺少有效整数 id"))?;
        let patch = item
            .get("patch")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("updates[{idx}] 缺少对象 patch"))?
            .clone();
        updates.push((id, patch));
    }
    let (source, max_floor, path, renderer) = read_chart_meta_and_renderer(editor, cx)?;
    let updated = ops::update_actions(&source, max_floor, &updates)?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let _ = commit_edit(editor, cx, updated, geometry, true, None)?;
    Ok(ToolOutput::ok_json(json!({ "updated_count": updates.len() })))
}

async fn tool_remove_actions(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let ids = params.get("ids").and_then(Value::as_array).map(|arr| {
        arr.iter()
            .filter_map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()))
            .collect::<Vec<_>>()
    });
    let start_floor = opt_usize(params, "start_floor");
    let end_floor = opt_usize(params, "end_floor");
    let event_types = opt_string_list(params, "event_types");
    let event_tag = opt_str(params, "event_tag");
    let (source, path, renderer) = read_chart_and_renderer(editor, cx)?;
    let (updated, removed) = ops::remove_actions(
        &source,
        ids.as_deref(),
        start_floor,
        end_floor,
        event_types.as_deref(),
        event_tag,
    )?;
    let geometry = renderer.compile(&updated, path.as_deref()).await?;
    let summary = commit_edit(editor, cx, updated, geometry, true, None)?;
    Ok(ToolOutput::ok_json(json!({
        "removed_count": removed,
        "remaining_actions": summary["action_count"],
    })))
}

async fn tool_set_background_shader(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let source = match params.get("source") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) => String::new(),
        _ => return Err("source 必须为 GLSL 字符串或 null".into()),
    };
    let line_count = source.lines().count();
    let payload = (!source.trim().is_empty()).then(|| source.clone());
    let renderer = cx
        .update(|_, app| editor.read(app).mcp_renderer())
        .map_err(|_| "编辑器窗口已关闭".to_owned())?;
    let compile_result = renderer.set_background_shader(payload).await;
    let response = match &compile_result {
        Ok(Some(entry)) => json!({
            "compiled": true,
            "status": "applied",
            "entry": entry,
        }),
        Ok(None) => json!({
            "compiled": true,
            "status": "default",
            "entry": Value::Null,
        }),
        Err(error) => json!({
            "compiled": false,
            "status": "error",
            "error_line": crate::preview::extract_error_line(error, line_count),
            "error": error,
        }),
    };
    let is_err = compile_result.is_err();
    cx.update(|_, app| {
        editor.update(app, |ed, cx| {
            ed.mcp_apply_shader_result(source, compile_result, cx);
        })
    })
    .map_err(|_| "编辑器窗口已关闭".to_owned())?;

    if is_err {
        Ok(ToolOutput {
            content: vec![json!({
                "type": "text",
                "text": serde_json::to_string_pretty(&response).unwrap_or_default()
            })],
            is_error: true,
        })
    } else {
        Ok(ToolOutput::ok_json(response))
    }
}

async fn tool_validate_chart(
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let (source, path, renderer) = read_chart_and_renderer(editor, cx)?;
    let geometry = renderer.compile(&source, path.as_deref()).await?;
    let atlas_stats = renderer.atlas_stats().await?;
    let chart_obj = Chart::from_source(source, path, geometry);
    let report = ops::audit_chart(&chart_obj, atlas_stats);
    Ok(ToolOutput::ok_json(report))
}

async fn tool_inspect_frame_state(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let (time, renderer) = cx
        .update(|_, app| {
            let ed = editor.read(app);
            let chart = ed
                .mcp_chart()
                .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
            let time = resolve_target_time(params, chart)?;
            Ok::<_, String>((time, ed.mcp_renderer()))
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;

    let inspection = renderer
        .inspect_frame(FrameRequest {
            view: FrameView {
                size: [600, 400],
                time,
                camera: None,
                run: 900_001,
                playtest: false,
                playtest_opening: None,
                shader_revision: 0,
            },
            inputs: Vec::new(),
        })
        .await?;
    Ok(ToolOutput::ok_json(json!({
        "query_time": ops::round4(time),
        "inspection": inspection,
    })))
}

async fn tool_render_preview_frames(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let targets = params
        .get("targets")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("缺少非空 targets 数组")?;
    if targets.len() > 16 {
        return Err("单次最多渲染 16 帧".into());
    }
    let width = params
        .get("width")
        .and_then(Value::as_u64)
        .unwrap_or(600)
        .clamp(120, 1440) as u32;
    let height = params
        .get("height")
        .and_then(Value::as_u64)
        .unwrap_or(400)
        .clamp(80, 960) as u32;
    let grid = params.get("grid").and_then(Value::as_bool).unwrap_or(false);
    let output_path = opt_str(params, "output_path").map(resolve_path);

    let (resolved_targets, renderer, background) = cx
        .update(|_, app| {
            let ed = editor.read(app);
            let chart = ed
                .mcp_chart()
                .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
            let mut list = Vec::with_capacity(targets.len());
            for (idx, target) in targets.iter().enumerate() {
                let obj = target
                    .as_object()
                    .ok_or_else(|| format!("targets[{idx}] 必须为对象"))?;
                let time = resolve_target_time(obj, chart)?;
                let free_cam = parse_free_camera(obj)?;
                list.push((time, free_cam));
            }
            Ok::<_, String>((list, ed.mcp_renderer(), app.background_executor().clone()))
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;

    let mut images = Vec::with_capacity(resolved_targets.len());
    let mut frames_meta = Vec::with_capacity(resolved_targets.len());
    for (idx, (time, camera)) in resolved_targets.into_iter().enumerate() {
        let output = renderer
            .render_rgba(FrameRequest {
                view: FrameView {
                    size: [width, height],
                    time,
                    camera,
                    run: 950_000 + idx as u64,
                    playtest: false,
                    playtest_opening: None,
                    shader_revision: 0,
                },
                inputs: Vec::new(),
            })
            .await?;
        frames_meta.push(json!({
            "index": idx,
            "time": ops::round4(time),
            "song_time": ops::round4(f64::from(output.song_time)),
            "camera": output.camera,
            "width": output.image.width(),
            "height": output.image.height(),
        }));
        images.push(output.image);
    }

    let mut content = Vec::new();
    let mut saved_paths = Vec::new();

    if grid || images.len() == 1 {
        let composed = if images.len() == 1 {
            images.into_iter().next().unwrap()
        } else {
            ops::compose_grid(&images)?
        };
        let png = ops::encode_png(&composed)?;
        if let Some(path) = output_path {
            let write_path = path.clone();
            let bytes = png.clone();
            background
                .spawn(async move {
                    if let Some(parent) = write_path.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent)
                            .map_err(|e| format!("创建截图目录失败 · {e}"))?;
                    }
                    fs::write(&write_path, bytes).map_err(|e| format!("保存截图失败 · {e}"))
                })
                .await?;
            saved_paths.push(path.to_string_lossy().into_owned());
        }
        content.push(json!({
            "type": "image",
            "data": ops::encode_base64(&png),
            "mimeType": "image/png",
        }));
    } else {
        for (idx, img) in images.iter().enumerate() {
            let png = ops::encode_png(img)?;
            if let Some(base) = &output_path {
                let stem = base
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("preview");
                let ext = base.extension().and_then(|s| s.to_str()).unwrap_or("png");
                let path = base
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!("{stem}_{idx}.{ext}"));
                let write_path = path.clone();
                let bytes = png.clone();
                background
                    .spawn(async move {
                        if let Some(parent) = write_path.parent()
                            && !parent.as_os_str().is_empty()
                        {
                            fs::create_dir_all(parent)
                                .map_err(|e| format!("创建截图目录失败 · {e}"))?;
                        }
                        fs::write(&write_path, bytes).map_err(|e| format!("保存截图失败 · {e}"))
                    })
                    .await?;
                saved_paths.push(path.to_string_lossy().into_owned());
            }
            content.push(json!({
                "type": "image",
                "data": ops::encode_base64(&png),
                "mimeType": "image/png",
            }));
        }
    }

    let summary_text = serde_json::to_string_pretty(&json!({
        "frame_count": frames_meta.len(),
        "grid": grid && frames_meta.len() > 1,
        "saved_paths": saved_paths,
        "frames": frames_meta,
    }))
    .unwrap_or_default();
    content.insert(0, json!({ "type": "text", "text": summary_text }));

    Ok(ToolOutput {
        content,
        is_error: false,
    })
}

async fn tool_control_view(
    params: &Map<String, Value>,
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<ToolOutput, String> {
    let floor = opt_usize(params, "floor");
    let time = params.get("time").and_then(Value::as_f64);
    let playing = params.get("playing").and_then(Value::as_bool);
    let speed = params
        .get("speed")
        .and_then(Value::as_u64)
        .map(|s| s.min(100) as u8);
    let viewport = opt_str(params, "viewport");
    let preview_camera = params.get("preview_camera").and_then(Value::as_bool);
    let show_tile_numbers = params.get("show_tile_numbers").and_then(Value::as_bool);

    let view_state = cx
        .update(|window, app| {
            editor.update(app, |ed, cx| {
                ed.mcp_control_view(
                    floor,
                    time,
                    playing,
                    speed,
                    viewport,
                    preview_camera,
                    show_tile_numbers,
                    window,
                    cx,
                )
            })
        })
        .map_err(|_| "编辑器窗口已关闭".to_owned())??;
    Ok(ToolOutput::ok_json(view_state))
}

fn read_chart_and_renderer(
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<(Value, Option<PathBuf>, crate::preview::Preview), String> {
    cx.update(|_, app| {
        let ed = editor.read(app);
        let chart = ed
            .mcp_chart()
            .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
        Ok::<_, String>((chart.source.clone(), chart.path.clone(), ed.mcp_renderer()))
    })
    .map_err(|_| "编辑器窗口已关闭".to_owned())?
}

fn read_chart_meta_and_renderer(
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
) -> Result<(Value, usize, Option<PathBuf>, crate::preview::Preview), String> {
    cx.update(|_, app| {
        let ed = editor.read(app);
        let chart = ed
            .mcp_chart()
            .ok_or_else(|| "当前尚未打开任何谱面工程".to_owned())?;
        let max_floor = chart.steps.len();
        Ok::<_, String>((
            chart.source.clone(),
            max_floor,
            chart.path.clone(),
            ed.mcp_renderer(),
        ))
    })
    .map_err(|_| "编辑器窗口已关闭".to_owned())?
}

fn commit_edit(
    editor: &Entity<Editor>,
    cx: &mut AsyncWindowContext,
    source: Value,
    geometry: chart::ChartGeometry,
    record_history: bool,
    jump_floor: Option<usize>,
) -> Result<Value, String> {
    cx.update(|window, app| {
        editor.update(app, |ed, cx| {
            ed.mcp_commit_chart_edit(source, geometry, record_history, jump_floor, window, cx)?;
            Ok::<_, String>(ed.mcp_summary(cx))
        })
    })
    .map_err(|_| "编辑器窗口已关闭".to_owned())?
}

fn resolve_target_time(params: &Map<String, Value>, chart: &Chart) -> Result<f64, String> {
    if let Some(time) = params.get("time").and_then(Value::as_f64) {
        if !time.is_finite() || time < 0.0 {
            return Err("time 必须为非负有限数".into());
        }
        return Ok(time);
    }
    if let Some(floor) = opt_usize(params, "floor") {
        if floor > chart.steps.len() {
            return Err(format!(
                "floor={floor} 超出范围（0..={}）",
                chart.steps.len()
            ));
        }
        return Ok(chart.tile_location(floor).1.max(0.0));
    }
    Err("请提供 time 或 floor 参数".into())
}

fn parse_free_camera(params: &Map<String, Value>) -> Result<Option<([f32; 2], f32, f32)>, String> {
    let Some(cam) = params.get("free_camera").and_then(Value::as_object) else {
        return Ok(None);
    };
    let center = cam
        .get("center")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 2)
        .ok_or("free_camera.center 必须为 [x, y]")?;
    let x = center[0].as_f64().ok_or("free_camera.center[0] 必须为数值")? as f32;
    let y = center[1].as_f64().ok_or("free_camera.center[1] 必须为数值")? as f32;
    let rotation = cam.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let zoom = cam.get("zoom").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    Ok(Some(([x, -y], rotation, zoom.max(0.05))))
}

fn resolve_path(raw: &str) -> PathBuf {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    }
}

fn req_str<'a>(params: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("缺少必填字符串参数 {key}"))
}

fn opt_str<'a>(params: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

fn req_f64(params: &Map<String, Value>, key: &str) -> Result<f64, String> {
    params
        .get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("缺少有效数值参数 {key}"))
}

fn req_usize(params: &Map<String, Value>, key: &str) -> Result<usize, String> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| format!("缺少有效非负整数参数 {key}"))
}

fn opt_usize(params: &Map<String, Value>, key: &str) -> Option<usize> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
}

fn opt_string_list(params: &Map<String, Value>, key: &str) -> Option<Vec<String>> {
    params.get(key).and_then(Value::as_array).map(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}
