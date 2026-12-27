//! Shared typography for native widgets and painter-drawn chart text.
//!
//! Resolves a single system-installed Japanese UI font by priority without
//! embedding font binaries:
//! - `Noto Sans JP` -> `Yu Gothic UI`
//!
//! Both fonts include matching Latin glyphs and uniform-width (tabular) digits
//! `0`-`9` by default, so using one face across proportional, heading, and
//! numeric text guarantees zero baseline mismatch between digits and Kanji,
//! single-pass shaping, and minimal memory / glyph-atlas usage.
//!
//! Built-in `egui` icon and monochrome emoji fonts are retained at the end of
//! every fallback chain so UI symbols continue to render consistently.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, OnceLock};

use egui::epaint::text::{Blob, VariationCoords};
use egui::{FontData, FontDefinitions, FontFamily, FontId, FontTweak, RichText};

const MEDIUM_FAMILY_NAME: &str = "UI Medium";
static MEDIUM_FAMILY: LazyLock<FontFamily> =
    LazyLock::new(|| FontFamily::Name(MEDIUM_FAMILY_NAME.into()));

const WEIGHT_REGULAR: u16 = 400;
const WEIGHT_MEDIUM: u16 = 500;

pub(crate) const BODY: FontId = FontId::proportional(13.0);
pub(crate) const LEGEND: FontId = FontId::proportional(12.0);
pub(crate) const SMALL: FontId = FontId::proportional(11.0);
pub(crate) const NUMBER: FontId = FontId::monospace(12.0);
pub(crate) const SMALL_NUMBER: FontId = FontId::monospace(11.0);

pub(crate) fn heading() -> FontId {
    FontId::new(14.0, MEDIUM_FAMILY.clone())
}

pub(crate) fn emphasis() -> FontId {
    FontId::new(BODY.size, MEDIUM_FAMILY.clone())
}

pub(crate) fn button(text: impl Into<String>, selected: bool) -> RichText {
    RichText::new(text).font(if selected { emphasis() } else { BODY })
}

#[derive(Clone, Copy)]
struct FamilySpec {
    label: &'static str,
    sfnt_families: &'static [&'static str],
    path_hints: &'static [&'static str],
}

const UI_FONT_PRIORITY: [FamilySpec; 2] = [
    FamilySpec {
        label: "Noto Sans JP",
        sfnt_families: &["noto sans jp"],
        path_hints: &["noto sans jp", "notosansjp"],
    },
    FamilySpec {
        label: "Yu Gothic UI",
        sfnt_families: &["yu gothic ui"],
        path_hints: &["yu gothic ui", "yu gothic", "yugoth"],
    },
];

static CACHED_DEFINITIONS: OnceLock<FontDefinitions> = OnceLock::new();

/// Returns the cached system-resolved [`FontDefinitions`] used by [`setup_fonts`].
pub fn resolved_font_definitions() -> FontDefinitions {
    CACHED_DEFINITIONS
        .get_or_init(build_font_definitions)
        .clone()
}

/// Register once on the creation context, before laying out the first frame.
pub fn setup_fonts(ctx: &egui::Context) {
    ctx.set_fonts(resolved_font_definitions());
}

fn build_font_definitions() -> FontDefinitions {
    let entries = discover_installed_font_entries();
    build_font_definitions_from_entries(&entries)
}

#[derive(Debug, Clone)]
struct FontFileEntry {
    display_name_lower: String,
    file_name_lower: String,
    path: PathBuf,
}

impl FontFileEntry {
    fn from_path(display_name: &str, path: PathBuf) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc") {
            return None;
        }
        let file_name_lower = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        Some(Self {
            display_name_lower: display_name.to_ascii_lowercase(),
            file_name_lower,
            path,
        })
    }

    fn matches_hint(&self, hint: &str) -> bool {
        self.display_name_lower.contains(hint) || self.file_name_lower.contains(hint)
    }

    /// Quick skip for obvious single-face italic/oblique files so we avoid reading them.
    fn is_likely_italic_only(&self) -> bool {
        // Multi-face TTC display names join faces with '&'; inspect those via SFNT tables instead.
        if self.display_name_lower.contains('&') {
            return false;
        }
        self.display_name_lower.contains("italic")
            || self.display_name_lower.contains("oblique")
            || self.file_name_lower.contains("italic")
            || self.file_name_lower.contains("oblique")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct FaceRank {
    family_rank: usize,
    weight_distance: u16,
    /// Prefer variable fonts (`0`) over static faces (`1`) on exact ties so Regular & Medium share one Blob.
    static_penalty: u8,
    face_index: u32,
}

#[derive(Clone, Copy)]
struct FaceScore {
    wght: Option<f32>,
    rank: FaceRank,
}

struct LoadedFace {
    blob: Blob,
    index: u32,
    wght: Option<f32>,
    rank: FaceRank,
}

struct LoadedFamily {
    label: &'static str,
    regular_key: String,
    regular_data: FontData,
    medium: Option<(String, FontData)>,
}

fn build_font_definitions_from_entries(entries: &[FontFileEntry]) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    // Keep egui's bundled icons and monochrome emoji, sharing the same faces across families.
    let mut symbols = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    symbols.retain(|name| name != "Ubuntu-Light" && name != "Hack");

    let ui_font = resolve_priority(entries, &UI_FONT_PRIORITY);

    log::info!(
        "Resolved system UI font: {}",
        ui_font
            .as_ref()
            .map_or("egui defaults (fallback)", |f| f.label),
    );

    if let Some(family) = ui_font {
        fonts.font_data.remove("Ubuntu-Light");

        fonts
            .font_data
            .insert(family.regular_key.clone(), Arc::new(family.regular_data));
        let medium_key = if let Some((med_key, med_data)) = family.medium {
            fonts.font_data.insert(med_key.clone(), Arc::new(med_data));
            med_key
        } else {
            family.regular_key.clone()
        };

        // Retain egui's static `Hack` at the very tail (zero disk I/O) only as a
        // last-resort geometric-symbol fallback (e.g. '▾' U+25BE).
        let has_hack = fonts.font_data.contains_key("Hack");
        let build_chain = |primary: String| {
            let mut chain = Vec::with_capacity(symbols.len() + 2);
            chain.push(primary);
            chain.extend_from_slice(&symbols);
            if has_hack {
                chain.push("Hack".to_owned());
            }
            chain
        };

        let regular_chain = build_chain(family.regular_key);
        let medium_chain = build_chain(medium_key);

        fonts
            .families
            .insert(FontFamily::Proportional, regular_chain.clone());
        fonts.families.insert(MEDIUM_FAMILY.clone(), medium_chain);
        fonts.families.insert(FontFamily::Monospace, regular_chain);
    } else {
        // Fallback when neither Noto Sans JP nor Yu Gothic UI is installed.
        let mut fallback_medium = vec!["Ubuntu-Light".to_owned()];
        fallback_medium.extend_from_slice(&symbols);
        if fonts.font_data.contains_key("Hack") {
            fallback_medium.push("Hack".to_owned());
        }
        fonts
            .families
            .insert(MEDIUM_FAMILY.clone(), fallback_medium);
    }

    fonts
}

fn resolve_priority(entries: &[FontFileEntry], priority: &[FamilySpec]) -> Option<LoadedFamily> {
    for spec in priority {
        if let Some(loaded) = load_family_spec(entries, *spec) {
            return Some(loaded);
        }
    }
    None
}

fn load_family_spec(entries: &[FontFileEntry], spec: FamilySpec) -> Option<LoadedFamily> {
    let mut best_regular: Option<LoadedFace> = None;
    let mut best_medium: Option<LoadedFace> = None;

    for entry in entries {
        if entry.is_likely_italic_only() {
            continue;
        }
        if !spec.path_hints.iter().any(|h| entry.matches_hint(h)) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&entry.path) else {
            continue;
        };
        let bytes = Arc::new(bytes);
        let faces = parse_sfnt_faces(&bytes);

        for face in faces {
            if face.is_italic {
                continue;
            }
            let Some(family_rank) = match_family_rank(&face, spec.sfnt_families) else {
                continue;
            };

            if let Some(score) = score_face_for_regular(&face, family_rank) {
                let is_better = best_regular
                    .as_ref()
                    .is_none_or(|cur| score.rank < cur.rank);
                if is_better {
                    best_regular = Some(LoadedFace {
                        blob: Arc::clone(&bytes) as Blob,
                        index: face.index,
                        wght: score.wght,
                        rank: score.rank,
                    });
                }
            }

            if let Some(score) = score_face_for_medium(&face, family_rank) {
                let is_better = best_medium.as_ref().is_none_or(|cur| score.rank < cur.rank);
                if is_better {
                    best_medium = Some(LoadedFace {
                        blob: Arc::clone(&bytes) as Blob,
                        index: face.index,
                        wght: score.wght,
                        rank: score.rank,
                    });
                }
            }
        }
    }

    let regular = best_regular?;
    let regular_key = format!("{} Regular", spec.label);
    let regular_data = make_font_data(regular.blob, regular.index, regular.wght);

    let medium = best_medium.map(|med| {
        let key = format!("{} Medium", spec.label);
        let data = make_font_data(med.blob, med.index, med.wght);
        (key, data)
    });

    Some(LoadedFamily {
        label: spec.label,
        regular_key,
        regular_data,
        medium,
    })
}

fn make_font_data(blob: Blob, index: u32, wght: Option<f32>) -> FontData {
    let data = FontData::from_blob(blob, index);
    match wght {
        Some(weight) => data.tweak(FontTweak {
            coords: VariationCoords::new([(b"wght", weight)]),
            ..Default::default()
        }),
        None => data,
    }
}

fn match_family_rank(face: &SfntFaceMeta, accepted: &[&str]) -> Option<usize> {
    for candidate_name in [face.typo_family.as_deref(), face.family.as_deref()]
        .into_iter()
        .flatten()
    {
        if let Some(pos) = accepted
            .iter()
            .position(|expected| candidate_name.eq_ignore_ascii_case(expected))
        {
            return Some(pos);
        }
    }
    None
}

/// Scores a face for Regular (weight 400). Lower rank is better.
fn score_face_for_regular(face: &SfntFaceMeta, family_rank: usize) -> Option<FaceScore> {
    if let Some((min_w, max_w)) = face.wght_axis {
        let clamped = f32::from(WEIGHT_REGULAR).clamp(min_w, max_w);
        let weight_distance = (clamped - f32::from(WEIGHT_REGULAR)).abs().round() as u16;
        if weight_distance <= 100 {
            return Some(FaceScore {
                wght: Some(clamped),
                rank: FaceRank {
                    family_rank,
                    weight_distance,
                    static_penalty: 0,
                    face_index: face.index,
                },
            });
        }
        return None;
    }

    let weight_distance = face.weight.abs_diff(WEIGHT_REGULAR);
    if weight_distance <= 100 {
        Some(FaceScore {
            wght: None,
            rank: FaceRank {
                family_rank,
                weight_distance,
                static_penalty: 1,
                face_index: face.index,
            },
        })
    } else {
        None
    }
}

/// Scores a face for Medium/Emphasis (target weight 500, accepting 500..=600 such as
/// Yu Gothic UI Semibold when no explicit 500 face exists). Lower rank is better.
fn score_face_for_medium(face: &SfntFaceMeta, family_rank: usize) -> Option<FaceScore> {
    if let Some((min_w, max_w)) = face.wght_axis {
        let clamped = f32::from(WEIGHT_MEDIUM).clamp(min_w, max_w);
        if clamped < 450.0 {
            return None;
        }
        let weight_distance = (clamped - f32::from(WEIGHT_MEDIUM)).abs().round() as u16;
        if weight_distance <= 150 {
            return Some(FaceScore {
                wght: Some(clamped),
                rank: FaceRank {
                    family_rank,
                    weight_distance,
                    static_penalty: 0,
                    face_index: face.index,
                },
            });
        }
        return None;
    }

    if face.weight < 450 {
        return None;
    }
    let weight_distance = face.weight.abs_diff(WEIGHT_MEDIUM);
    if weight_distance <= 150 {
        Some(FaceScore {
            wght: None,
            rank: FaceRank {
                family_rank,
                weight_distance,
                static_penalty: 1,
                face_index: face.index,
            },
        })
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Minimal, bounds-checked SFNT / TTC metadata parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct SfntFaceMeta {
    index: u32,
    family: Option<String>,
    typo_family: Option<String>,
    weight: u16,
    is_italic: bool,
    wght_axis: Option<(f32, f32)>,
}

fn parse_sfnt_faces(data: &[u8]) -> Vec<SfntFaceMeta> {
    if data.len() < 12 {
        return Vec::new();
    }

    let offsets: Vec<(u32, usize)> = if &data[0..4] == b"ttcf" {
        let count = read_u32(data, 8).unwrap_or(0) as usize;
        // Cap sanity bound so malformed headers cannot allocate huge vectors.
        let safe_count = count.min(256);
        (0..safe_count)
            .filter_map(|i| {
                let off = read_u32(data, 12 + i * 4)? as usize;
                Some((i as u32, off))
            })
            .collect()
    } else if matches!(&data[0..4], [0, 1, 0, 0] | b"OTTO" | b"true") {
        vec![(0, 0)]
    } else {
        return Vec::new();
    };

    offsets
        .into_iter()
        .filter_map(|(index, offset)| parse_single_sfnt_face(data, index, offset))
        .collect()
}

fn parse_single_sfnt_face(data: &[u8], index: u32, face_offset: usize) -> Option<SfntFaceMeta> {
    let num_tables = usize::from(read_u16(data, face_offset.checked_add(4)?)?);
    let records_start = face_offset.checked_add(12)?;

    let mut name_table = None;
    let mut os2_table = None;
    let mut head_table = None;
    let mut fvar_table = None;

    for i in 0..num_tables {
        let rec = records_start.checked_add(i.checked_mul(16)?)?;
        let tag = data.get(rec..rec.checked_add(4)?)?;
        let offset = read_u32(data, rec + 8)? as usize;
        let length = read_u32(data, rec + 12)? as usize;
        let end = offset.checked_add(length)?;
        if end > data.len() {
            continue;
        }
        match tag {
            b"name" => name_table = Some(&data[offset..end]),
            b"OS/2" => os2_table = Some(&data[offset..end]),
            b"head" => head_table = Some(&data[offset..end]),
            b"fvar" => fvar_table = Some(&data[offset..end]),
            _ => {}
        }
    }

    let names = parse_name_table(name_table?)?;

    let (weight, os2_italic) = os2_table
        .map(|os2| {
            let weight = read_u16(os2, 4).unwrap_or(WEIGHT_REGULAR);
            let fs_selection = read_u16(os2, 62).unwrap_or(0);
            // Bit 0 = ITALIC, Bit 9 = OBLIQUE.
            let italic = (fs_selection & 0x0201) != 0;
            (weight, italic)
        })
        .unwrap_or((WEIGHT_REGULAR, false));

    let head_italic = head_table
        .and_then(|head| read_u16(head, 44))
        .is_some_and(|mac_style| (mac_style & 0x0002) != 0);

    let (wght_axis, fvar_italic_only) = fvar_table.map(parse_fvar_table).unwrap_or((None, false));

    let name_italic = [
        names.subfamily.as_deref(),
        names.typo_subfamily.as_deref(),
        names.full_name.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|s| {
        let lower = s.to_ascii_lowercase();
        lower.contains("italic") || lower.contains("oblique")
    });

    Some(SfntFaceMeta {
        index,
        family: names.family,
        typo_family: names.typo_family,
        weight,
        is_italic: os2_italic || head_italic || fvar_italic_only || name_italic,
        wght_axis,
    })
}

#[derive(Default)]
struct ParsedNames {
    family: Option<String>,
    subfamily: Option<String>,
    full_name: Option<String>,
    typo_family: Option<String>,
    typo_subfamily: Option<String>,
}

fn parse_name_table(name_data: &[u8]) -> Option<ParsedNames> {
    let count = usize::from(read_u16(name_data, 2)?);
    let storage_offset = usize::from(read_u16(name_data, 4)?);
    if storage_offset > name_data.len() {
        return None;
    }

    // Track (priority, value) where higher priority wins:
    // Windows English (0x0409) UTF-16BE = 3, Unicode UTF-16BE = 2, Mac Roman English = 1.
    let mut best: [Option<(u8, String)>; 5] = [None, None, None, None, None];

    for i in 0..count {
        let rec = 6usize.checked_add(i.checked_mul(12)?)?;
        let platform_id = read_u16(name_data, rec)?;
        let encoding_id = read_u16(name_data, rec + 2)?;
        let language_id = read_u16(name_data, rec + 4)?;
        let name_id = read_u16(name_data, rec + 6)?;
        let length = usize::from(read_u16(name_data, rec + 8)?);
        let str_off = usize::from(read_u16(name_data, rec + 10)?);

        let slot = match name_id {
            1 => 0,
            2 => 1,
            4 => 2,
            16 => 3,
            17 => 4,
            _ => continue,
        };

        let (priority, is_utf16be) = match (platform_id, encoding_id, language_id) {
            (3, 1 | 10, 0x0409) => (3, true),
            (0, _, _) => (2, true),
            (1, 0, 0) => (1, false),
            _ => continue,
        };

        if best[slot].as_ref().is_some_and(|(p, _)| *p >= priority) {
            continue;
        }

        let start = storage_offset.checked_add(str_off)?;
        let end = start.checked_add(length)?;
        let raw = name_data.get(start..end)?;

        let decoded = if is_utf16be {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&units).ok()?
        } else {
            String::from_utf8_lossy(raw).into_owned()
        };

        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            best[slot] = Some((priority, trimmed.to_owned()));
        }
    }

    let [family, subfamily, full_name, typo_family, typo_subfamily] =
        best.map(|entry| entry.map(|(_, s)| s));

    Some(ParsedNames {
        family,
        subfamily,
        full_name,
        typo_family,
        typo_subfamily,
    })
}

fn parse_fvar_table(fvar: &[u8]) -> (Option<(f32, f32)>, bool) {
    let Some(axes_offset) = read_u16(fvar, 4).map(usize::from) else {
        return (None, false);
    };
    let Some(axis_count) = read_u16(fvar, 8).map(usize::from) else {
        return (None, false);
    };
    let Some(axis_size) = read_u16(fvar, 10).map(usize::from) else {
        return (None, false);
    };
    if axis_size < 16 {
        return (None, false);
    }

    let mut wght = None;
    let mut italic_only = false;

    for i in 0..axis_count {
        let Some(off) = i
            .checked_mul(axis_size)
            .and_then(|o| axes_offset.checked_add(o))
        else {
            break;
        };
        let Some(tag) = fvar.get(off..off + 4) else {
            break;
        };
        let (Some(min_raw), Some(max_raw)) = (read_i32(fvar, off + 4), read_i32(fvar, off + 12))
        else {
            break;
        };
        let min_val = (min_raw as f32) / 65536.0;
        let max_val = (max_raw as f32) / 65536.0;
        if tag == b"wght" {
            wght = Some((min_val.min(max_val), min_val.max(max_val)));
        } else if tag == b"ital" && min_val >= 0.5 {
            italic_only = true;
        }
    }

    (wght, italic_only)
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let slice = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let slice = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    let slice = data.get(offset..offset.checked_add(4)?)?;
    Some(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

// ---------------------------------------------------------------------------
// Platform system font discovery
// ---------------------------------------------------------------------------

fn discover_installed_font_entries() -> Vec<FontFileEntry> {
    let mut entries = Vec::new();
    let mut seen_paths = HashSet::new();

    #[cfg(windows)]
    {
        let system_fonts_dir = windows_system_fonts_dir();
        let user_fonts_dir = windows_user_fonts_dir();

        // User-installed fonts take precedence over machine-wide fonts if both exist.
        if let Some(ref user_dir) = user_fonts_dir {
            collect_windows_registry_fonts(
                windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
                user_dir,
                Some(&system_fonts_dir),
                &mut entries,
                &mut seen_paths,
            );
        }
        collect_windows_registry_fonts(
            windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            &system_fonts_dir,
            user_fonts_dir.as_deref(),
            &mut entries,
            &mut seen_paths,
        );

        // Directory scan fallback in case a font file exists without a registry value.
        if let Some(ref user_dir) = user_fonts_dir {
            collect_fonts_in_dir(user_dir, &mut entries, &mut seen_paths);
        }
        collect_fonts_in_dir(&system_fonts_dir, &mut entries, &mut seen_paths);
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            collect_fonts_in_dir(
                &PathBuf::from(home).join("Library/Fonts"),
                &mut entries,
                &mut seen_paths,
            );
        }
        collect_fonts_in_dir(Path::new("/Library/Fonts"), &mut entries, &mut seen_paths);
        collect_fonts_in_dir(
            Path::new("/System/Library/Fonts"),
            &mut entries,
            &mut seen_paths,
        );
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let home_path = PathBuf::from(home);
            collect_fonts_in_dir(
                &home_path.join(".local/share/fonts"),
                &mut entries,
                &mut seen_paths,
            );
            collect_fonts_in_dir(&home_path.join(".fonts"), &mut entries, &mut seen_paths);
        }
        collect_fonts_in_dir(
            Path::new("/usr/local/share/fonts"),
            &mut entries,
            &mut seen_paths,
        );
        collect_fonts_in_dir(Path::new("/usr/share/fonts"), &mut entries, &mut seen_paths);
    }

    entries
}

fn push_unique_entry(
    display_name: &str,
    path: PathBuf,
    entries: &mut Vec<FontFileEntry>,
    seen_paths: &mut HashSet<String>,
) {
    let dedup_key = path.to_string_lossy().to_ascii_lowercase();
    if seen_paths.contains(&dedup_key) {
        return;
    }
    if !path.is_file() {
        return;
    }
    if let Some(entry) = FontFileEntry::from_path(display_name, path) {
        seen_paths.insert(dedup_key);
        entries.push(entry);
    }
}

fn collect_fonts_in_dir(
    dir: &Path,
    entries: &mut Vec<FontFileEntry>,
    seen_paths: &mut HashSet<String>,
) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for item in read_dir.flatten() {
        let path = item.path();
        if path.is_dir() {
            #[cfg(not(windows))]
            collect_fonts_in_dir(&path, entries, seen_paths);
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        push_unique_entry(&stem, path, entries, seen_paths);
    }
}

#[cfg(windows)]
fn windows_system_fonts_dir() -> PathBuf {
    let win_dir = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("windir"))
        .unwrap_or_else(|_| "C:\\Windows".to_owned());
    PathBuf::from(win_dir).join("Fonts")
}

#[cfg(windows)]
fn windows_user_fonts_dir() -> Option<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local_app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts"),
    )
}

#[cfg(windows)]
fn collect_windows_registry_fonts(
    root: windows_sys::Win32::System::Registry::HKEY,
    primary_dir: &Path,
    fallback_dir: Option<&Path>,
    entries: &mut Vec<FontFileEntry>,
    seen_paths: &mut HashSet<String>,
) {
    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };

    struct RegKeyGuard(HKEY);
    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open handle returned by `RegOpenKeyExW`.
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0"
        .encode_utf16()
        .collect();
    let mut raw_key: HKEY = std::ptr::null_mut();
    // SAFETY: `subkey` is null-terminated UTF-16 and `raw_key` is a valid out pointer.
    let status = unsafe { RegOpenKeyExW(root, subkey.as_ptr(), 0, KEY_READ, &raw mut raw_key) };
    if status != ERROR_SUCCESS || raw_key.is_null() {
        return;
    }
    let key = RegKeyGuard(raw_key);

    let mut name_buf = vec![0u16; 256];
    let mut data_buf = vec![0u8; 1024];
    let mut index = 0u32;

    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut value_type = 0u32;

        // SAFETY: buffers are valid for `name_len` UTF-16 units and `data_len` bytes.
        let res = unsafe {
            RegEnumValueW(
                key.0,
                index,
                name_buf.as_mut_ptr(),
                &raw mut name_len,
                std::ptr::null(),
                &raw mut value_type,
                data_buf.as_mut_ptr(),
                &raw mut data_len,
            )
        };

        if res == ERROR_NO_MORE_ITEMS {
            break;
        }
        if res == ERROR_MORE_DATA {
            let needed_name = (name_len as usize).saturating_add(1);
            if needed_name > name_buf.len() {
                name_buf.resize(needed_name.max(name_buf.len() * 2), 0);
            }
            let needed_data = (data_len as usize).saturating_add(2);
            if needed_data > data_buf.len() {
                data_buf.resize(needed_data.max(data_buf.len() * 2), 0);
            }
            continue;
        }
        index += 1;

        if res != ERROR_SUCCESS || (value_type != REG_SZ && value_type != REG_EXPAND_SZ) {
            continue;
        }

        let display_name =
            String::from_utf16_lossy(&name_buf[..(name_len as usize).min(name_buf.len())]);
        let raw_bytes = &data_buf[..(data_len as usize).min(data_buf.len())];
        let utf16_units: Vec<u16> = raw_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let trimmed_end = utf16_units
            .iter()
            .position(|&u| u == 0)
            .unwrap_or(utf16_units.len());
        let raw_path = String::from_utf16_lossy(&utf16_units[..trimmed_end]);
        let trimmed_path = raw_path.trim();
        if trimmed_path.is_empty() {
            continue;
        }

        let candidate = Path::new(trimmed_path);
        let resolved_path = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            let primary = primary_dir.join(candidate);
            if primary.is_file() {
                primary
            } else if let Some(fb) = fallback_dir {
                fb.join(candidate)
            } else {
                primary
            }
        };

        push_unique_entry(&display_name, resolved_path, entries, seen_paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_to_egui_defaults_when_no_system_fonts_found() {
        let defs = build_font_definitions_from_entries(&[]);
        assert!(defs.font_data.contains_key("Ubuntu-Light"));
        assert!(defs.font_data.contains_key("Hack"));
        assert_eq!(
            defs.families[&FontFamily::Proportional]
                .first()
                .map(String::as_str),
            Some("Ubuntu-Light")
        );
        assert_eq!(
            defs.families[&FontFamily::Monospace]
                .first()
                .map(String::as_str),
            Some("Hack")
        );
    }

    #[test]
    fn variable_font_weight_scoring_clamps_and_prefers_regular_and_medium() {
        let vf = SfntFaceMeta {
            index: 0,
            family: Some("Noto Sans JP".to_owned()),
            typo_family: Some("Noto Sans JP".to_owned()),
            weight: 100, // NotoSansJP-VF defaults to Thin (100) in OS/2
            is_italic: false,
            wght_axis: Some((100.0, 900.0)),
        };

        let reg = score_face_for_regular(&vf, 0).expect("regular match");
        assert_eq!(reg.wght, Some(400.0));
        assert_eq!(reg.rank.weight_distance, 0);

        let med = score_face_for_medium(&vf, 0).expect("medium match");
        assert_eq!(med.wght, Some(500.0));
        assert_eq!(med.rank.weight_distance, 0);
    }

    #[test]
    fn yu_gothic_ui_rejects_yu_gothic_and_picks_semibold_for_medium() {
        let yu_gothic = SfntFaceMeta {
            index: 0,
            family: Some("Yu Gothic Medium".to_owned()),
            typo_family: Some("Yu Gothic".to_owned()),
            weight: 500,
            is_italic: false,
            wght_axis: None,
        };
        assert_eq!(
            match_family_rank(&yu_gothic, UI_FONT_PRIORITY[1].sfnt_families),
            None
        );

        let yu_gothic_ui_reg = SfntFaceMeta {
            index: 1,
            family: Some("Yu Gothic UI".to_owned()),
            typo_family: Some("Yu Gothic UI".to_owned()),
            weight: 400,
            is_italic: false,
            wght_axis: None,
        };
        let yu_gothic_ui_semibold = SfntFaceMeta {
            index: 2,
            family: Some("Yu Gothic UI Semibold".to_owned()),
            typo_family: Some("Yu Gothic UI".to_owned()),
            weight: 600,
            is_italic: false,
            wght_axis: None,
        };

        assert_eq!(
            match_family_rank(&yu_gothic_ui_reg, UI_FONT_PRIORITY[1].sfnt_families),
            Some(0)
        );
        assert!(score_face_for_regular(&yu_gothic_ui_reg, 0).is_some());
        assert!(score_face_for_medium(&yu_gothic_ui_reg, 0).is_none());

        assert_eq!(
            match_family_rank(&yu_gothic_ui_semibold, UI_FONT_PRIORITY[1].sfnt_families),
            Some(0)
        );
        assert!(score_face_for_regular(&yu_gothic_ui_semibold, 0).is_none());
        let med = score_face_for_medium(&yu_gothic_ui_semibold, 0)
            .expect("Semibold (600) should serve as Medium fallback");
        assert_eq!(med.wght, None);
    }

    #[cfg(windows)]
    #[test]
    fn parses_real_windows_ttc_and_variable_fonts_if_present() {
        let fonts_dir = windows_system_fonts_dir();

        let yugoth_m = fonts_dir.join("YuGothM.ttc");
        if yugoth_m.is_file() {
            let bytes = std::fs::read(&yugoth_m).expect("read YuGothM.ttc");
            let faces = parse_sfnt_faces(&bytes);
            assert!(
                faces.len() >= 2,
                "YuGothM.ttc should contain multiple faces"
            );
            let ui_face = faces
                .iter()
                .find(|f| match_family_rank(f, UI_FONT_PRIORITY[1].sfnt_families).is_some())
                .expect("Yu Gothic UI Regular should be found in YuGothM.ttc");
            assert_eq!(ui_face.index, 1);
            assert_eq!(ui_face.weight, 400);
            assert!(!ui_face.is_italic);
        }

        let noto = fonts_dir.join("NotoSansJP-VF.ttf");
        if noto.is_file() {
            let bytes = std::fs::read(&noto).expect("read NotoSansJP-VF.ttf");
            let faces = parse_sfnt_faces(&bytes);
            assert_eq!(faces.len(), 1);
            assert_eq!(
                match_family_rank(&faces[0], UI_FONT_PRIORITY[0].sfnt_families),
                Some(0)
            );
            assert!(faces[0].wght_axis.is_some());
            let reg = score_face_for_regular(&faces[0], 0).expect("Noto regular");
            assert_eq!(reg.wght, Some(400.0));
        }
    }

    #[cfg(windows)]
    #[test]
    fn resolves_yu_gothic_ui_fallback_when_noto_sans_jp_absent() {
        let fonts_dir = windows_system_fonts_dir();
        let candidates = [
            (
                "Yu Gothic Medium & Yu Gothic UI Regular (TrueType)",
                fonts_dir.join("YuGothM.ttc"),
            ),
            (
                "Yu Gothic Bold & Yu Gothic UI Semibold & Yu Gothic UI Bold (TrueType)",
                fonts_dir.join("YuGothB.ttc"),
            ),
        ];
        if !candidates.iter().all(|(_, p)| p.is_file()) {
            return;
        }

        let entries: Vec<FontFileEntry> = candidates
            .into_iter()
            .filter_map(|(name, path)| FontFileEntry::from_path(name, path))
            .collect();
        let defs = build_font_definitions_from_entries(&entries);

        assert_eq!(
            defs.families[&FontFamily::Proportional]
                .first()
                .map(String::as_str),
            Some("Yu Gothic UI Regular")
        );
        assert_eq!(
            defs.families[&MEDIUM_FAMILY].first().map(String::as_str),
            Some("Yu Gothic UI Medium")
        );
        assert_eq!(
            defs.families[&FontFamily::Monospace]
                .first()
                .map(String::as_str),
            Some("Yu Gothic UI Regular")
        );
        // Verify Yu Gothic UI face indices inside TTCs (not Yu Gothic index 0).
        assert_eq!(defs.font_data["Yu Gothic UI Regular"].index, 1);
        assert_eq!(defs.font_data["Yu Gothic UI Medium"].index, 2);
    }
}
