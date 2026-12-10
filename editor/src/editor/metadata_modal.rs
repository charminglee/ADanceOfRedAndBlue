use gpui::{
    App, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Stateful,
    Transformation, Window, deferred, div, prelude::*, px, radians, rgb,
};
use serde_json::{Map, Value, json};

use super::{
    Editor,
    text_field::TextField,
    view::{ButtonStyle, button, tooltip},
};
use crate::{
    audio::BeatSound,
    builder::{py_literal::WorldInfo, resolve_world_display_name},
    project::{ProjectMetadata, parse_tags},
    theme::{self, icon, scaled, tone, ui},
};

pub(super) struct AddWorldDialog {
    pub name: Entity<TextField>,
    pub id: Entity<TextField>,
    pub error: Option<String>,
}

impl AddWorldDialog {
    pub fn open(window: &mut Window, cx: &mut Context<Editor>) -> Self {
        let name = cx.new(|cx| TextField::new(String::new(), "例如 霓虹脉冲", cx));
        let id = cx.new(|cx| TextField::new(String::new(), "小写字母开头，如 neon_pulse", cx));
        window.focus(name.read(cx).focus_handle());
        Self {
            name,
            id,
            error: None,
        }
    }

    pub fn is_composing(&self, cx: &App) -> bool {
        self.name.read(cx).is_composing() || self.id.read(cx).is_composing()
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.name.read(cx).focus_handle().is_focused(window)
            || self.id.read(cx).focus_handle().is_focused(window)
    }

    pub fn cycle_focus(&self, reverse: bool, window: &mut Window, cx: &App) {
        let fields = [&self.name, &self.id];
        let current = fields
            .iter()
            .position(|field| field.read(cx).focus_handle().is_focused(window));
        let next = match (current, reverse) {
            (Some(index), false) => (index + 1) % fields.len(),
            (Some(index), true) => (index + fields.len() - 1) % fields.len(),
            (None, false) => 0,
            (None, true) => fields.len() - 1,
        };
        window.focus(fields[next].read(cx).focus_handle());
    }
}

pub(super) struct MetadataForm {
    pub title: Entity<TextField>,
    pub artist: Entity<TextField>,
    pub charter: Entity<TextField>,
    pub difficulty: Entity<TextField>,
    pub tags: Entity<TextField>,
    pub description: Entity<TextField>,
    pub bpm: Entity<TextField>,
    pub offset: Entity<TextField>,
    pub countdown_ticks: Entity<TextField>,
    pub separate_countdown_time: bool,
    beat_sound: BeatSound,
    beat_sound_focus: FocusHandle,
    pub beat_sound_menu_open: bool,
    pub position_x: Entity<TextField>,
    pub position_y: Entity<TextField>,
    pub pulse_on_floor: bool,
    pub rotation: Entity<TextField>,
    pub zoom: Entity<TextField>,
    pub worlds: Vec<WorldInfo>,
    pub selected_world: String,
    pub world_dropdown_open: bool,
    pub add_world_dialog: Option<AddWorldDialog>,
}

impl MetadataForm {
    pub fn open(
        meta: &ProjectMetadata,
        settings: Option<&Map<String, Value>>,
        worlds: &[WorldInfo],
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) -> Self {
        let title = cx.new(|cx| TextField::new(meta.title.clone(), "输入曲名", cx));
        let artist = cx.new(|cx| TextField::new(meta.artist.clone(), "输入曲师", cx));
        let charter = cx.new(|cx| TextField::new(meta.charter.clone(), "输入谱师", cx));
        let difficulty = cx.new(|cx| TextField::new(meta.difficulty.clone(), "例如 Lv.8 / Hard", cx));
        let tags = cx.new(|cx| TextField::new(meta.tags_text(), "多个标签用逗号分隔", cx));
        let description = cx.new(|cx| TextField::new(meta.description.clone(), "谱面简介或备注", cx));

        let bpm_val = setting_f64(settings, "bpm", 120.0);
        let offset_val = setting_f64(settings, "offset", 0.0);
        let countdown_val = setting_i64(settings, "countdown_ticks", 4);
        let separate_countdown_time = setting_bool(settings, "separate_countdown_time", true);
        let (pos_x, pos_y) = setting_vec2(settings, "position", (0.0, 0.0));
        let pulse_on_floor = setting_bool(settings, "pulse_on_floor", true);
        let rotation_val = setting_f64(settings, "rotation", 0.0);
        let zoom_val = setting_f64(settings, "zoom", 100.0);

        let bpm = cx.new(|cx| TextField::new(fmt_num(bpm_val), "120", cx).mono(true));
        let offset = cx.new(|cx| TextField::new(fmt_num(offset_val), "0", cx).mono(true));
        let countdown_ticks =
            cx.new(|cx| TextField::new(countdown_val.to_string(), "4", cx).mono(true));
        let position_x = cx.new(|cx| TextField::new(fmt_num(pos_x), "0", cx).mono(true));
        let position_y = cx.new(|cx| TextField::new(fmt_num(pos_y), "0", cx).mono(true));
        let rotation = cx.new(|cx| TextField::new(fmt_num(rotation_val), "0", cx).mono(true));
        let zoom = cx.new(|cx| TextField::new(fmt_num(zoom_val), "100", cx).mono(true));

        window.focus(title.read(cx).focus_handle());
        Self {
            title,
            artist,
            charter,
            difficulty,
            tags,
            description,
            bpm,
            offset,
            countdown_ticks,
            separate_countdown_time,
            beat_sound: meta.beat_sound,
            beat_sound_focus: cx.focus_handle(),
            beat_sound_menu_open: false,
            position_x,
            position_y,
            pulse_on_floor,
            rotation,
            zoom,
            worlds: worlds.to_vec(),
            selected_world: meta.world.clone(),
            world_dropdown_open: false,
            add_world_dialog: None,
        }
    }

    pub fn is_composing(&self, cx: &App) -> bool {
        self.fields()
            .into_iter()
            .any(|field| field.read(cx).is_composing())
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        if let Some(dialog) = self.add_world_dialog.as_ref() {
            return dialog.is_focused(window, cx);
        }
        self.fields()
            .into_iter()
            .any(|field| field.read(cx).focus_handle().is_focused(window))
    }

    pub fn cycle_focus(&self, reverse: bool, window: &mut Window, cx: &App) {
        let mut fields = self
            .fields()
            .map(|field| field.read(cx).focus_handle())
            .to_vec();
        fields.insert(9, &self.beat_sound_focus);
        let current = fields.iter().position(|field| field.is_focused(window));
        let next = match (current, reverse) {
            (Some(index), false) => (index + 1) % fields.len(),
            (Some(index), true) => (index + fields.len() - 1) % fields.len(),
            (None, false) => 0,
            (None, true) => fields.len() - 1,
        };
        window.focus(fields[next]);
    }

    fn fields(&self) -> [&Entity<TextField>; 13] {
        [
            &self.title,
            &self.artist,
            &self.charter,
            &self.difficulty,
            &self.tags,
            &self.description,
            &self.bpm,
            &self.offset,
            &self.countdown_ticks,
            &self.position_x,
            &self.position_y,
            &self.rotation,
            &self.zoom,
        ]
    }

    pub fn apply_settings_to(&self, settings: &mut Map<String, Value>, cx: &App) -> bool {
        let before = settings.clone();
        if let Ok(v) = self.bpm.read(cx).text().trim().parse::<f64>()
            && v.is_finite()
            && v > 0.0
        {
            settings.insert("bpm".into(), clean_num_json(v));
        }
        if let Ok(v) = self.offset.read(cx).text().trim().parse::<f64>()
            && v.is_finite()
        {
            settings.insert("offset".into(), clean_num_json(v));
        }
        if let Ok(v) = self.countdown_ticks.read(cx).text().trim().parse::<i64>()
            && v >= 0
        {
            settings.insert("countdown_ticks".into(), json!(v));
        }
        settings.insert(
            "separate_countdown_time".into(),
            json!(self.separate_countdown_time),
        );
        if let (Ok(px), Ok(py)) = (
            self.position_x.read(cx).text().trim().parse::<f64>(),
            self.position_y.read(cx).text().trim().parse::<f64>(),
        ) && px.is_finite()
            && py.is_finite()
        {
            settings.insert(
                "position".into(),
                Value::Array(vec![clean_num_json(px), clean_num_json(py)]),
            );
        }
        settings.insert("pulse_on_floor".into(), json!(self.pulse_on_floor));
        if let Ok(v) = self.rotation.read(cx).text().trim().parse::<f64>()
            && v.is_finite()
        {
            settings.insert("rotation".into(), clean_num_json(v));
        }
        if let Ok(v) = self.zoom.read(cx).text().trim().parse::<f64>()
            && v.is_finite()
            && v > 0.0
        {
            settings.insert("zoom".into(), clean_num_json(v));
        }
        *settings != before
    }

    pub fn apply_to(&self, meta: &mut ProjectMetadata, cx: &App) -> bool {
        let title = self.title.read(cx).text().trim().to_owned();
        let artist = self.artist.read(cx).text().trim().to_owned();
        let charter = self.charter.read(cx).text().trim().to_owned();
        let difficulty = self.difficulty.read(cx).text().trim().to_owned();
        let world = self.selected_world.trim().to_owned();
        let tags = parse_tags(self.tags.read(cx).text());
        let description = self.description.read(cx).text().trim().to_owned();

        let changed = meta.title != title
            || meta.artist != artist
            || meta.charter != charter
            || meta.difficulty != difficulty
            || meta.world != world
            || meta.tags != tags
            || meta.description != description
            || meta.beat_sound != self.beat_sound;

        if changed {
            meta.title = title;
            meta.artist = artist;
            meta.charter = charter;
            meta.difficulty = difficulty;
            meta.world = world;
            meta.tags = tags;
            meta.description = description;
            meta.beat_sound = self.beat_sound;
            meta.touch();
        }
        changed
    }
}

impl Editor {
    fn beat_sound_selector(&self, form: &MetadataForm, cx: &mut Context<Self>) -> Div {
        let trigger = div()
            .id("meta-beat-sound")
            .track_focus(&form.beat_sound_focus)
            .flex()
            .items_center()
            .justify_between()
            .h(ui(30.0))
            .px(ui(8.0))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(rgb(if form.beat_sound_menu_open {
                theme::BLUE_TRACK
            } else {
                theme::DIVIDER
            }))
            .bg(rgb(theme::CANVAS))
            .text_color(rgb(theme::BRIGHT))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme::HOVER)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|editor, _, window, cx| {
                if let Some(form) = &mut editor.metadata_form {
                    window.focus(&form.beat_sound_focus);
                    form.beat_sound_menu_open = !form.beat_sound_menu_open;
                    form.world_dropdown_open = false;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|editor, event: &KeyDownEvent, window, cx| {
                let Some(form) = &mut editor.metadata_form else {
                    return;
                };
                if event.keystroke.modifiers.modified() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "enter" | "space" => {
                        if !event.is_held {
                            form.beat_sound_menu_open = !form.beat_sound_menu_open;
                            form.world_dropdown_open = false;
                        }
                    }
                    key @ ("up" | "down") => {
                        let sounds = BeatSound::OPTIONS;
                        let index = sounds
                            .iter()
                            .position(|&sound| sound == form.beat_sound)
                            .unwrap_or(0);
                        let next = if key == "up" {
                            (index + sounds.len() - 1) % sounds.len()
                        } else {
                            (index + 1) % sounds.len()
                        };
                        form.beat_sound = sounds[next];
                        form.beat_sound_menu_open = true;
                        form.world_dropdown_open = false;
                    }
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
            .child(div().truncate().child(form.beat_sound.label()))
            .child(icon("chevron-down", 10.5, theme::MUTED));

        let mut wrap = div().relative().child(trigger);
        if form.beat_sound_menu_open {
            let mut list = div()
                .flex()
                .flex_col()
                .gap(ui(2.0))
                .p(ui(4.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(theme::DIVIDER))
                .bg(rgb(theme::CARD))
                .shadow_lg()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation());

            for (index, sound) in BeatSound::OPTIONS.into_iter().enumerate() {
                let selected = sound == form.beat_sound;
                list = list.child(
                    div()
                        .id(("beat-sound-option", index))
                        .flex()
                        .items_center()
                        .rounded(ui(4.0))
                        .when(selected, |row| row.bg(tone(theme::BLUE, 0.16)))
                        .child(
                            div()
                                .id("select-beat-sound")
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .h(ui(26.0))
                                .items_center()
                                .gap(ui(4.0))
                                .px(ui(4.0))
                                .rounded(ui(4.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(theme::HOVER)))
                                .on_click(cx.listener(move |editor, _, window, cx| {
                                    if let Some(form) = &mut editor.metadata_form {
                                        form.beat_sound = sound;
                                        form.beat_sound_menu_open = false;
                                        window.focus(&form.beat_sound_focus);
                                        cx.notify();
                                    }
                                }))
                                .when(selected, |row| {
                                    row.child(icon("check", 10.0, theme::BLUE_TEXT))
                                })
                                .child(div().truncate().child(sound.label())),
                        )
                        .when(sound != BeatSound::Off, |row| {
                            row.child(
                                button(
                                    "preview-beat-sound",
                                    None,
                                    Some("volume"),
                                    ButtonStyle::Flat,
                                    true,
                                    cx.listener(move |editor, _, _, _| {
                                        editor.audio.hit(sound, true);
                                    }),
                                )
                                .w(ui(22.0))
                                .h(ui(22.0))
                                .tooltip(tooltip("试听", None)),
                            )
                        }),
                );
            }
            wrap = wrap.child(
                deferred(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .right_0()
                        .mt(ui(4.0))
                        .child(list),
                )
                .with_priority(1),
            );
        }

        div()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_col()
            .gap(ui(5.0))
            .child(
                div()
                    .text_size(ui(11.5))
                    .text_color(rgb(theme::MUTED))
                    .child("打拍声"),
            )
            .child(wrap)
    }

    pub(super) fn metadata_modal_overlay(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let form = self.metadata_form.as_ref()?;
        if self.is_reloading() {
            return None;
        }
        let can_edit_assets = self.job.is_none();
        let audio_meta = self.project_meta.audio.as_ref();
        let cover_meta = self.project_meta.cover.as_ref();
        let format_version = self.project_meta.format_version;
        let audio_summary = match audio_meta {
            Some(audio) => {
                let format = if audio.format.is_empty() {
                    "RAW".to_owned()
                } else {
                    audio.format.to_ascii_uppercase()
                };
                let hash_short: String = audio.sha256.chars().take(12).collect();
                (
                    audio.filename.clone(),
                    format!("{format} · {} · #{hash_short}", format_bytes(audio.size)),
                    true,
                )
            }
            None => (
                "未嵌入原曲音频".to_owned(),
                "点击右侧按钮导入，或直接拖入 .ogg / .wav / .mp3 / .flac".to_owned(),
                false,
            ),
        };
        let cover_summary = match cover_meta {
            Some(cover) => {
                let format = if cover.format.is_empty() {
                    "PNG".to_owned()
                } else {
                    cover.format.to_ascii_uppercase()
                };
                let dims = if cover.width > 0 && cover.height > 0 {
                    format!("{}×{} · ", cover.width, cover.height)
                } else {
                    String::new()
                };
                let hash_short: String = cover.sha256.chars().take(12).collect();
                (
                    cover.filename.clone(),
                    format!("{format} · {dims}{} · #{hash_short}", format_bytes(cover.size)),
                    true,
                )
            }
            None => (
                "未嵌入选曲封面".to_owned(),
                "点击右侧按钮导入，或直接拖入 .png 封面图片".to_owned(),
                false,
            ),
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(ui(16.0))
            .py(ui(12.0))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(8.0))
                    .child(icon("edit", 14.0, theme::BLUE_TEXT))
                    .child(
                        div()
                            .text_size(ui(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::BRIGHT))
                            .child("工程信息"),
                    )
                    .child(
                        div()
                            .px(ui(6.0))
                            .py(ui(1.0))
                            .rounded(ui(4.0))
                            .bg(tone(theme::BLUE, 0.16))
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .text_color(rgb(theme::BLUE_TEXT))
                            .child(format!(".adrb v{format_version}")),
                    ),
            )
            .child(button(
                "metadata-close",
                None,
                Some("close"),
                ButtonStyle::Flat,
                true,
                cx.listener(|editor, _, window, cx| editor.close_metadata_modal(window, cx)),
            ));

        let world_selected = !form.selected_world.trim().is_empty();
        let world_label = if world_selected {
            resolve_world_display_name(&form.selected_world, &form.worlds)
        } else {
            "选择放入的世界（读取自 worlds.py）".to_owned()
        };
        let mut dropdown_wrap = div().relative().flex_1().min_w_0().child(
            div()
                .id("meta-world-trigger")
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(8.0))
                .h(ui(30.0))
                .w_full()
                .px(ui(9.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(if form.world_dropdown_open {
                    theme::BLUE_TRACK
                } else {
                    theme::DIVIDER
                }))
                .bg(rgb(theme::CANVAS))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme::HOVER)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|editor, _, _, cx| {
                    if let Some(form) = &mut editor.metadata_form {
                        form.world_dropdown_open = !form.world_dropdown_open;
                        form.beat_sound_menu_open = false;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .truncate()
                        .text_size(ui(12.5))
                        .text_color(rgb(if world_selected {
                            theme::BRIGHT
                        } else {
                            theme::MUTED
                        }))
                        .child(world_label),
                )
                .child(
                    icon(
                        "chevron-down",
                        11.5,
                        if form.world_dropdown_open {
                            theme::BRIGHT
                        } else {
                            theme::MUTED
                        },
                    )
                    .when(form.world_dropdown_open, |chevron| {
                        chevron.with_transformation(Transformation::rotate(radians(
                            std::f32::consts::PI,
                        )))
                    }),
                ),
        );

        if form.world_dropdown_open {
            let mut list = div()
                .id("meta-world-dropdown")
                .flex()
                .flex_col()
                .max_h(ui(168.0))
                .overflow_y_scroll()
                .p(ui(4.0))
                .gap(ui(2.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(theme::DIVIDER))
                .bg(rgb(theme::CARD))
                .shadow_lg()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation());

            if form.worlds.is_empty() {
                list = list.child(
                    div()
                        .px(ui(8.0))
                        .py(ui(8.0))
                        .text_size(ui(11.5))
                        .text_color(rgb(theme::MUTED))
                        .child("未读取到 worlds.py 中的世界配置"),
                );
            } else {
                let none_selected = form.selected_world.trim().is_empty();
                list = list.child(
                    div()
                        .id("meta-world-opt-none")
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(ui(8.0))
                        .px(ui(8.0))
                        .py(ui(5.0))
                        .rounded(ui(4.0))
                        .cursor_pointer()
                        .when(none_selected, |item| item.bg(tone(theme::BLUE, 0.16)))
                        .hover(|s| s.bg(rgb(theme::HOVER)))
                        .on_click(cx.listener(|editor, _, _, cx| {
                            if let Some(form) = &mut editor.metadata_form {
                                form.selected_world.clear();
                                form.world_dropdown_open = false;
                                cx.notify();
                            }
                        }))
                        .child(
                            div()
                                .text_size(ui(12.0))
                                .text_color(rgb(theme::MUTED))
                                .child("未指定世界"),
                        )
                        .when(none_selected, |item| {
                            item.child(icon("check", 12.0, theme::BLUE_TEXT))
                        }),
                );

                for (idx, world) in form.worlds.iter().enumerate() {
                    let is_selected = form.selected_world == world.id;
                    let target_id = world.id.clone();
                    list = list.child(
                        div()
                            .id(("meta-world-opt", idx))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(ui(8.0))
                            .px(ui(8.0))
                            .py(ui(5.5))
                            .rounded(ui(4.0))
                            .cursor_pointer()
                            .when(is_selected, |item| item.bg(tone(theme::BLUE, 0.20)))
                            .hover(move |s| {
                                s.bg(if is_selected {
                                    tone(theme::BLUE, 0.28)
                                } else {
                                    rgb(theme::HOVER).into()
                                })
                            })
                            .on_click(cx.listener(move |editor, _, _, cx| {
                                if let Some(form) = &mut editor.metadata_form {
                                    form.selected_world = target_id.clone();
                                    form.world_dropdown_open = false;
                                    cx.notify();
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(ui(8.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(ui(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(if is_selected {
                                                theme::BRIGHT
                                            } else {
                                                theme::TEXT
                                            }))
                                            .child(world.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .font_family(theme::MONO)
                                            .text_size(ui(10.0))
                                            .text_color(rgb(theme::MUTED))
                                            .child(format!("{} · {} 首", world.id, world.charts.len())),
                                    ),
                            )
                            .when(is_selected, |item| {
                                item.child(icon("check", 12.0, theme::BLUE_TEXT))
                            }),
                    );
                }
            }
            dropdown_wrap = dropdown_wrap.child(
                deferred(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .right_0()
                        .mt(ui(4.0))
                        .child(list),
                )
                .with_priority(1),
            );
        }

        let world_selector = div()
            .flex()
            .flex_col()
            .gap(ui(5.0))
            .child(
                div()
                    .text_size(ui(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::MUTED))
                    .child("世界"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(6.0))
                    .child(dropdown_wrap)
                    .child(
                        button(
                            "meta-world-add",
                            Some("添加"),
                            Some("plus"),
                            ButtonStyle::Outline,
                            true,
                            cx.listener(|editor, _, window, cx| {
                                editor.open_add_world_dialog(window, cx)
                            }),
                        )
                        .h(ui(30.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    ),
            );

        let toggle_chip = |id: &'static str,
                           label: &'static str,
                           checked: bool,
                           on_click: Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_between()
                .gap(ui(8.0))
                .px(ui(10.0))
                .h(ui(30.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(theme::BORDER))
                .bg(rgb(theme::CANVAS))
                .child(
                    div()
                        .text_size(ui(12.0))
                        .text_color(rgb(theme::TEXT))
                        .child(label),
                )
                .child(
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .h(ui(20.0))
                        .px(ui(8.0))
                        .rounded(ui(4.0))
                        .border_1()
                        .border_color(if checked {
                            tone(theme::BLUE, 0.72)
                        } else {
                            rgb(theme::DIVIDER).into()
                        })
                        .bg(if checked {
                            tone(theme::BLUE, 0.25)
                        } else {
                            rgb(theme::CARD).into()
                        })
                        .text_size(ui(11.0))
                        .text_color(rgb(if checked {
                            theme::BRIGHT
                        } else {
                            theme::MUTED
                        }))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(theme::HOVER)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(move |event, window, app| on_click(event, window, app))
                        .child(if checked { "开启" } else { "关闭" }),
                )
        };

        let chart_settings_section = div()
            .mt(ui(2.0))
            .pt(ui(10.0))
            .border_t_1()
            .border_color(rgb(theme::BORDER))
            .flex()
            .flex_col()
            .gap(ui(9.0))
            .child(
                div()
                    .text_size(ui(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::MUTED))
                    .child("谱面设置"),
            )
            .child(
                div()
                    .flex()
                    .gap(ui(10.0))
                    .child(div().flex_1().min_w_0().child(field_block("BPM", form.bpm.clone())))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field_block("偏移 (ms)", form.offset.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field_block("倒计时拍数", form.countdown_ticks.clone())),
                    )
                    .child(self.beat_sound_selector(form, cx)),
            )
            .child(
                div()
                    .flex()
                    .gap(ui(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field_block("镜头 X", form.position_x.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field_block("镜头 Y", form.position_y.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field_block("镜头旋转", form.rotation.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(field_block("镜头缩放", form.zoom.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(ui(10.0))
                    .child(toggle_chip(
                        "meta-separate-countdown",
                        "独立倒计时",
                        form.separate_countdown_time,
                        Box::new(cx.listener(|editor, _, _, cx| {
                            if let Some(form) = &mut editor.metadata_form {
                                form.separate_countdown_time = !form.separate_countdown_time;
                                cx.notify();
                            }
                        })),
                    ))
                    .child(toggle_chip(
                        "meta-pulse-on-floor",
                        "落砖脉冲",
                        form.pulse_on_floor,
                        Box::new(cx.listener(|editor, _, _, cx| {
                            if let Some(form) = &mut editor.metadata_form {
                                form.pulse_on_floor = !form.pulse_on_floor;
                                cx.notify();
                            }
                        })),
                    )),
            );

        let fields = div()
            .id("metadata-modal-fields")
            .flex()
            .flex_col()
            .gap(ui(11.0))
            .max_h(ui(520.0))
            .overflow_y_scroll()
            .px(ui(16.0))
            .py(ui(14.0))
            .child(field_block("曲名", form.title.clone()))
            .child(
                div()
                    .flex()
                    .gap(ui(10.0))
                    .child(div().flex_1().min_w_0().child(field_block("曲师", form.artist.clone())))
                    .child(div().flex_1().min_w_0().child(field_block("谱师", form.charter.clone()))),
            )
            .child(
                div()
                    .flex()
                    .gap(ui(10.0))
                    .child(div().w(ui(148.0)).flex_shrink_0().child(field_block("难度", form.difficulty.clone())))
                    .child(div().flex_1().min_w_0().child(field_block("标签", form.tags.clone()))),
            )
            .child(world_selector)
            .child(field_block("简介", form.description.clone()))
            .child(chart_settings_section)
            .child(
                div()
                    .mt(ui(2.0))
                    .flex()
                    .flex_col()
                    .gap(ui(6.0))
                    .child(
                        div()
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(theme::MUTED))
                            .child("内嵌完整原曲音频"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(ui(10.0))
                            .px(ui(10.0))
                            .py(ui(8.0))
                            .rounded(px(theme::RADIUS))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .bg(rgb(theme::CANVAS))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(ui(8.0))
                                    .child(icon(
                                        "music",
                                        14.0,
                                        if audio_summary.2 {
                                            theme::BLUE_TEXT
                                        } else {
                                            theme::MUTED
                                        },
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_1()
                                            .min_w_0()
                                            .flex_col()
                                            .gap(ui(1.0))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(ui(12.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(if audio_summary.2 {
                                                        theme::BRIGHT
                                                    } else {
                                                        theme::MUTED
                                                    }))
                                                    .child(audio_summary.0),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font_family(theme::MONO)
                                                    .text_size(ui(10.5))
                                                    .text_color(rgb(theme::MUTED))
                                                    .child(audio_summary.1),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(ui(6.0))
                                    .child(button(
                                        "modal-import-audio",
                                        Some(if audio_summary.2 { "更换" } else { "导入" }),
                                        Some("music"),
                                        ButtonStyle::Outline,
                                        can_edit_assets,
                                        cx.listener(|editor, _, window, cx| {
                                            editor.import_audio_dialog(window, cx)
                                        }),
                                    ))
                                    .when(audio_summary.2, |row| {
                                        row.child(button(
                                            "modal-remove-audio",
                                            None,
                                            Some("trash"),
                                            ButtonStyle::Outline,
                                            can_edit_assets,
                                            cx.listener(|editor, _, _, cx| editor.remove_audio(cx)),
                                        ))
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(ui(2.0))
                    .flex()
                    .flex_col()
                    .gap(ui(6.0))
                    .child(
                        div()
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(theme::MUTED))
                            .child("内嵌选曲封面"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(ui(10.0))
                            .px(ui(10.0))
                            .py(ui(8.0))
                            .rounded(px(theme::RADIUS))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .bg(rgb(theme::CANVAS))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(ui(8.0))
                                    .child(icon(
                                        "image",
                                        14.0,
                                        if cover_summary.2 {
                                            theme::BLUE_TEXT
                                        } else {
                                            theme::MUTED
                                        },
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_1()
                                            .min_w_0()
                                            .flex_col()
                                            .gap(ui(1.0))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(ui(12.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(if cover_summary.2 {
                                                        theme::BRIGHT
                                                    } else {
                                                        theme::MUTED
                                                    }))
                                                    .child(cover_summary.0),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font_family(theme::MONO)
                                                    .text_size(ui(10.5))
                                                    .text_color(rgb(theme::MUTED))
                                                    .child(cover_summary.1),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(ui(6.0))
                                    .child(button(
                                        "modal-import-cover",
                                        Some(if cover_summary.2 { "更换" } else { "导入" }),
                                        Some("image"),
                                        ButtonStyle::Outline,
                                        can_edit_assets,
                                        cx.listener(|editor, _, window, cx| {
                                            editor.import_cover_dialog(window, cx)
                                        }),
                                    ))
                                    .when(cover_summary.2, |row| {
                                        row.child(button(
                                            "modal-remove-cover",
                                            None,
                                            Some("trash"),
                                            ButtonStyle::Outline,
                                            can_edit_assets,
                                            cx.listener(|editor, _, _, cx| editor.remove_cover(cx)),
                                        ))
                                    }),
                            ),
                    ),
            );

        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(ui(8.0))
            .px(ui(16.0))
            .py(ui(11.0))
            .border_t_1()
            .border_color(rgb(theme::BORDER))
            .child(button(
                "metadata-cancel",
                Some("取消"),
                None,
                ButtonStyle::Outline,
                true,
                cx.listener(|editor, _, window, cx| editor.close_metadata_modal(window, cx)),
            ))
            .child(button(
                "metadata-apply",
                Some("应用"),
                Some("check"),
                ButtonStyle::Primary,
                true,
                cx.listener(|editor, _, window, cx| editor.commit_metadata_modal(window, cx)),
            ));

        let panel = div()
            .id("metadata-modal-panel")
            .w(px(scaled(496.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .rounded(px(scaled(8.0)))
            .border_1()
            .border_color(rgb(theme::DIVIDER))
            .bg(rgb(theme::CARD))
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|editor, _, _, cx| {
                    if let Some(form) = &mut editor.metadata_form
                        && (form.world_dropdown_open || form.beat_sound_menu_open)
                    {
                        form.world_dropdown_open = false;
                        form.beat_sound_menu_open = false;
                        cx.notify();
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(header)
            .child(fields)
            .child(footer);

        let add_world_dialog_overlay = form
            .add_world_dialog
            .as_ref()
            .map(|dialog| render_add_world_dialog_overlay(dialog, cx));

        Some(
            div()
                .id("metadata-modal-backdrop")
                .absolute()
                .inset_0()
                .bg(tone(theme::CANVAS, 0.72))
                .flex()
                .items_center()
                .justify_center()
                .p(ui(16.0))
                .occlude()
                .capture_key_down(cx.listener(|editor, event: &KeyDownEvent, window, cx| {
                    let modifiers = event.keystroke.modifiers;
                    if event.keystroke.key == "tab"
                        && !modifiers.control
                        && !modifiers.platform
                        && !modifiers.alt
                        && let Some(form) = editor.metadata_form.as_ref()
                    {
                        if let Some(dialog) = form.add_world_dialog.as_ref() {
                            if !dialog.is_composing(cx) {
                                dialog.cycle_focus(modifiers.shift, window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                            }
                        } else if !form.is_composing(cx) {
                            form.cycle_focus(modifiers.shift, window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|editor, _, window, cx| {
                        editor.close_metadata_modal(window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(panel)
                .when_some(add_world_dialog_overlay, |backdrop, dialog| {
                    backdrop.child(dialog)
                }),
        )
    }
}

pub(super) fn render_add_world_dialog_overlay(
    dialog: &AddWorldDialog,
    cx: &mut Context<Editor>,
) -> Stateful<Div> {
    let dialog_header = div()
        .flex()
        .items_center()
        .justify_between()
        .px(ui(16.0))
        .py(ui(12.0))
        .border_b_1()
        .border_color(rgb(theme::BORDER))
        .child(
            div()
                .flex()
                .items_center()
                .gap(ui(8.0))
                .child(icon("plus", 14.0, theme::BLUE_TEXT))
                .child(
                    div()
                        .text_size(ui(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(theme::BRIGHT))
                        .child("添加世界"),
                ),
        )
        .child(button(
            "add-world-close",
            None,
            Some("close"),
            ButtonStyle::Flat,
            true,
            cx.listener(|editor, _, window, cx| editor.close_add_world_dialog(window, cx)),
        ));

    let dialog_body = div()
        .flex()
        .flex_col()
        .gap(ui(11.0))
        .px(ui(16.0))
        .py(ui(14.0))
        .child(field_block("世界名称", dialog.name.clone()))
        .child(field_block("世界 ID", dialog.id.clone()))
        .child(
            div()
                .text_size(ui(11.0))
                .text_color(rgb(theme::MUTED))
                .child("将自动写入 src/bp/adrb_scripts/common/worlds.py"),
        )
        .when_some(dialog.error.clone(), |body, err| {
            body.child(
                div()
                    .px(ui(10.0))
                    .py(ui(7.0))
                    .rounded(px(theme::RADIUS))
                    .border_1()
                    .border_color(tone(theme::ERROR, 0.4))
                    .bg(tone(theme::ERROR, 0.10))
                    .text_size(ui(11.5))
                    .text_color(rgb(theme::ERROR))
                    .child(err),
            )
        });

    let dialog_footer = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(ui(8.0))
        .px(ui(16.0))
        .py(ui(11.0))
        .border_t_1()
        .border_color(rgb(theme::BORDER))
        .child(button(
            "add-world-cancel",
            Some("取消"),
            None,
            ButtonStyle::Outline,
            true,
            cx.listener(|editor, _, window, cx| editor.close_add_world_dialog(window, cx)),
        ))
        .child(button(
            "add-world-confirm",
            Some("添加"),
            Some("check"),
            ButtonStyle::Primary,
            true,
            cx.listener(|editor, _, window, cx| editor.commit_add_world_dialog(window, cx)),
        ));

    let dialog_panel = div()
        .id("add-world-modal-panel")
        .w(px(scaled(380.0)))
        .max_w_full()
        .flex()
        .flex_col()
        .rounded(px(scaled(8.0)))
        .border_1()
        .border_color(rgb(theme::DIVIDER))
        .bg(rgb(theme::CARD))
        .shadow_lg()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(dialog_header)
        .child(dialog_body)
        .child(dialog_footer);

    div()
        .id("add-world-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(tone(theme::CANVAS, 0.56))
        .flex()
        .items_center()
        .justify_center()
        .p(ui(16.0))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|editor, _, window, cx| {
                editor.close_add_world_dialog(window, cx);
                cx.stop_propagation();
            }),
        )
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(dialog_panel)
}

fn setting_f64(settings: Option<&Map<String, Value>>, key: &str, default: f64) -> f64 {
    settings
        .and_then(|s| s.get(key))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn setting_i64(settings: Option<&Map<String, Value>>, key: &str, default: i64) -> i64 {
    settings
        .and_then(|s| s.get(key))
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
        .unwrap_or(default)
}

fn setting_bool(settings: Option<&Map<String, Value>>, key: &str, default: bool) -> bool {
    settings
        .and_then(|s| s.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

fn setting_vec2(
    settings: Option<&Map<String, Value>>,
    key: &str,
    default: (f64, f64),
) -> (f64, f64) {
    settings
        .and_then(|s| s.get(key))
        .and_then(Value::as_array)
        .filter(|arr| arr.len() >= 2)
        .and_then(|arr| Some((arr[0].as_f64()?, arr[1].as_f64()?)))
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .unwrap_or(default)
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn clean_num_json(v: f64) -> Value {
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e12 {
        json!(v.round() as i64)
    } else {
        json!((v * 1000.0).round() / 1000.0)
    }
}

fn field_block(label: &'static str, input: Entity<TextField>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(ui(5.0))
        .child(
            div()
                .text_size(ui(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
        .child(input)
}

pub(super) fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let size = bytes as f64;
    if size >= MB {
        format!("{:.2} MB", size / MB)
    } else if size >= KB {
        format!("{:.1} KB", size / KB)
    } else {
        format!("{bytes} B")
    }
}
