use std::{
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{BufWriter, Cursor, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::audio::BeatSound;

pub const MAGIC: &[u8; 8] = b"ADRBPROJ";
pub const FORMAT_VERSION: u16 = 1;

const HEADER_SIZE: usize = 24;
const SECTION_ENTRY_SIZE: usize = 32;
const MAX_SECTIONS: u32 = 256;

const SECTION_META: [u8; 4] = *b"META";
const SECTION_CHART: [u8; 4] = *b"CHRT";
const SECTION_AUDIO: [u8; 4] = *b"AUDI";
const SECTION_SHADER: [u8; 4] = *b"SHDR";
const SECTION_COVER: [u8; 4] = *b"COVR";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioMetadata {
    pub filename: String,
    pub format: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct EmbeddedAudio {
    pub meta: AudioMetadata,
    pub bytes: Arc<[u8]>,
}

impl EmbeddedAudio {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path)
            .map_err(|error| format!("读取音频文件失败（{}）· {error}", path.display()))?;
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or("song.ogg")
            .to_owned();
        Ok(Self::from_bytes(filename, bytes))
    }

    pub fn from_bytes(filename: String, bytes: Vec<u8>) -> Self {
        let format = Path::new(&filename)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let sha256 = sha256_hex(&bytes);
        let size = bytes.len() as u64;
        Self {
            meta: AudioMetadata {
                filename,
                format,
                size,
                sha256,
            },
            bytes: Arc::from(bytes.into_boxed_slice()),
        }
    }

    /// 将内嵌原曲音频按内容哈希子目录落盘到本地缓存，保持原文件 stem 以直接复用 Demucs 分轨缓存。
    pub fn materialize_cached(&self) -> Result<PathBuf, String> {
        let prefix: String = self.meta.sha256.chars().take(12).collect();
        let cache_dir = audio_cache_dir().join(prefix);
        fs::create_dir_all(&cache_dir)
            .map_err(|error| format!("创建音频缓存目录失败 · {error}"))?;
        let safe_name = sanitize_filename(&self.meta.filename, &self.meta.format);
        let target = cache_dir.join(safe_name);
        if let Ok(meta) = fs::metadata(&target)
            && meta.is_file()
            && meta.len() == self.meta.size
        {
            return Ok(target);
        }
        let mut temp = NamedTempFile::new_in(&cache_dir)
            .map_err(|error| format!("创建临时音频缓存文件失败 · {error}"))?;
        temp.as_file_mut()
            .write_all(&self.bytes)
            .map_err(|error| format!("写入音频缓存失败 · {error}"))?;
        temp.as_file()
            .sync_all()
            .map_err(|error| format!("同步音频缓存失败 · {error}"))?;
        temp.persist(&target)
            .map_err(|error| format!("保存音频缓存失败 · {}", error.error))?;
        Ok(target)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverMetadata {
    pub filename: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct EmbeddedCover {
    pub meta: CoverMetadata,
    pub bytes: Arc<[u8]>,
}

impl EmbeddedCover {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path)
            .map_err(|error| format!("读取封面图片失败（{}）· {error}", path.display()))?;
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or("cover.png")
            .to_owned();
        Self::from_bytes(filename, bytes)
    }

    pub fn from_bytes(filename: String, bytes: Vec<u8>) -> Result<Self, String> {
        let reader = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|error| format!("识别封面图片格式失败 · {error}"))?;
        let guessed_format = reader.format();
        let img = reader
            .decode()
            .map_err(|error| format!("解码封面图片失败（仅支持有效 PNG 图片）· {error}"))?;
        let width = img.width();
        let height = img.height();
        let png_bytes = if guessed_format == Some(image::ImageFormat::Png) {
            bytes
        } else {
            let mut out = Vec::new();
            img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
                .map_err(|error| format!("转换封面为 PNG 失败 · {error}"))?;
            out
        };
        let sha256 = sha256_hex(&png_bytes);
        let size = png_bytes.len() as u64;
        Ok(Self {
            meta: CoverMetadata {
                filename,
                format: "png".to_owned(),
                width,
                height,
                size,
                sha256,
            },
            bytes: Arc::from(png_bytes.into_boxed_slice()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineBookmark {
    pub time_ms: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub format_version: u16,
    #[serde(default)]
    pub editor_version: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub charter: String,
    #[serde(default)]
    pub difficulty: String,
    #[serde(default)]
    pub world: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub beat_sound: BeatSound,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeline_bookmarks_ms: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_bookmarks: Option<Vec<TimelineBookmark>>,
    #[serde(default)]
    pub audio: Option<AudioMetadata>,
    #[serde(default)]
    pub cover: Option<CoverMetadata>,
}

impl ProjectMetadata {
    pub fn new_blank() -> Self {
        let now = unix_timestamp_secs();
        Self {
            format_version: FORMAT_VERSION,
            editor_version: env!("CARGO_PKG_VERSION").to_owned(),
            created_at: now,
            updated_at: now,
            title: String::new(),
            artist: String::new(),
            charter: String::new(),
            difficulty: String::new(),
            world: String::new(),
            description: String::new(),
            tags: Vec::new(),
            beat_sound: BeatSound::Default,
            timeline_bookmarks_ms: Vec::new(),
            timeline_bookmarks: None,
            audio: None,
            cover: None,
        }
    }

    pub fn initialize_bookmarks(&mut self, sections: impl IntoIterator<Item = TimelineBookmark>) {
        let bookmarks = self
            .timeline_bookmarks
            .get_or_insert_with(|| sections.into_iter().collect());
        for time_ms in std::mem::take(&mut self.timeline_bookmarks_ms) {
            if !bookmarks.iter().any(|bookmark| bookmark.time_ms == time_ms) {
                bookmarks.push(TimelineBookmark {
                    time_ms,
                    name: "书签".into(),
                });
            }
        }
    }

    pub fn from_imported_source(raw_source: &Value, path: Option<&Path>) -> Self {
        let mut meta = Self::new_blank();
        let settings = raw_source.get("settings").and_then(Value::as_object);
        let fallback_title = path
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();

        meta.title = settings
            .and_then(|s| s.get("song"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(fallback_title)
            .to_owned();
        meta.artist = settings
            .and_then(|s| s.get("artist"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        meta.charter = settings
            .and_then(|s| s.get("author"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        meta.difficulty = settings
            .and_then(|s| s.get("difficulty"))
            .map(|value| match value {
                Value::String(text) => text.trim().to_owned(),
                Value::Number(num) => num.to_string(),
                _ => String::new(),
            })
            .unwrap_or_default();
        meta.description = settings
            .and_then(|s| s.get("levelDesc"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        if let Some(raw_tags) = settings
            .and_then(|s| s.get("levelTags"))
            .and_then(Value::as_str)
        {
            meta.tags = parse_tags(raw_tags);
        }
        meta
    }

    pub fn touch(&mut self) {
        let now = unix_timestamp_secs();
        if self.created_at == 0 {
            self.created_at = now;
        }
        self.updated_at = now;
        self.format_version = FORMAT_VERSION;
        self.editor_version = env!("CARGO_PKG_VERSION").to_owned();
    }

    pub fn display_title<'a>(&'a self, fallback: &'a str) -> &'a str {
        let trimmed = self.title.trim();
        if trimmed.is_empty() {
            fallback
        } else {
            trimmed
        }
    }

    pub fn tags_text(&self) -> String {
        self.tags.join(", ")
    }
}

pub fn parse_tags(input: &str) -> Vec<String> {
    let mut tags = Vec::new();
    for raw in input.split([',', '，', ';', '；']) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !tags.iter().any(|existing| existing == trimmed) {
            tags.push(trimmed.to_owned());
        }
    }
    tags
}

#[derive(Clone, Debug)]
pub struct AdrbProject {
    pub metadata: ProjectMetadata,
    pub chart: Value,
    pub audio: Option<EmbeddedAudio>,
    pub cover: Option<EmbeddedCover>,
    pub shader: Option<String>,
}

#[derive(Clone, Copy, Debug)]
struct SectionEntry {
    kind: [u8; 4],
    flags: u32,
    offset: u64,
    length: u64,
    digest_prefix: u64,
}

impl AdrbProject {
    /// 仅读取文件头、分段索引表与 META 分段，跳过谱面与音频载荷。
    pub fn read_metadata(path: &Path) -> Result<ProjectMetadata, String> {
        let mut file = File::open(path).map_err(|error| format!("无法打开工程文件 · {error}"))?;
        let file_len = file
            .metadata()
            .map_err(|error| format!("无法读取工程文件长度 · {error}"))?
            .len();
        let sections = read_toc(&mut file, file_len)?;
        let meta_entry = sections
            .iter()
            .find(|entry| entry.kind == SECTION_META)
            .ok_or("工程文件缺少 META 元数据分段")?;
        let meta_bytes = read_section_payload(&mut file, *meta_entry, file_len)?;
        serde_json::from_slice(&meta_bytes)
            .map_err(|error| format!("工程元数据 JSON 解析失败 · {error}"))
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|error| format!("无法打开工程文件 · {error}"))?;
        let file_len = file
            .metadata()
            .map_err(|error| format!("无法读取工程文件长度 · {error}"))?
            .len();
        let sections = read_toc(&mut file, file_len)?;

        let meta_entry = sections
            .iter()
            .find(|entry| entry.kind == SECTION_META)
            .ok_or("工程文件缺少 META 元数据分段")?;
        let chart_entry = sections
            .iter()
            .find(|entry| entry.kind == SECTION_CHART)
            .ok_or("工程文件缺少 CHRT 谱面数据分段")?;

        let meta_bytes = read_section_payload(&mut file, *meta_entry, file_len)?;
        let metadata: ProjectMetadata = serde_json::from_slice(&meta_bytes)
            .map_err(|error| format!("工程元数据 JSON 解析失败 · {error}"))?;

        let chart_bytes = read_section_payload(&mut file, *chart_entry, file_len)?;
        let chart: Value = serde_json::from_slice(&chart_bytes)
            .map_err(|error| format!("工程谱面数据 JSON 解析失败 · {error}"))?;

        let audio = if let Some(audio_entry) = sections.iter().find(|entry| entry.kind == SECTION_AUDIO) {
            let bytes = read_section_payload(&mut file, *audio_entry, file_len)?;
            if bytes.is_empty() {
                None
            } else {
                let actual_sha = sha256_hex(&bytes);
                let meta = match &metadata.audio {
                    Some(declared) => {
                        if declared.size != bytes.len() as u64 {
                            return Err("工程内嵌音频大小与元数据声明不一致".into());
                        }
                        if !declared.sha256.is_empty() && declared.sha256 != actual_sha {
                            return Err("工程内嵌音频 SHA-256 校验失败，文件可能已损坏".into());
                        }
                        AudioMetadata {
                            filename: declared.filename.clone(),
                            format: declared.format.clone(),
                            size: bytes.len() as u64,
                            sha256: actual_sha,
                        }
                    }
                    None => AudioMetadata {
                        filename: "song.ogg".into(),
                        format: "ogg".into(),
                        size: bytes.len() as u64,
                        sha256: actual_sha,
                    },
                };
                Some(EmbeddedAudio {
                    meta,
                    bytes: Arc::from(bytes.into_boxed_slice()),
                })
            }
        } else {
            None
        };

        let cover = if let Some(cover_entry) = sections
            .iter()
            .find(|entry| entry.kind == SECTION_COVER)
        {
            let bytes = read_section_payload(&mut file, *cover_entry, file_len)?;
            if bytes.is_empty() {
                None
            } else {
                let actual_sha = sha256_hex(&bytes);
                let meta = match &metadata.cover {
                    Some(declared) => {
                        if declared.size != bytes.len() as u64 {
                            return Err("工程内嵌封面大小与元数据声明不一致".into());
                        }
                        if !declared.sha256.is_empty() && declared.sha256 != actual_sha {
                            return Err("工程内嵌封面 SHA-256 校验失败，文件可能已损坏".into());
                        }
                        let (width, height) = if declared.width > 0 && declared.height > 0 {
                            (declared.width, declared.height)
                        } else {
                            image::ImageReader::new(Cursor::new(&bytes))
                                .with_guessed_format()
                                .ok()
                                .and_then(|r| r.into_dimensions().ok())
                                .unwrap_or((0, 0))
                        };
                        CoverMetadata {
                            filename: declared.filename.clone(),
                            format: if declared.format.is_empty() {
                                "png".to_owned()
                            } else {
                                declared.format.clone()
                            },
                            width,
                            height,
                            size: bytes.len() as u64,
                            sha256: actual_sha,
                        }
                    }
                    None => {
                        let (width, height) = image::ImageReader::new(Cursor::new(&bytes))
                            .with_guessed_format()
                            .ok()
                            .and_then(|r| r.into_dimensions().ok())
                            .unwrap_or((0, 0));
                        CoverMetadata {
                            filename: "cover.png".into(),
                            format: "png".into(),
                            width,
                            height,
                            size: bytes.len() as u64,
                            sha256: actual_sha,
                        }
                    }
                };
                Some(EmbeddedCover {
                    meta,
                    bytes: Arc::from(bytes.into_boxed_slice()),
                })
            }
        } else {
            None
        };

        let shader = if let Some(shader_entry) = sections
            .iter()
            .find(|entry| entry.kind == SECTION_SHADER)
        {
            let bytes = read_section_payload(&mut file, *shader_entry, file_len)?;
            if bytes.is_empty() {
                None
            } else {
                let text = String::from_utf8(bytes)
                    .map_err(|error| format!("工程着色器分段 UTF-8 解码失败 · {error}"))?;
                (!text.trim().is_empty()).then_some(text)
            }
        } else {
            None
        };

        Ok(Self {
            metadata,
            chart,
            audio,
            cover,
            shader,
        })
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        let mut metadata = self.metadata.clone();
        metadata.touch();
        metadata.audio = self.audio.as_ref().map(|audio| audio.meta.clone());
        metadata.cover = self.cover.as_ref().map(|cover| cover.meta.clone());

        let meta_bytes = serde_json::to_vec_pretty(&metadata)
            .map_err(|error| format!("序列化工程元数据失败 · {error}"))?;
        let chart_bytes = serde_json::to_vec(&self.chart)
            .map_err(|error| format!("序列化工程谱面数据失败 · {error}"))?;

        let mut sections: Vec<([u8; 4], &[u8])> = vec![
            (SECTION_META, &meta_bytes),
            (SECTION_CHART, &chart_bytes),
        ];
        if let Some(audio) = &self.audio
            && !audio.bytes.is_empty()
        {
            sections.push((SECTION_AUDIO, &audio.bytes));
        }
        if let Some(cover) = &self.cover
            && !cover.bytes.is_empty()
        {
            sections.push((SECTION_COVER, &cover.bytes));
        }
        if let Some(shader) = &self.shader
            && !shader.trim().is_empty()
        {
            sections.push((SECTION_SHADER, shader.as_bytes()));
        }

        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(directory)
            .map_err(|error| format!("创建目标目录失败 · {error}"))?;

        let mut temp = NamedTempFile::new_in(directory)
            .map_err(|error| format!("创建临时工程文件失败 · {error}"))?;
        {
            let mut writer = BufWriter::new(temp.as_file_mut());
            write_container(&mut writer, &sections)?;
            writer
                .flush()
                .map_err(|error| format!("刷新工程文件缓冲失败 · {error}"))?;
        }
        temp.as_file()
            .sync_all()
            .map_err(|error| format!("同步工程文件失败 · {error}"))?;
        temp.persist(path)
            .map_err(|error| format!("保存工程文件失败 · {}", error.error))?;
        Ok(())
    }
}

fn write_container<W: Write>(writer: &mut W, sections: &[([u8; 4], &[u8])]) -> Result<(), String> {
    let section_count = u32::try_from(sections.len()).map_err(|_| "分段数量超出上限")?;
    let toc_offset = HEADER_SIZE as u64;
    let toc_size = u64::from(section_count) * SECTION_ENTRY_SIZE as u64;

    let mut header = [0u8; HEADER_SIZE];
    header[0..8].copy_from_slice(MAGIC);
    header[8..10].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    header[10..12].copy_from_slice(&0u16.to_le_bytes());
    header[12..16].copy_from_slice(&section_count.to_le_bytes());
    header[16..24].copy_from_slice(&toc_offset.to_le_bytes());
    writer
        .write_all(&header)
        .map_err(|error| format!("写入工程文件头失败 · {error}"))?;

    let mut cursor = toc_offset
        .checked_add(toc_size)
        .ok_or("工程文件分段偏移溢出")?;
    for &(kind, payload) in sections {
        let length = payload.len() as u64;
        let digest = sha256_prefix_u64(payload);
        let mut entry = [0u8; SECTION_ENTRY_SIZE];
        entry[0..4].copy_from_slice(&kind);
        entry[4..8].copy_from_slice(&0u32.to_le_bytes());
        entry[8..16].copy_from_slice(&cursor.to_le_bytes());
        entry[16..24].copy_from_slice(&length.to_le_bytes());
        entry[24..32].copy_from_slice(&digest.to_le_bytes());
        writer
            .write_all(&entry)
            .map_err(|error| format!("写入工程分段索引失败 · {error}"))?;
        cursor = cursor.checked_add(length).ok_or("工程文件大小溢出")?;
    }

    for &(_, payload) in sections {
        writer
            .write_all(payload)
            .map_err(|error| format!("写入工程分段数据失败 · {error}"))?;
    }
    Ok(())
}

fn read_toc<R: Read + Seek>(reader: &mut R, file_len: u64) -> Result<Vec<SectionEntry>, String> {
    if file_len < HEADER_SIZE as u64 {
        return Err("不是有效的 .adrb 工程文件（文件过短）".into());
    }
    let mut header = [0u8; HEADER_SIZE];
    reader
        .read_exact(&mut header)
        .map_err(|error| format!("读取工程文件头失败 · {error}"))?;
    if &header[0..8] != MAGIC {
        return Err("不是有效的 .adrb 工程文件（魔数不匹配）".into());
    }
    let version = u16::from_le_bytes([header[8], header[9]]);
    if version != FORMAT_VERSION {
        return Err(format!("不支持的 .adrb 工程版本：v{version}"));
    }
    let flags = u16::from_le_bytes([header[10], header[11]]);
    if flags != 0 {
        return Err(format!("不支持的 .adrb 文件头标志：0x{flags:04x}"));
    }
    let section_count = u32::from_le_bytes([header[12], header[13], header[14], header[15]]);
    if section_count == 0 || section_count > MAX_SECTIONS {
        return Err(format!("工程分段数量异常：{section_count}"));
    }
    let toc_offset = u64::from_le_bytes([
        header[16], header[17], header[18], header[19], header[20], header[21], header[22],
        header[23],
    ]);
    let toc_bytes_len = u64::from(section_count)
        .checked_mul(SECTION_ENTRY_SIZE as u64)
        .ok_or("工程分段索引表大小溢出")?;
    let toc_end = toc_offset
        .checked_add(toc_bytes_len)
        .ok_or("工程分段索引表偏移溢出")?;
    if toc_offset < HEADER_SIZE as u64 || toc_end > file_len {
        return Err("工程分段索引表超出文件范围".into());
    }

    reader
        .seek(SeekFrom::Start(toc_offset))
        .map_err(|error| format!("定位工程分段索引表失败 · {error}"))?;
    let mut entries = Vec::with_capacity(section_count as usize);
    for _ in 0..section_count {
        let mut raw = [0u8; SECTION_ENTRY_SIZE];
        reader
            .read_exact(&mut raw)
            .map_err(|error| format!("读取工程分段索引项失败 · {error}"))?;
        let kind = [raw[0], raw[1], raw[2], raw[3]];
        let flags = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
        let offset = u64::from_le_bytes([
            raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15],
        ]);
        let length = u64::from_le_bytes([
            raw[16], raw[17], raw[18], raw[19], raw[20], raw[21], raw[22], raw[23],
        ]);
        let digest_prefix = u64::from_le_bytes([
            raw[24], raw[25], raw[26], raw[27], raw[28], raw[29], raw[30], raw[31],
        ]);
        entries.push(SectionEntry {
            kind,
            flags,
            offset,
            length,
            digest_prefix,
        });
    }
    Ok(entries)
}

fn read_section_payload<R: Read + Seek>(
    reader: &mut R,
    entry: SectionEntry,
    file_len: u64,
) -> Result<Vec<u8>, String> {
    if entry.flags != 0 {
        return Err(format!(
            "不支持的分段标志（{} · 0x{:08x}）",
            String::from_utf8_lossy(&entry.kind),
            entry.flags
        ));
    }
    let end = entry
        .offset
        .checked_add(entry.length)
        .ok_or("工程分段范围溢出")?;
    if end > file_len {
        return Err(format!(
            "工程分段 {} 超出文件末尾",
            String::from_utf8_lossy(&entry.kind)
        ));
    }
    let length = usize::try_from(entry.length).map_err(|_| "工程分段过大无法载入内存")?;
    reader
        .seek(SeekFrom::Start(entry.offset))
        .map_err(|error| format!("定位工程分段失败 · {error}"))?;
    let mut payload = vec![0u8; length];
    reader
        .read_exact(&mut payload)
        .map_err(|error| format!("读取工程分段数据失败 · {error}"))?;
    let actual_prefix = sha256_prefix_u64(&payload);
    if actual_prefix != entry.digest_prefix {
        return Err(format!(
            "工程分段 {} 校验失败，文件可能已损坏",
            String::from_utf8_lossy(&entry.kind)
        ));
    }
    Ok(payload)
}

fn sha256_prefix_u64(bytes: &[u8]) -> u64 {
    let digest = Sha256::digest(bytes);
    u64::from_le_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ])
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn audio_cache_dir() -> PathBuf {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/audio");
    }
    env::temp_dir().join("adrb-audio")
}

fn sanitize_filename(filename: &str, format: &str) -> String {
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("song");
    let clean_stem: String = stem
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let clean_stem = clean_stem.trim_matches('_');
    let clean_stem = if clean_stem.is_empty() {
        "song"
    } else {
        clean_stem
    };
    let clean_ext: String = format
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if clean_ext.is_empty() {
        clean_stem.to_owned()
    } else {
        format!("{clean_stem}.{clean_ext}")
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Cursor};

    use serde_json::json;
    use tempfile::tempdir;

    use super::{
        AdrbProject, BeatSound, EmbeddedAudio, EmbeddedCover, FORMAT_VERSION, ProjectMetadata,
        TimelineBookmark, parse_tags,
    };

    #[test]
    fn missing_optional_editor_metadata_uses_defaults() {
        let metadata: ProjectMetadata =
            serde_json::from_value(json!({ "format_version": FORMAT_VERSION })).unwrap();
        assert_eq!(metadata.beat_sound, BeatSound::Default);
        assert!(metadata.timeline_bookmarks_ms.is_empty());
        assert!(metadata.timeline_bookmarks.is_none());
    }

    #[test]
    fn imports_legacy_sections_and_time_bookmarks_once() {
        let mut metadata: ProjectMetadata = serde_json::from_value(json!({
            "format_version": FORMAT_VERSION,
            "timeline_bookmarks_ms": [1234, 5678]
        }))
        .unwrap();
        let section = TimelineBookmark {
            time_ms: 1234,
            name: "副歌".into(),
        };
        metadata.initialize_bookmarks([section.clone()]);
        assert!(metadata.timeline_bookmarks_ms.is_empty());
        assert_eq!(
            metadata.timeline_bookmarks.as_ref().unwrap(),
            &[
                section.clone(),
                TimelineBookmark {
                    time_ms: 5678,
                    name: "书签".into()
                }
            ]
        );

        metadata.timeline_bookmarks.as_mut().unwrap().clear();
        let mut reopened: ProjectMetadata =
            serde_json::from_value(serde_json::to_value(metadata).unwrap()).unwrap();
        reopened.initialize_bookmarks([section]);
        assert_eq!(reopened.timeline_bookmarks, Some(Vec::new()));
    }

    fn sample_png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(width, height, image::Rgba([24, 106, 221, 255]));
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn roundtrips_project_with_metadata_chart_audio_and_cover() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("demo.adrb");
        let audio_bytes = b"OggS-fake-full-song-payload-0123456789".to_vec();
        let audio = EmbeddedAudio::from_bytes("demo_song.ogg".into(), audio_bytes.clone());
        let cover_bytes = sample_png_bytes(16, 12);
        let cover = EmbeddedCover::from_bytes("demo_cover.png".into(), cover_bytes.clone()).unwrap();

        let mut metadata = ProjectMetadata::new_blank();
        metadata.title = "红与蓝测试曲".into();
        metadata.artist = "Composer".into();
        metadata.charter = "Nuoyan".into();
        metadata.difficulty = "Lv.9".into();
        metadata.world = "classical".into();
        metadata.description = "用于测试 .adrb 工程文件读写".into();
        metadata.tags = parse_tags("电子, 高速，测试, 电子");
        metadata.beat_sound = BeatSound::Kick;
        metadata.timeline_bookmarks = Some(vec![
            TimelineBookmark {
                time_ms: 0,
                name: "开头".into(),
            },
            TimelineBookmark {
                time_ms: 1234,
                name: "主旋律".into(),
            },
        ]);
        metadata.audio = Some(audio.meta.clone());
        metadata.cover = Some(cover.meta.clone());

        let chart = json!({
            "angle_data": [0.0, 90.0, 180.0],
            "settings": { "bpm": 150.0, "song_filename": "demo_song.ogg", "tile_shape": "Long" },
            "actions": [{ "floor": 1, "event_type": "Twirl" }]
        });

        let shader_code = "vec3 drawBackground_demo(vec2 uv, highp vec2 world, highp float songTime) {\n    return vec3(uv, fract(songTime));\n}\n".to_owned();
        let project = AdrbProject {
            metadata: metadata.clone(),
            chart: chart.clone(),
            audio: Some(audio),
            cover: Some(cover),
            shader: Some(shader_code.clone()),
        };
        project.write(&file).unwrap();

        let fast_meta = AdrbProject::read_metadata(&file).unwrap();
        assert_eq!(fast_meta.title, "红与蓝测试曲");
        assert_eq!(fast_meta.artist, "Composer");
        assert_eq!(fast_meta.charter, "Nuoyan");
        assert_eq!(fast_meta.difficulty, "Lv.9");
        assert_eq!(fast_meta.world, "classical");
        assert_eq!(fast_meta.tags, vec!["电子", "高速", "测试"]);
        assert_eq!(fast_meta.beat_sound, BeatSound::Kick);
        assert_eq!(
            fast_meta.audio.as_ref().map(|a| a.filename.as_str()),
            Some("demo_song.ogg")
        );
        let fast_cover = fast_meta.cover.as_ref().expect("cover metadata should exist");
        assert_eq!(fast_cover.filename, "demo_cover.png");
        assert_eq!((fast_cover.width, fast_cover.height), (16, 12));

        let loaded = AdrbProject::read(&file).unwrap();
        assert_eq!(loaded.metadata.title, fast_meta.title);
        assert_eq!(loaded.metadata.beat_sound, BeatSound::Kick);
        assert_eq!(fast_meta.timeline_bookmarks, metadata.timeline_bookmarks);
        assert_eq!(
            loaded.metadata.timeline_bookmarks,
            fast_meta.timeline_bookmarks
        );
        assert_eq!(loaded.chart, chart);
        let loaded_audio = loaded.audio.expect("audio section should exist");
        assert_eq!(loaded_audio.bytes.as_ref(), audio_bytes.as_slice());
        assert_eq!(loaded_audio.meta.format, "ogg");
        let loaded_cover = loaded.cover.expect("cover section should exist");
        assert_eq!(loaded_cover.bytes.as_ref(), cover_bytes.as_slice());
        assert_eq!((loaded_cover.meta.width, loaded_cover.meta.height), (16, 12));
        assert_eq!(loaded.shader.as_deref(), Some(shader_code.as_str()));
    }

    #[test]
    fn detects_corrupted_audio_payload() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("corrupt.adrb");
        let audio = EmbeddedAudio::from_bytes("track.mp3".into(), b"abcdef1234567890".to_vec());
        let project = AdrbProject {
            metadata: ProjectMetadata::new_blank(),
            chart: json!({ "angle_data": [0.0], "settings": { "bpm": 120.0, "song_filename": "" }, "actions": [] }),
            audio: Some(audio),
            cover: None,
            shader: None,
        };
        project.write(&file).unwrap();

        let mut raw = fs::read(&file).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 0xFF;
        fs::write(&file, raw).unwrap();

        // 元数据分段未受损仍可快速读取
        assert!(AdrbProject::read_metadata(&file).is_ok());
        // 完整读取会检测到 AUDI 分段校验失败
        let err = AdrbProject::read(&file).unwrap_err();
        assert!(err.contains("AUDI") || err.contains("校验"));
    }

    #[test]
    fn roundtrips_project_without_audio() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("no_audio.adrb");
        let project = AdrbProject {
            metadata: ProjectMetadata::new_blank(),
            chart: json!({ "angle_data": [0.0], "settings": { "bpm": 120.0, "song_filename": "" }, "actions": [] }),
            audio: None,
            cover: None,
            shader: None,
        };
        project.write(&file).unwrap();

        let loaded = AdrbProject::read(&file).unwrap();
        assert!(loaded.audio.is_none());
        assert!(loaded.metadata.audio.is_none());
        assert!(loaded.cover.is_none());
        assert!(loaded.metadata.cover.is_none());
        assert!(loaded.shader.is_none());
    }
}
