use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, MouseButton, Stateful, Window, div,
    prelude::*, px, rgb,
};

use super::{
    Editor,
    text_field::TextField,
    view::{ButtonStyle, button},
};
use crate::{
    project::{ProjectMetadata, parse_tags},
    theme::{self, icon, scaled, tone, ui},
};

pub(super) struct MetadataForm {
    pub title: Entity<TextField>,
    pub artist: Entity<TextField>,
    pub charter: Entity<TextField>,
    pub difficulty: Entity<TextField>,
    pub tags: Entity<TextField>,
    pub description: Entity<TextField>,
}

impl MetadataForm {
    pub fn open(meta: &ProjectMetadata, window: &mut Window, cx: &mut Context<Editor>) -> Self {
        let title = cx.new(|cx| TextField::new(meta.title.clone(), "输入曲名", cx));
        let artist = cx.new(|cx| TextField::new(meta.artist.clone(), "输入曲师", cx));
        let charter = cx.new(|cx| TextField::new(meta.charter.clone(), "输入谱师", cx));
        let difficulty = cx.new(|cx| TextField::new(meta.difficulty.clone(), "例如 Lv.8 / Hard", cx));
        let tags = cx.new(|cx| TextField::new(meta.tags_text(), "多个标签用逗号分隔", cx));
        let description = cx.new(|cx| TextField::new(meta.description.clone(), "谱面简介或备注", cx));
        window.focus(title.read(cx).focus_handle());
        Self {
            title,
            artist,
            charter,
            difficulty,
            tags,
            description,
        }
    }

    pub fn is_composing(&self, cx: &App) -> bool {
        self.fields()
            .into_iter()
            .any(|field| field.read(cx).is_composing())
    }

    pub fn cycle_focus(&self, reverse: bool, window: &mut Window, cx: &App) {
        let fields = self.fields();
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

    fn fields(&self) -> [&Entity<TextField>; 6] {
        [
            &self.title,
            &self.artist,
            &self.charter,
            &self.difficulty,
            &self.tags,
            &self.description,
        ]
    }

    pub fn apply_to(&self, meta: &mut ProjectMetadata, cx: &App) -> bool {
        let title = self.title.read(cx).text().trim().to_owned();
        let artist = self.artist.read(cx).text().trim().to_owned();
        let charter = self.charter.read(cx).text().trim().to_owned();
        let difficulty = self.difficulty.read(cx).text().trim().to_owned();
        let tags = parse_tags(self.tags.read(cx).text());
        let description = self.description.read(cx).text().trim().to_owned();

        let changed = meta.title != title
            || meta.artist != artist
            || meta.charter != charter
            || meta.difficulty != difficulty
            || meta.tags != tags
            || meta.description != description;

        if changed {
            meta.title = title;
            meta.artist = artist;
            meta.charter = charter;
            meta.difficulty = difficulty;
            meta.tags = tags;
            meta.description = description;
            meta.touch();
        }
        changed
    }
}

impl Editor {
    pub(super) fn metadata_modal_overlay(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let form = self.metadata_form.as_ref()?;
        if self.is_reloading() {
            return None;
        }
        let can_edit_audio = self.job.is_none();
        let audio_meta = self.project_meta.audio.as_ref();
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

        let fields = div()
            .flex()
            .flex_col()
            .gap(ui(11.0))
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
            .child(field_block("简介", form.description.clone()))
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
                                        can_edit_audio,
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
                                            can_edit_audio,
                                            cx.listener(|editor, _, _, cx| editor.remove_audio(cx)),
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
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(header)
            .child(fields)
            .child(footer);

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
                        && !form.is_composing(cx)
                    {
                        form.cycle_focus(modifiers.shift, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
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
                .child(panel),
        )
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
