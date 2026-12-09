use std::{fmt::Write as _, fs, path::Path, sync::Arc};

use sha2::{Digest, Sha256};

const TEXT_EXTENSIONS: &[&str] = &["py", "h", "json", "glsl", "fragment", "vertex", "txt", "md"];
const MAX_LCS_CELLS: usize = 2_000_000;
const DIFF_CONTEXT_LINES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtifactStatus {
    Added,
    Modified,
    Removed,
    Unchanged,
}

impl ArtifactStatus {
    fn sort_rank(self) -> u8 {
        match self {
            Self::Added => 0,
            Self::Modified => 1,
            Self::Removed => 2,
            Self::Unchanged => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLineKind {
    Hunk,
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BinaryMedia {
    Image {
        old_png: Option<Arc<Vec<u8>>>,
        new_png: Option<Arc<Vec<u8>>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArtifactDetail {
    TextDiff {
        added_lines: usize,
        removed_lines: usize,
        total_lines: usize,
        lines: Arc<Vec<DiffLine>>,
    },
    TextPreview {
        total_lines: usize,
        lines: Arc<Vec<String>>,
    },
    Binary {
        old_size: Option<u64>,
        new_size: Option<u64>,
        old_sha256: Option<String>,
        new_sha256: Option<String>,
        old_dimensions: Option<(u32, u32)>,
        new_dimensions: Option<(u32, u32)>,
        planned_note: Option<String>,
        media: Option<BinaryMedia>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildArtifact {
    pub path: String,
    pub category: &'static str,
    pub status: ArtifactStatus,
    pub old_size: Option<u64>,
    pub new_size: Option<u64>,
    pub detail: ArtifactDetail,
}

pub fn inspect_staged_artifact(rel: &Path, old_file: &Path, new_file: &Path) -> BuildArtifact {
    let path = normalize_rel_path(rel);
    let category = classify_category(&path);
    let new_bytes = fs::read(new_file).unwrap_or_default();
    let old_bytes = fs::read(old_file).ok();

    let new_size = Some(new_bytes.len() as u64);
    let old_size = old_bytes.as_ref().map(|bytes| bytes.len() as u64);
    let status = match &old_bytes {
        None => ArtifactStatus::Added,
        Some(old) if old == &new_bytes => ArtifactStatus::Unchanged,
        Some(_) => ArtifactStatus::Modified,
    };

    let detail = if is_text_candidate(&path, &new_bytes)
        && old_bytes
            .as_ref()
            .is_none_or(|old| is_text_candidate(&path, old))
    {
        let new_text = String::from_utf8_lossy(&new_bytes);
        match status {
            ArtifactStatus::Added => build_single_side_text_diff(&new_text, true),
            ArtifactStatus::Unchanged => build_text_preview(&new_text),
            ArtifactStatus::Modified => {
                let old_text = String::from_utf8_lossy(old_bytes.as_deref().unwrap_or(&[]));
                build_unified_text_diff(&old_text, &new_text)
            }
            ArtifactStatus::Removed => unreachable!(),
        }
    } else {
        let is_png = has_extension(&path, "png");
        let old_sha = old_bytes.as_deref().map(sha256_short);
        let new_sha = sha256_short(&new_bytes);
        let old_dimensions = old_bytes
            .as_deref()
            .filter(|_| is_png)
            .and_then(parse_png_dimensions);
        let new_dimensions = if is_png {
            parse_png_dimensions(&new_bytes)
        } else {
            None
        };
        let media = if is_png {
            let new_arc = Arc::new(new_bytes);
            let old_png = if status == ArtifactStatus::Modified {
                old_bytes.map(Arc::new)
            } else {
                None
            };
            Some(BinaryMedia::Image {
                old_png,
                new_png: Some(new_arc),
            })
        } else {
            None
        };
        ArtifactDetail::Binary {
            old_size,
            new_size,
            old_sha256: old_sha,
            new_sha256: Some(new_sha),
            old_dimensions,
            new_dimensions,
            planned_note: None,
            media,
        }
    };

    BuildArtifact {
        path,
        category,
        status,
        old_size,
        new_size,
        detail,
    }
}

pub fn inspect_planned_binary_artifact(
    rel: &Path,
    old_file: &Path,
    note: impl Into<String>,
) -> BuildArtifact {
    let path = normalize_rel_path(rel);
    let category = classify_category(&path);
    let old_bytes = fs::read(old_file).ok();
    let old_size = old_bytes.as_ref().map(|bytes| bytes.len() as u64);
    let status = if old_bytes.is_some() {
        ArtifactStatus::Modified
    } else {
        ArtifactStatus::Added
    };
    let is_png = has_extension(&path, "png");
    let old_sha = old_bytes.as_deref().map(sha256_short);
    let old_dimensions = old_bytes
        .as_deref()
        .filter(|_| is_png)
        .and_then(parse_png_dimensions);
    let media = if is_png {
        old_bytes.map(|bytes| BinaryMedia::Image {
            old_png: Some(Arc::new(bytes)),
            new_png: None,
        })
    } else {
        None
    };

    BuildArtifact {
        path,
        category,
        status,
        old_size,
        new_size: None,
        detail: ArtifactDetail::Binary {
            old_size,
            new_size: None,
            old_sha256: old_sha,
            new_sha256: None,
            old_dimensions,
            new_dimensions: None,
            planned_note: Some(note.into()),
            media,
        },
    }
}

pub fn inspect_removed_artifact(rel: &Path, old_file: &Path) -> BuildArtifact {
    let path = normalize_rel_path(rel);
    let category = classify_category(&path);
    let old_bytes = fs::read(old_file).unwrap_or_default();
    let old_size = Some(old_bytes.len() as u64);

    let detail = if is_text_candidate(&path, &old_bytes) {
        let old_text = String::from_utf8_lossy(&old_bytes);
        build_single_side_text_diff(&old_text, false)
    } else {
        let is_png = has_extension(&path, "png");
        let old_sha = sha256_short(&old_bytes);
        let old_dimensions = if is_png {
            parse_png_dimensions(&old_bytes)
        } else {
            None
        };
        let media = if is_png {
            Some(BinaryMedia::Image {
                old_png: Some(Arc::new(old_bytes)),
                new_png: None,
            })
        } else {
            None
        };
        ArtifactDetail::Binary {
            old_size,
            new_size: None,
            old_sha256: Some(old_sha),
            new_sha256: None,
            old_dimensions,
            new_dimensions: None,
            planned_note: None,
            media,
        }
    };

    BuildArtifact {
        path,
        category,
        status: ArtifactStatus::Removed,
        old_size,
        new_size: None,
        detail,
    }
}

pub fn sort_artifacts(artifacts: &mut [BuildArtifact]) {
    artifacts.sort_by(|a, b| {
        a.status
            .sort_rank()
            .cmp(&b.status.sort_rank())
            .then_with(|| category_sort_rank(a.category).cmp(&category_sort_rank(b.category)))
            .then_with(|| a.category.cmp(b.category))
            .then_with(|| a.path.cmp(&b.path))
    });
}

fn category_sort_rank(category: &str) -> u8 {
    match category {
        "谱面" => 0,
        "世界配置" => 1,
        "轨道图集" => 2,
        "字形" => 3,
        "着色器" => 4,
        "选曲封面" => 5,
        "原曲音频" => 6,
        "恢复音轨" => 7,
        "音效配置" => 8,
        "资源" => 9,
        _ => u8::MAX,
    }
}

fn normalize_rel_path(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

fn has_extension(path: &str, ext: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn is_text_candidate(path: &str, bytes: &[u8]) -> bool {
    let ext_ok = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| TEXT_EXTENSIONS.iter().any(|allowed| allowed.eq_ignore_ascii_case(e)));
    ext_ok && !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

fn classify_category(path: &str) -> &'static str {
    if path.starts_with("src/bp/adrb_scripts/lib/charts/") {
        "谱面"
    } else if path == "src/bp/adrb_scripts/common/worlds.py" {
        "世界配置"
    } else if path.starts_with("src/rp/shaders/glsl/adrb_track_layout")
        || path == "src/rp/textures/entity/adrb/track_data.png"
    {
        "轨道图集"
    } else if path.starts_with("src/rp/shaders/glsl/adrb_font_layout")
        || path == "src/rp/textures/entity/adrb/font_atlas.png"
        || path == "src/bp/adrb_scripts/modules/particle/ui/font_layout.py"
    {
        "字形"
    } else if path.starts_with("src/rp/shaders/") {
        "着色器"
    } else if path.starts_with("src/rp/textures/particle/adrb/song_cover/")
        || path.starts_with("src/rp/particles/adrb/song_cover/")
    {
        "选曲封面"
    } else if path.starts_with("assets/songs/") {
        "原曲音频"
    } else if path.starts_with("src/rp/sounds/adrb/") {
        "恢复音轨"
    } else if path == "src/rp/sounds/sound_definitions.json" {
        "音效配置"
    } else {
        "资源"
    }
}

fn split_lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    text.lines().map(str::to_owned).collect()
}

fn build_text_preview(text: &str) -> ArtifactDetail {
    let all_lines = split_lines(text);
    let total_lines = all_lines.len();
    ArtifactDetail::TextPreview {
        total_lines,
        lines: Arc::new(all_lines),
    }
}

fn build_single_side_text_diff(text: &str, added: bool) -> ArtifactDetail {
    let all_lines = split_lines(text);
    let total_lines = all_lines.len();

    let mut lines = Vec::with_capacity(total_lines + 1);
    if total_lines > 0 {
        let header = if added {
            format!("@@ -0,0 +1,{total_lines} @@")
        } else {
            format!("@@ -1,{total_lines} +0,0 @@")
        };
        lines.push(DiffLine {
            kind: DiffLineKind::Hunk,
            old_line: None,
            new_line: None,
            text: header,
        });
    }
    for (idx, line) in all_lines.into_iter().enumerate() {
        let line_no = idx + 1;
        lines.push(DiffLine {
            kind: if added {
                DiffLineKind::Added
            } else {
                DiffLineKind::Removed
            },
            old_line: (!added).then_some(line_no),
            new_line: added.then_some(line_no),
            text: line,
        });
    }

    ArtifactDetail::TextDiff {
        added_lines: if added { total_lines } else { 0 },
        removed_lines: if added { 0 } else { total_lines },
        total_lines,
        lines: Arc::new(lines),
    }
}

#[derive(Clone, Copy)]
enum DiffOp {
    Equal(usize, usize),
    Remove(usize),
    Insert(usize),
}

fn build_unified_text_diff(old_text: &str, new_text: &str) -> ArtifactDetail {
    let old_lines = split_lines(old_text);
    let new_lines = split_lines(new_text);
    let total_lines = new_lines.len();

    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }

    let mut suffix = 0usize;
    let remaining_min = old_lines.len().min(new_lines.len()) - prefix;
    while suffix < remaining_min
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_mid_end = old_lines.len() - suffix;
    let new_mid_end = new_lines.len() - suffix;
    let old_mid = &old_lines[prefix..old_mid_end];
    let new_mid = &new_lines[prefix..new_mid_end];

    let mut ops = Vec::with_capacity(old_lines.len() + new_lines.len());
    for i in 0..prefix {
        ops.push(DiffOp::Equal(i, i));
    }

    if old_mid.len().saturating_mul(new_mid.len()) <= MAX_LCS_CELLS {
        let m = old_mid.len();
        let n = new_mid.len();
        let cols = n + 1;
        let mut dp = vec![0u32; (m + 1) * cols];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * cols + j] = if old_mid[i] == new_mid[j] {
                    dp[(i + 1) * cols + (j + 1)] + 1
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < m && j < n {
            if old_mid[i] == new_mid[j] {
                ops.push(DiffOp::Equal(prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
                ops.push(DiffOp::Remove(prefix + i));
                i += 1;
            } else {
                ops.push(DiffOp::Insert(prefix + j));
                j += 1;
            }
        }
        while i < m {
            ops.push(DiffOp::Remove(prefix + i));
            i += 1;
        }
        while j < n {
            ops.push(DiffOp::Insert(prefix + j));
            j += 1;
        }
    } else {
        for i in prefix..old_mid_end {
            ops.push(DiffOp::Remove(i));
        }
        for j in prefix..new_mid_end {
            ops.push(DiffOp::Insert(j));
        }
    }

    for k in 0..suffix {
        ops.push(DiffOp::Equal(old_mid_end + k, new_mid_end + k));
    }

    let mut added_lines = 0usize;
    let mut removed_lines = 0usize;
    let mut change_indices = Vec::new();
    for (idx, op) in ops.iter().enumerate() {
        match op {
            DiffOp::Insert(_) => {
                added_lines += 1;
                change_indices.push(idx);
            }
            DiffOp::Remove(_) => {
                removed_lines += 1;
                change_indices.push(idx);
            }
            DiffOp::Equal(_, _) => {}
        }
    }

    let mut hunks: Vec<(usize, usize)> = Vec::new();
    for idx in change_indices {
        let start = idx.saturating_sub(DIFF_CONTEXT_LINES);
        let end = (idx + DIFF_CONTEXT_LINES + 1).min(ops.len());
        if let Some((_, prev_end)) = hunks.last_mut()
            && start <= *prev_end
        {
            *prev_end = (*prev_end).max(end);
        } else {
            hunks.push((start, end));
        }
    }

    let mut display_lines = Vec::new();

    for (hunk_start, hunk_end) in hunks {
        let slice = &ops[hunk_start..hunk_end];
        let mut old_count = 0usize;
        let mut new_count = 0usize;
        let mut old_start = None;
        let mut new_start = None;
        for &op in slice {
            match op {
                DiffOp::Equal(o, n) => {
                    old_start.get_or_insert(o + 1);
                    new_start.get_or_insert(n + 1);
                    old_count += 1;
                    new_count += 1;
                }
                DiffOp::Remove(o) => {
                    old_start.get_or_insert(o + 1);
                    old_count += 1;
                }
                DiffOp::Insert(n) => {
                    new_start.get_or_insert(n + 1);
                    new_count += 1;
                }
            }
        }
        let old_start = old_start.unwrap_or(0);
        let new_start = new_start.unwrap_or(0);
        display_lines.push(DiffLine {
            kind: DiffLineKind::Hunk,
            old_line: None,
            new_line: None,
            text: format!("@@ -{old_start},{old_count} +{new_start},{new_count} @@"),
        });
        for &op in slice {
            match op {
                DiffOp::Equal(o, n) => display_lines.push(DiffLine {
                    kind: DiffLineKind::Context,
                    old_line: Some(o + 1),
                    new_line: Some(n + 1),
                    text: old_lines[o].clone(),
                }),
                DiffOp::Remove(o) => display_lines.push(DiffLine {
                    kind: DiffLineKind::Removed,
                    old_line: Some(o + 1),
                    new_line: None,
                    text: old_lines[o].clone(),
                }),
                DiffOp::Insert(n) => display_lines.push(DiffLine {
                    kind: DiffLineKind::Added,
                    old_line: None,
                    new_line: Some(n + 1),
                    text: new_lines[n].clone(),
                }),
            }
        }
    }

    ArtifactDetail::TextDiff {
        added_lines,
        removed_lines,
        total_lines,
        lines: Arc::new(display_lines),
    }
}

fn sha256_short(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(12);
    for byte in &digest[..6] {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn parse_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[0..8] != PNG_SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use image::{Rgba, RgbaImage};
    use tempfile::tempdir;

    use super::{
        ArtifactDetail, ArtifactStatus, BinaryMedia, DiffLineKind, inspect_planned_binary_artifact,
        inspect_removed_artifact, inspect_staged_artifact, sort_artifacts,
    };

    #[test]
    fn computes_unified_diff_for_modified_added_and_unchanged_text() {
        let dir = tempdir().unwrap();
        let old_py = dir.path().join("old.py");
        let new_py = dir.path().join("new.py");

        fs::write(
            &old_py,
            "line1\nline2\nline3\nline4\nline5\nline6\nline7\nline8\nline9\n",
        )
        .unwrap();
        fs::write(
            &new_py,
            "line1\nline2\nline3_mod\nline4\nline5\nline6\nline7\nline8\nline8_extra\nline9\n",
        )
        .unwrap();

        let modified = inspect_staged_artifact(
            Path::new("src/bp/adrb_scripts/common/worlds.py"),
            &old_py,
            &new_py,
        );
        assert_eq!(modified.status, ArtifactStatus::Modified);
        assert_eq!(modified.category, "世界配置");
        match &modified.detail {
            ArtifactDetail::TextDiff {
                added_lines,
                removed_lines,
                lines,
                ..
            } => {
                assert_eq!(*added_lines, 2);
                assert_eq!(*removed_lines, 1);
                assert!(lines.iter().any(|l| l.kind == DiffLineKind::Hunk));
                assert!(
                    lines
                        .iter()
                        .any(|l| l.kind == DiffLineKind::Removed && l.text == "line3")
                );
                assert!(
                    lines
                        .iter()
                        .any(|l| l.kind == DiffLineKind::Added && l.text == "line3_mod")
                );
                assert!(
                    lines
                        .iter()
                        .any(|l| l.kind == DiffLineKind::Added && l.text == "line8_extra")
                );
            }
            other => panic!("unexpected detail: {other:?}"),
        }

        let added = inspect_staged_artifact(
            Path::new("src/bp/adrb_scripts/lib/charts/demo.py"),
            &dir.path().join("missing.py"),
            &new_py,
        );
        assert_eq!(added.status, ArtifactStatus::Added);
        assert_eq!(added.category, "谱面");
        assert!(matches!(
            added.detail,
            ArtifactDetail::TextDiff {
                added_lines: 10,
                removed_lines: 0,
                ..
            }
        ));

        let unchanged = inspect_staged_artifact(
            Path::new("src/rp/shaders/glsl/adrb_backgrounds.h"),
            &new_py,
            &new_py,
        );
        assert_eq!(unchanged.status, ArtifactStatus::Unchanged);
        assert_eq!(unchanged.category, "着色器");
        assert!(matches!(
            unchanged.detail,
            ArtifactDetail::TextPreview { total_lines: 10, .. }
        ));
    }

    #[test]
    fn handles_large_diff_fallback_and_binary_png_metadata() {
        let dir = tempdir().unwrap();
        let old_big = dir.path().join("old_big.txt");
        let new_big = dir.path().join("new_big.txt");
        let old_body: String = (0..1500).map(|i| format!("old_{i}\n")).collect();
        let new_body: String = (0..1500).map(|i| format!("new_{i}\n")).collect();
        fs::write(&old_big, old_body).unwrap();
        fs::write(&new_big, new_body).unwrap();

        let big = inspect_staged_artifact(Path::new("big.txt"), &old_big, &new_big);
        assert_eq!(big.status, ArtifactStatus::Modified);
        match big.detail {
            ArtifactDetail::TextDiff {
                added_lines,
                removed_lines,
                lines,
                ..
            } => {
                assert_eq!(added_lines, 1500);
                assert_eq!(removed_lines, 1500);
                assert_eq!(lines.len(), 3001);
            }
            other => panic!("unexpected detail: {other:?}"),
        }

        let old_png = dir.path().join("old.png");
        let new_png = dir.path().join("new.png");
        RgbaImage::from_pixel(32, 16, Rgba([1, 2, 3, 255]))
            .save(&old_png)
            .unwrap();
        RgbaImage::from_pixel(64, 32, Rgba([4, 5, 6, 255]))
            .save(&new_png)
            .unwrap();

        let png_artifact = inspect_staged_artifact(
            Path::new("src/rp/textures/entity/adrb/track_data.png"),
            &old_png,
            &new_png,
        );
        assert_eq!(png_artifact.status, ArtifactStatus::Modified);
        assert_eq!(png_artifact.category, "轨道图集");
        match &png_artifact.detail {
            ArtifactDetail::Binary {
                old_dimensions,
                new_dimensions,
                old_sha256,
                new_sha256,
                media,
                ..
            } => {
                assert_eq!(*old_dimensions, Some((32, 16)));
                assert_eq!(*new_dimensions, Some((64, 32)));
                assert_ne!(old_sha256, new_sha256);
                assert!(matches!(
                    media,
                    Some(BinaryMedia::Image {
                        old_png: Some(_),
                        new_png: Some(_),
                    })
                ));
            }
            other => panic!("unexpected detail: {other:?}"),
        }

        let fake_ogg = dir.path().join("clip.ogg");
        fs::write(&fake_ogg, b"OggS-test").unwrap();
        let removed = inspect_removed_artifact(
            Path::new("src/rp/sounds/adrb/demo/10.ogg"),
            &fake_ogg,
        );
        assert_eq!(removed.status, ArtifactStatus::Removed);
        assert_eq!(removed.category, "恢复音轨");
        assert!(matches!(
            removed.detail,
            ArtifactDetail::Binary { media: None, .. }
        ));

        let planned_add = inspect_planned_binary_artifact(
            Path::new("src/rp/sounds/adrb/demo/0.ogg"),
            &dir.path().join("missing.ogg"),
            "构建时编码 48 kHz / 96 kbps Vorbis OGG",
        );
        assert_eq!(planned_add.status, ArtifactStatus::Added);
        assert_eq!(planned_add.category, "恢复音轨");
        assert!(matches!(
            planned_add.detail,
            ArtifactDetail::Binary {
                old_size: None,
                new_size: None,
                planned_note: Some(_),
                media: None,
                ..
            }
        ));

        let planned_mod = inspect_planned_binary_artifact(
            Path::new("src/rp/sounds/adrb/demo/1.ogg"),
            &fake_ogg,
            "构建时编码 48 kHz / 96 kbps Vorbis OGG",
        );
        assert_eq!(planned_mod.status, ArtifactStatus::Modified);
        assert!(matches!(
            planned_mod.detail,
            ArtifactDetail::Binary {
                old_size: Some(_),
                new_size: None,
                planned_note: Some(_),
                media: None,
                ..
            }
        ));

        let mut list = vec![
            inspect_staged_artifact(Path::new("z.txt"), &old_big, &old_big),
            removed,
            png_artifact,
            inspect_staged_artifact(Path::new("a.txt"), &dir.path().join("missing"), &old_big),
        ];
        sort_artifacts(&mut list);
        assert_eq!(list[0].status, ArtifactStatus::Added);
        assert_eq!(list[1].status, ArtifactStatus::Modified);
        assert_eq!(list[2].status, ArtifactStatus::Removed);
        assert_eq!(list[3].status, ArtifactStatus::Unchanged);

        let old_text = dir.path().join("old_mod.txt");
        let new_text = dir.path().join("new_mod.txt");
        fs::write(&old_text, "old\n").unwrap();
        fs::write(&new_text, "new\n").unwrap();

        let mut secondary = vec![
            inspect_staged_artifact(
                Path::new("src/rp/textures/entity/adrb/font_atlas.png"),
                &old_text,
                &new_text,
            ),
            inspect_staged_artifact(
                Path::new("src/rp/shaders/glsl/adrb_bg_demo.h"),
                &old_text,
                &new_text,
            ),
            inspect_staged_artifact(
                Path::new("src/bp/adrb_scripts/common/worlds.py"),
                &old_text,
                &new_text,
            ),
            inspect_staged_artifact(
                Path::new("src/bp/adrb_scripts/modules/particle/ui/font_layout.py"),
                &old_text,
                &new_text,
            ),
            inspect_staged_artifact(
                Path::new("src/bp/adrb_scripts/lib/charts/demo.py"),
                &old_text,
                &new_text,
            ),
            inspect_staged_artifact(
                Path::new("src/rp/shaders/glsl/adrb_track_layout.h"),
                &old_text,
                &new_text,
            ),
        ];
        sort_artifacts(&mut secondary);
        let ordered: Vec<(&str, &str)> = secondary
            .iter()
            .map(|a| (a.category, a.path.as_str()))
            .collect();
        assert_eq!(
            ordered,
            vec![
                ("谱面", "src/bp/adrb_scripts/lib/charts/demo.py"),
                ("世界配置", "src/bp/adrb_scripts/common/worlds.py"),
                ("轨道图集", "src/rp/shaders/glsl/adrb_track_layout.h"),
                ("字形", "src/bp/adrb_scripts/modules/particle/ui/font_layout.py"),
                ("字形", "src/rp/textures/entity/adrb/font_atlas.png"),
                ("着色器", "src/rp/shaders/glsl/adrb_bg_demo.h"),
            ]
        );
    }
}
