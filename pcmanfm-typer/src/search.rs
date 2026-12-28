//! Local offline hybrid lexical + semantic recursive file search engine.
//! Combines identifier tokenization, lightweight English stemming, curated concept/synonym
//! expansion, natural-language recency/size intents, trigram fuzzy matching, and optional
//! text-content snippet indexing — with zero external API keys or extra crates.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SCANNED_ENTRIES: usize = 30_000;
const MAX_RESULTS: usize = 200;
const MAX_CONTENT_BYTES: u64 = 256 * 1024;
const MAX_VISUAL_BYTES: u64 = 20 * 1024 * 1024;
const MAX_VISUAL_DECODES: usize = 800;
const MAX_VISUAL_CACHE: usize = 2_000;
const MAX_DEPTH: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Semantic,
    Visual,
    ExactName,
}

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub root: PathBuf,
    pub query: String,
    pub mode: SearchMode,
    pub include_hidden: bool,
    pub include_contents: bool,
    pub reference_image: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_secs: i64,
    pub score: u32,
    pub reasons: Vec<&'static str>,
    pub snippet: Option<String>,
    pub image_dims: Option<(u32, u32)>,
}

pub enum SearchEvent {
    Progress {
        scanned: usize,
        matches: usize,
    },
    Done {
        scanned: usize,
        cancelled: bool,
        results: Vec<SearchResult>,
    },
}

struct ConceptCluster {
    terms: &'static [&'static str],
    extensions: &'static [&'static str],
}

const CONCEPTS: &[ConceptCluster] = &[
    ConceptCluster {
        terms: &[
            "image", "images", "photo", "photos", "picture", "pictures", "pic", "pics",
            "screenshot", "screenshots", "screen", "shot", "snap", "camera", "wallpaper",
            "avatar", "icon", "graphic", "art", "drawing", "sketch", "meme",
        ],
        extensions: &[
            "png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "tiff", "tif", "heic", "avif",
            "ico", "raw", "cr2", "nef", "psd", "xcf",
        ],
    },
    ConceptCluster {
        terms: &[
            "video", "videos", "movie", "movies", "film", "clip", "clips", "recording",
            "screencast", "footage", "stream", "vid", "animation",
        ],
        extensions: &["mp4", "mkv", "webm", "mov", "avi", "flv", "wmv", "m4v", "mpg", "mpeg"],
    },
    ConceptCluster {
        terms: &[
            "audio", "music", "song", "songs", "track", "sound", "podcast", "voice", "recording",
            "album", "melody", "beat", "sample", "sfx",
        ],
        extensions: &["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "wma", "mid", "midi"],
    },
    ConceptCluster {
        terms: &[
            "doc", "docs", "document", "documents", "paper", "report", "essay", "article",
            "letter", "manual", "guide", "readme", "note", "notes", "text", "writeup", "resume",
            "cv", "contract", "agreement", "handbook", "book", "ebook",
        ],
        extensions: &[
            "pdf", "docx", "doc", "odt", "rtf", "txt", "md", "markdown", "rst", "tex", "epub",
            "org",
        ],
    },
    ConceptCluster {
        terms: &[
            "finance", "money", "invoice", "invoices", "receipt", "receipts", "tax", "taxes",
            "budget", "bank", "statement", "bill", "bills", "expense", "expenses", "payroll",
            "ledger", "accounting", "spreadsheet", "sheet", "table", "data",
        ],
        extensions: &["csv", "tsv", "xlsx", "xls", "ods", "pdf", "qif", "ofx"],
    },
    ConceptCluster {
        terms: &[
            "presentation", "presentations", "slides", "slide", "deck", "pitch", "keynote",
            "powerpoint",
        ],
        extensions: &["pptx", "ppt", "odp", "key", "pdf"],
    },
    ConceptCluster {
        terms: &[
            "code", "source", "script", "scripts", "program", "programming", "dev", "project",
            "app", "module", "library", "backend", "frontend", "rust", "python", "javascript",
            "typescript", "shell", "bash", "web",
        ],
        extensions: &[
            "rs", "py", "js", "jsx", "ts", "tsx", "c", "h", "cpp", "hpp", "cc", "go", "java",
            "kt", "swift", "rb", "php", "sh", "bash", "zsh", "fish", "lua", "sql", "html",
            "css", "scss", "vue", "svelte",
        ],
    },
    ConceptCluster {
        terms: &[
            "config", "configs", "configuration", "setting", "settings", "preference",
            "preferences", "dotfile", "env", "manifest", "lockfile", "profile",
        ],
        extensions: &[
            "toml", "yaml", "yml", "json", "ini", "conf", "cfg", "env", "xml", "properties",
            "desktop",
        ],
    },
    ConceptCluster {
        terms: &[
            "archive", "archives", "compressed", "zip", "tar", "tarball", "backup", "backups",
            "bak", "bundle", "package", "installer", "pkg", "iso", "disk",
        ],
        extensions: &[
            "zip", "tar", "gz", "tgz", "xz", "txz", "bz2", "zst", "7z", "rar", "deb", "rpm",
            "appimage", "flatpak", "iso", "img", "bak",
        ],
    },
    ConceptCluster {
        terms: &["font", "fonts", "typeface", "glyph", "typography"],
        extensions: &["ttf", "otf", "woff", "woff2", "bdf", "pcf"],
    },
    ConceptCluster {
        terms: &[
            "key", "keys", "cert", "certificate", "ssh", "gpg", "pgp", "secret", "token",
            "credential", "security",
        ],
        extensions: &["pem", "crt", "cer", "key", "pub", "asc", "gpg", "kdbx", "p12"],
    },
    ConceptCluster {
        terms: &[
            "3d", "model", "mesh", "cad", "blender", "print", "stl", "render", "design",
            "vector", "diagram",
        ],
        extensions: &["blend", "obj", "stl", "gltf", "glb", "fbx", "step", "stp", "svg", "fig"],
    },
];

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "that", "this", "into", "about", "find", "show", "get",
    "file", "files", "folder", "folders", "my", "all", "in", "of", "on", "at", "to", "a", "an",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "rst", "org", "log", "csv", "tsv", "json", "toml", "yaml", "yml",
    "ini", "conf", "cfg", "xml", "html", "htm", "css", "scss", "js", "jsx", "ts", "tsx", "rs",
    "py", "go", "c", "h", "cpp", "hpp", "cc", "java", "kt", "sh", "bash", "zsh", "fish", "lua",
    "sql", "rb", "php", "env", "desktop", "svg", "tex", "rtf",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeIntent {
    Today,
    Yesterday,
    Week,
    Month,
    Recent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SizeIntent {
    Empty,
    Small,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AspectIntent {
    Landscape,
    Portrait,
    Square,
    Panoramic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResIntent {
    HighRes,
    SmallIcon,
}

struct VisualQuery {
    hue_bins: Vec<usize>, // indices into 12-bin hue histogram
    want_dark: bool,
    want_bright: bool,
    want_gray: bool,
    want_vibrant: bool,
    want_warm_brown: bool,
    want_alpha: bool,
    aspect: Option<AspectIntent>,
    res: Option<ResIntent>,
}

impl VisualQuery {
    fn from_tokens(tokens: &[String]) -> Self {
        let mut q = Self {
            hue_bins: Vec::new(),
            want_dark: false,
            want_bright: false,
            want_gray: false,
            want_vibrant: false,
            want_warm_brown: false,
            want_alpha: false,
            aspect: None,
            res: None,
        };
        let add_bins = |list: &mut Vec<usize>, bins: &[usize]| {
            for &b in bins {
                if !list.contains(&b) {
                    list.push(b);
                }
            }
        };
        for tok in tokens {
            match tok.as_str() {
                "red" | "crimson" | "scarlet" | "maroon" => add_bins(&mut q.hue_bins, &[0, 11]),
                "orange" | "amber" | "coral" | "peach" => add_bins(&mut q.hue_bins, &[1]),
                "yellow" | "gold" | "golden" | "lemon" => add_bins(&mut q.hue_bins, &[2]),
                "lime" | "chartreuse" => add_bins(&mut q.hue_bins, &[3]),
                "green" | "emerald" | "forest" | "mint" => add_bins(&mut q.hue_bins, &[3, 4, 5]),
                "cyan" | "teal" | "aqua" | "turquoise" => add_bins(&mut q.hue_bins, &[5, 6]),
                "blue" | "navy" | "sky" | "azure" | "cobalt" => add_bins(&mut q.hue_bins, &[6, 7, 8]),
                "purple" | "violet" | "indigo" | "lavender" => add_bins(&mut q.hue_bins, &[8, 9]),
                "pink" | "magenta" | "rose" | "fuchsia" => add_bins(&mut q.hue_bins, &[10, 11]),
                "brown" | "bronze" | "tan" | "beige" => q.want_warm_brown = true,
                "black" | "dark" | "night" | "moody" | "shadow" => q.want_dark = true,
                "white" | "bright" | "light" | "sunny" | "pale" => q.want_bright = true,
                "gray" | "grey" | "monochrome" | "grayscale" | "bw" | "muted" => q.want_gray = true,
                "vibrant" | "colorful" | "saturated" | "neon" | "vivid" => q.want_vibrant = true,
                "transparent" | "alpha" | "cutout" => q.want_alpha = true,
                "landscape" | "wide" | "widescreen" | "horizontal" | "wallpaper" | "desktop" => {
                    q.aspect = Some(AspectIntent::Landscape);
                }
                "portrait" | "vertical" | "tall" | "mobile" | "phone" => {
                    q.aspect = Some(AspectIntent::Portrait);
                }
                "square" | "avatar" | "pfp" => {
                    q.aspect = Some(AspectIntent::Square);
                }
                "panoramic" | "panorama" | "ultrawide" | "banner" => {
                    q.aspect = Some(AspectIntent::Panoramic);
                }
                "hd" | "fhd" | "4k" | "uhd" | "highres" | "hires" => {
                    q.res = Some(ResIntent::HighRes);
                }
                "icon" | "favicon" | "thumbnail" | "emoji" | "sticker" => {
                    q.res = Some(ResIntent::SmallIcon);
                }
                _ => {}
            }
        }
        q
    }

    fn is_active(&self) -> bool {
        !self.hue_bins.is_empty()
            || self.want_dark
            || self.want_bright
            || self.want_gray
            || self.want_vibrant
            || self.want_warm_brown
            || self.want_alpha
            || self.aspect.is_some()
            || self.res.is_some()
    }
}

struct ParsedQuery {
    raw_lower: String,
    tokens: Vec<String>,
    stems: Vec<String>,
    expanded_terms: HashSet<String>,
    expanded_exts: HashSet<String>,
    time_intent: Option<TimeIntent>,
    size_intent: Option<SizeIntent>,
    visual: VisualQuery,
    now_secs: i64,
}

impl ParsedQuery {
    fn parse(query: &str) -> Self {
        let raw_lower = query.trim().to_lowercase();
        let all_tokens = tokenize(&raw_lower);
        let mut time_intent = None;
        let mut size_intent = None;
        let mut tokens: Vec<String> = Vec::new();

        for tok in all_tokens {
            match tok.as_str() {
                "today" => {
                    time_intent = Some(TimeIntent::Today);
                    continue;
                }
                "yesterday" => {
                    time_intent = Some(TimeIntent::Yesterday);
                    continue;
                }
                "week" | "weekly" => {
                    time_intent = Some(TimeIntent::Week);
                    continue;
                }
                "month" | "monthly" => {
                    time_intent = Some(TimeIntent::Month);
                    continue;
                }
                "recent" | "recently" | "latest" | "newest" => {
                    if time_intent.is_none() {
                        time_intent = Some(TimeIntent::Recent);
                    }
                    continue;
                }
                "empty" => {
                    size_intent = Some(SizeIntent::Empty);
                    continue;
                }
                "tiny" | "small" | "little" => {
                    size_intent = Some(SizeIntent::Small);
                    continue;
                }
                "big" | "large" | "huge" | "heavy" | "giant" => {
                    size_intent = Some(SizeIntent::Large);
                    continue;
                }
                _ => {}
            }
            if STOP_WORDS.contains(&tok.as_str()) {
                continue;
            }
            if !tokens.contains(&tok) {
                tokens.push(tok);
            }
        }

        // If user only typed stop words, keep raw tokens so something sensible happens
        if tokens.is_empty() && time_intent.is_none() && size_intent.is_none() {
            tokens = tokenize(&raw_lower);
        }

        let stems: Vec<String> = tokens.iter().map(|t| stem(t)).collect();
        let mut expanded_terms: HashSet<String> = HashSet::new();
        let mut expanded_exts: HashSet<String> = HashSet::new();

        for (tok, st) in tokens.iter().zip(stems.iter()) {
            for cluster in CONCEPTS {
                let hit = cluster
                    .terms
                    .iter()
                    .any(|ct| *ct == tok.as_str() || stem(ct) == *st)
                    || cluster.extensions.iter().any(|ce| *ce == tok.as_str());
                if hit {
                    for ct in cluster.terms {
                        expanded_terms.insert((*ct).to_string());
                    }
                    for ce in cluster.extensions {
                        expanded_exts.insert((*ce).to_string());
                    }
                }
            }
        }

        let visual = VisualQuery::from_tokens(&tokens);
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        Self {
            raw_lower,
            tokens,
            stems,
            expanded_terms,
            expanded_exts,
            time_intent,
            size_intent,
            visual,
            now_secs,
        }
    }

    fn is_empty(&self) -> bool {
        self.tokens.is_empty()
            && self.time_intent.is_none()
            && self.size_intent.is_none()
            && !self.visual.is_active()
    }
}

pub fn spawn_search(
    opts: SearchOptions,
    cancel: Arc<AtomicBool>,
) -> mpsc::Receiver<SearchEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let parsed = ParsedQuery::parse(&opts.query);
        let ref_sig = opts.reference_image.as_deref().and_then(|p| {
            let meta = fs::metadata(p).ok()?;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            get_or_compute_visual_sig(p, meta.len(), mtime)
        });
        let ref_canon = opts
            .reference_image
            .as_deref()
            .and_then(|p| fs::canonicalize(p).ok());

        if parsed.is_empty() && ref_sig.is_none() && opts.mode != SearchMode::Visual {
            let _ = tx.send(SearchEvent::Done {
                scanned: 0,
                cancelled: false,
                results: Vec::new(),
            });
            return;
        }

        let mut stack: Vec<(PathBuf, usize)> = vec![(opts.root.clone(), 0)];
        let mut scanned = 0usize;
        let mut visual_decodes = 0usize;
        let mut results: Vec<SearchResult> = Vec::new();
        let mut last_report = 0usize;

        while let Some((dir, depth)) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                sort_and_trim(&mut results);
                let _ = tx.send(SearchEvent::Done {
                    scanned,
                    cancelled: true,
                    results,
                });
                return;
            }
            if depth > MAX_DEPTH || scanned >= MAX_SCANNED_ENTRIES {
                continue;
            }
            let Ok(iter) = fs::read_dir(&dir) else {
                continue;
            };
            for ent in iter.flatten() {
                if cancel.load(Ordering::Relaxed) {
                    sort_and_trim(&mut results);
                    let _ = tx.send(SearchEvent::Done {
                        scanned,
                        cancelled: true,
                        results,
                    });
                    return;
                }
                if scanned >= MAX_SCANNED_ENTRIES {
                    break;
                }
                let file_name = ent.file_name().to_string_lossy().to_string();
                let is_dot = file_name.starts_with('.');
                if is_dot && !opts.include_hidden {
                    continue;
                }
                let path = ent.path();
                let Ok(meta) = ent.metadata() else {
                    continue;
                };
                scanned += 1;
                let is_dir = meta.is_dir();
                if is_dir && depth < MAX_DEPTH {
                    if !matches!(file_name.as_str(), ".git" | ".hg" | ".svn")
                        || opts.include_hidden
                    {
                        stack.push((path.clone(), depth + 1));
                    }
                }

                let size = if is_dir { 0 } else { meta.len() };
                let modified_secs = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);

                if let Some(res) = score_entry(
                    &opts.root,
                    &path,
                    &file_name,
                    is_dir,
                    size,
                    modified_secs,
                    &opts,
                    &parsed,
                    ref_sig.as_ref(),
                    ref_canon.as_deref(),
                    &mut visual_decodes,
                ) {
                    results.push(res);
                }

                if scanned - last_report >= 250 {
                    last_report = scanned;
                    let _ = tx.send(SearchEvent::Progress {
                        scanned,
                        matches: results.len(),
                    });
                }
            }
        }

        sort_and_trim(&mut results);
        let _ = tx.send(SearchEvent::Done {
            scanned,
            cancelled: false,
            results,
        });
    });
    rx
}

fn sort_and_trim(results: &mut Vec<SearchResult>) {
    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.modified_secs.cmp(&a.modified_secs))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    if results.len() > MAX_RESULTS {
        results.truncate(MAX_RESULTS);
    }
}

#[allow(clippy::too_many_arguments)]
fn score_entry(
    root: &Path,
    path: &Path,
    name: &str,
    is_dir: bool,
    size: u64,
    modified_secs: i64,
    opts: &SearchOptions,
    q: &ParsedQuery,
    ref_sig: Option<&VisualSignature>,
    ref_canon: Option<&Path>,
    visual_decodes: &mut usize,
) -> Option<SearchResult> {
    let name_lower = name.to_lowercase();

    if opts.mode == SearchMode::ExactName {
        if !name_lower.contains(&q.raw_lower) {
            return None;
        }
        let score = if name_lower == q.raw_lower {
            100
        } else if name_lower.starts_with(&q.raw_lower) {
            88
        } else {
            72
        };
        return Some(SearchResult {
            path: path.to_path_buf(),
            name: name.to_string(),
            is_dir,
            size,
            modified_secs,
            score,
            reasons: vec!["name"],
            snippet: None,
            image_dims: None,
        });
    }

    let mut score: f64 = 0.0;
    let mut reasons: Vec<&'static str> = Vec::new();
    let mut snippet: Option<String> = None;

    let ext = if is_dir {
        String::new()
    } else {
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default()
    };

    // Dedicated Visual Search mode (images only; skips tokenization & text-content reading)
    if opts.mode == SearchMode::Visual {
        if is_dir || !is_visual_image(&ext) || size == 0 || size > MAX_VISUAL_BYTES {
            return None;
        }
        if let Some(rc) = ref_canon {
            if let Ok(pc) = fs::canonicalize(path) {
                if pc == rc {
                    return None;
                }
            }
        }
        // Apply time/size filters before decoding image pixels
        let age_secs = q.now_secs.saturating_sub(modified_secs);
        let mut vreasons: Vec<&'static str> = Vec::new();
        if let Some(ti) = q.time_intent {
            let time_ok = match ti {
                TimeIntent::Today => age_secs <= 86_400,
                TimeIntent::Yesterday => (86_400..=172_800).contains(&age_secs),
                TimeIntent::Week => age_secs <= 7 * 86_400,
                TimeIntent::Month => age_secs <= 30 * 86_400,
                TimeIntent::Recent => age_secs <= 14 * 86_400,
            };
            if !time_ok {
                return None;
            }
            push_reason(&mut vreasons, "recent");
        }
        if let Some(si) = q.size_intent {
            let size_ok = match si {
                SizeIntent::Empty => size == 0,
                SizeIntent::Small => size > 0 && size <= 64 * 1024,
                SizeIntent::Large => size >= 10 * 1024 * 1024,
            };
            if !size_ok {
                return None;
            }
            push_reason(&mut vreasons, "size");
        }

        if *visual_decodes >= MAX_VISUAL_DECODES {
            return None;
        }
        *visual_decodes += 1;
        let sig = get_or_compute_visual_sig(path, size, modified_secs)?;
        let image_dims = sig.dims;

        let mut vscore = 0.0f64;

        if let Some(rs) = ref_sig {
            let sim = compare_visual_sigs(rs, &sig, &mut vreasons);
            vscore += sim * 100.0;
            if sim < 0.42 && !q.visual.is_active() {
                return None;
            }
        }

        if q.visual.is_active() {
            let attr_score = score_visual_attributes(&sig, &q.visual, &mut vreasons);
            if ref_sig.is_some() {
                vscore = vscore * 0.7 + attr_score * 0.3;
            } else {
                vscore += attr_score;
            }
        }

        // Light bonus when filename also matches query tokens (e.g., "dark blue wallpaper")
        for tok in &q.tokens {
            if name_lower.contains(tok.as_str()) {
                vscore += 12.0;
                push_reason(&mut vreasons, "name");
            }
        }

        // If user opened Visual mode with neither a reference image nor query filters, list all images
        if ref_sig.is_none() && !q.visual.is_active() && q.tokens.is_empty() {
            vscore = 60.0;
            push_reason(&mut vreasons, "image");
        }

        if vscore < 22.0 {
            return None;
        }

        return Some(SearchResult {
            path: path.to_path_buf(),
            name: name.to_string(),
            is_dir: false,
            size,
            modified_secs,
            score: (vscore.round() as u32).clamp(1, 100),
            reasons: vreasons,
            snippet: None,
            image_dims,
        });
    }

    let rel_parent = path
        .parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .map(|p| p.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let name_tokens = tokenize(name);
    let name_stems: Vec<String> = name_tokens.iter().map(|t| stem(t)).collect();
    let path_tokens = tokenize(&rel_parent);
    let path_stems: Vec<String> = path_tokens.iter().map(|t| stem(t)).collect();

    // Exact phrase match in filename
    if !q.raw_lower.is_empty() && name_lower == q.raw_lower {
        score += 120.0;
        push_reason(&mut reasons, "exact");
    } else if !q.raw_lower.is_empty() && name_lower.contains(&q.raw_lower) {
        score += if name_lower.starts_with(&q.raw_lower) {
            85.0
        } else {
            68.0
        };
        push_reason(&mut reasons, "name");
    }

    // Token + stem + prefix + fuzzy matching on filename and parent path
    let mut matched_tokens = 0usize;
    for (tok, st) in q.tokens.iter().zip(q.stems.iter()) {
        let mut hit = false;
        if name_tokens.iter().any(|nt| nt == tok) {
            score += 42.0;
            push_reason(&mut reasons, "name");
            hit = true;
        } else if name_stems.iter().any(|ns| ns == st) {
            score += 34.0;
            push_reason(&mut reasons, "name");
            hit = true;
        } else if name_lower.contains(tok.as_str()) {
            score += 24.0;
            push_reason(&mut reasons, "name");
            hit = true;
        } else if path_tokens.iter().any(|pt| pt == tok)
            || path_stems.iter().any(|ps| ps == st)
        {
            score += 18.0;
            push_reason(&mut reasons, "path");
            hit = true;
        } else if tok.len() >= 4 {
            // Trigram fuzzy match for typos against name tokens
            let best_sim = name_tokens
                .iter()
                .map(|nt| trigram_dice(tok, nt))
                .fold(0.0f64, f64::max);
            if best_sim >= 0.45 {
                score += best_sim * 30.0;
                push_reason(&mut reasons, "fuzzy");
                hit = true;
            }
        }
        if hit {
            matched_tokens += 1;
        }
    }

    // Bonus for matching every query token
    if !q.tokens.is_empty() && matched_tokens == q.tokens.len() {
        score += 22.0;
    }

    // Semantic concept & extension expansion
    if !is_dir && !ext.is_empty() && q.expanded_exts.contains(&ext) {
        score += 34.0;
        push_reason(&mut reasons, "type");
    }
    let sem_name_hit = name_tokens.iter().any(|nt| {
        q.expanded_terms.contains(nt)
            && !q.tokens.iter().any(|qt| qt == nt)
    });
    if sem_name_hit {
        score += 26.0;
        push_reason(&mut reasons, "semantic");
    } else if path_tokens.iter().any(|pt| {
        q.expanded_terms.contains(pt)
            && !q.tokens.iter().any(|qt| qt == pt)
    }) {
        score += 14.0;
        push_reason(&mut reasons, "semantic");
    }

    // Optional text-content search & snippet extraction
    if opts.include_contents
        && !is_dir
        && size > 0
        && size <= MAX_CONTENT_BYTES
        && !q.tokens.is_empty()
        && is_text_searchable(&ext, name)
    {
        if let Some((content_score, best_line)) = search_file_content(path, q) {
            score += content_score;
            push_reason(&mut reasons, "content");
            snippet = Some(best_line);
        }
    }

    // Natural-language time & size intents
    let age_secs = q.now_secs.saturating_sub(modified_secs);
    if let Some(ti) = q.time_intent {
        let time_ok = match ti {
            TimeIntent::Today => age_secs <= 86_400,
            TimeIntent::Yesterday => (86_400..=172_800).contains(&age_secs),
            TimeIntent::Week => age_secs <= 7 * 86_400,
            TimeIntent::Month => age_secs <= 30 * 86_400,
            TimeIntent::Recent => age_secs <= 14 * 86_400,
        };
        if !time_ok {
            if q.tokens.is_empty() && q.expanded_exts.is_empty() {
                return None;
            }
            score *= 0.4;
        } else {
            let freshness = if age_secs <= 86_400 {
                28.0
            } else if age_secs <= 7 * 86_400 {
                20.0
            } else {
                12.0
            };
            score += freshness;
            push_reason(&mut reasons, "recent");
        }
    }

    if let Some(si) = q.size_intent {
        if is_dir {
            return None;
        }
        let size_ok = match si {
            SizeIntent::Empty => size == 0,
            SizeIntent::Small => size > 0 && size <= 64 * 1024,
            SizeIntent::Large => size >= 10 * 1024 * 1024,
        };
        if !size_ok {
            return None;
        }
        score += 24.0;
        push_reason(&mut reasons, "size");
    }

    let mut image_dims: Option<(u32, u32)> = None;

    // In Semantic mode, also boost images matching visual color/orientation/style cues
    if (q.visual.is_active() || ref_sig.is_some())
        && !is_dir
        && is_visual_image(&ext)
        && size > 0
        && size <= MAX_VISUAL_BYTES
        && *visual_decodes < MAX_VISUAL_DECODES
    {
        *visual_decodes += 1;
        if let Some(sig) = get_or_compute_visual_sig(path, size, modified_secs) {
            image_dims = sig.dims;
            if let Some(rs) = ref_sig {
                let sim = compare_visual_sigs(rs, &sig, &mut reasons);
                if sim >= 0.48 {
                    score += sim * 70.0;
                }
            }
            if q.visual.is_active() {
                score += score_visual_attributes(&sig, &q.visual, &mut reasons);
            }
        }
    }

    if score < 12.0 {
        return None;
    }

    // Normalize nicely for display (1..=99, exact = 100)
    let display_score = (score.round() as u32).clamp(1, 100);
    Some(SearchResult {
        path: path.to_path_buf(),
        name: name.to_string(),
        is_dir,
        size,
        modified_secs,
        score: display_score,
        reasons,
        snippet,
        image_dims,
    })
}

fn push_reason(list: &mut Vec<&'static str>, reason: &'static str) {
    if !list.contains(&reason) {
        list.push(reason);
    }
}

fn is_text_searchable(ext: &str, name: &str) -> bool {
    if TEXT_EXTENSIONS.contains(&ext) {
        return true;
    }
    let lower = name.to_lowercase();
    matches!(
        lower.as_str(),
        "readme" | "license" | "makefile" | "dockerfile" | "cargo.lock" | ".gitignore"
    )
}

fn search_file_content(path: &Path, q: &ParsedQuery) -> Option<(f64, String)> {
    let mut f = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(16 * 1024);
    let _ = f.by_ref().take(MAX_CONTENT_BYTES).read_to_end(&mut buf).ok()?;
    // Skip binary files
    if buf.iter().take(4096).any(|&b| b == 0) {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);

    let mut total_hits = 0usize;
    let mut best_line_score = 0usize;
    let mut best_line = String::new();
    let mut matched_distinct = HashSet::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let low = trimmed.to_lowercase();
        let mut line_hits = 0usize;
        for tok in &q.tokens {
            if low.contains(tok.as_str()) {
                line_hits += 2;
                matched_distinct.insert(tok.clone());
            }
        }
        if line_hits == 0 {
            for sem in q.expanded_terms.iter().take(12) {
                if sem.len() >= 4 && low.contains(sem.as_str()) {
                    line_hits += 1;
                    break;
                }
            }
        }
        if line_hits > 0 {
            total_hits += line_hits;
            if line_hits > best_line_score {
                best_line_score = line_hits;
                best_line = truncate_chars(trimmed, 130);
            }
        }
    }

    if total_hits == 0 {
        return None;
    }
    let bonus = (matched_distinct.len() as f64) * 16.0
        + (total_hits.min(12) as f64) * 2.5
        + if !q.raw_lower.is_empty() && text.to_lowercase().contains(&q.raw_lower) {
            16.0
        } else {
            0.0
        };
    Some((bonus.min(62.0), best_line))
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Splits camelCase, PascalCase, snake_case, kebab-case, dots, and digits into lowercase tokens.
fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut prev_is_lower = false;

    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if ch.is_uppercase() && prev_is_lower && !cur.is_empty() {
                push_token(&mut tokens, &mut cur);
            }
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
            prev_is_lower = ch.is_lowercase() || ch.is_numeric();
        } else {
            push_token(&mut tokens, &mut cur);
            prev_is_lower = false;
        }
    }
    push_token(&mut tokens, &mut cur);
    tokens
}

fn push_token(tokens: &mut Vec<String>, cur: &mut String) {
    if cur.len() >= 2 {
        let tok = std::mem::take(cur);
        tokens.push(tok);
    } else {
        cur.clear();
    }
}

fn stem(word: &str) -> String {
    if word.len() <= 3 {
        return word.to_string();
    }
    for (suffix, repl) in [
        ("ations", "at"),
        ("ation", "at"),
        ("ments", ""),
        ("ment", ""),
        ("ings", ""),
        ("ing", ""),
        ("ies", "y"),
        ("ers", ""),
        ("ed", ""),
        ("es", ""),
        ("ly", ""),
        ("s", ""),
    ] {
        if let Some(base) = word.strip_suffix(suffix) {
            if base.len() >= 3 {
                return format!("{}{}", base, repl);
            }
        }
    }
    word.to_string()
}

fn trigram_dice(a: &str, b: &str) -> f64 {
    let ga = char_trigrams(a);
    let gb = char_trigrams(b);
    if ga.is_empty() || gb.is_empty() {
        return 0.0;
    }
    let inter = ga.intersection(&gb).count() as f64;
    (2.0 * inter) / ((ga.len() + gb.len()) as f64)
}

fn char_trigrams(s: &str) -> HashSet<String> {
    let chars: Vec<char> = format!("^{}$", s).chars().collect();
    let mut set = HashSet::new();
    if chars.len() < 3 {
        return set;
    }
    for w in chars.windows(3) {
        let mut t = String::with_capacity(6);
        for &c in w {
            t.push(c);
        }
        set.insert(t);
    }
    set
}

#[derive(Clone)]
struct VisualSignature {
    dhash: u64,
    hue_hist: [f32; 12],
    dark_frac: f32,
    light_frac: f32,
    gray_frac: f32,
    warm_brown_frac: f32,
    avg_sat: f32,
    avg_lum: f32,
    has_alpha: bool,
    aspect: f32,
    dims: Option<(u32, u32)>,
}

fn visual_cache() -> &'static Mutex<HashMap<(PathBuf, u64, i64), VisualSignature>> {
    static CACHE: OnceLock<Mutex<HashMap<(PathBuf, u64, i64), VisualSignature>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn is_visual_image(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tiff" | "tif" | "avif"
    )
}

fn get_or_compute_visual_sig(
    path: &Path,
    size: u64,
    modified_secs: i64,
) -> Option<VisualSignature> {
    let key = (path.to_path_buf(), size, modified_secs);
    if let Ok(guard) = visual_cache().lock() {
        if let Some(sig) = guard.get(&key) {
            return Some(sig.clone());
        }
    }
    let sig = compute_visual_signature(path)?;
    if let Ok(mut guard) = visual_cache().lock() {
        if guard.len() >= MAX_VISUAL_CACHE {
            guard.clear();
        }
        guard.insert(key, sig.clone());
    }
    Some(sig)
}

fn compute_visual_signature(path: &Path) -> Option<VisualSignature> {
    let dims = read_image_dims(path);
    let pb = gdk4::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 32, 32, false).ok()?;
    let w = pb.width() as usize;
    let h = pb.height() as usize;
    let n_ch = pb.n_channels() as usize;
    let stride = pb.rowstride() as usize;
    if w == 0 || h == 0 || n_ch < 3 {
        return None;
    }
    let has_alpha_ch = pb.has_alpha() && n_ch >= 4;

    let mut hue_hist = [0.0f32; 12];
    let mut dark_cnt = 0.0f32;
    let mut light_cnt = 0.0f32;
    let mut gray_cnt = 0.0f32;
    let mut brown_cnt = 0.0f32;
    let mut sat_sum = 0.0f32;
    let mut lum_sum = 0.0f32;
    let mut total_px = 0.0f32;
    let mut found_alpha = false;

    // 9×8 grayscale grid for 64-bit perceptual difference hash (dHash)
    let mut grid = [0.0f32; 72];
    let mut grid_w = [0.0f32; 72];

    {
        let pixels = unsafe { pb.pixels() };
        for y in 0..h {
            let row_off = y * stride;
            for x in 0..w {
                let off = row_off + x * n_ch;
                if off + 2 >= pixels.len() {
                    continue;
                }
                let r = pixels[off] as f32 / 255.0;
                let g = pixels[off + 1] as f32 / 255.0;
                let b = pixels[off + 2] as f32 / 255.0;
                if has_alpha_ch && off + 3 < pixels.len() {
                    let a = pixels[off + 3];
                    if a < 245 {
                        found_alpha = true;
                    }
                    if a < 24 {
                        continue;
                    }
                }
                let lum = 0.299 * r + 0.587 * g + 0.114 * b;
                let max_c = r.max(g).max(b);
                let min_c = r.min(g).min(b);
                let delta = max_c - min_c;
                let sat = if max_c > 0.001 { delta / max_c } else { 0.0 };

                total_px += 1.0;
                lum_sum += lum;
                sat_sum += sat;

                if lum < 0.24 {
                    dark_cnt += 1.0;
                } else if lum > 0.78 && sat < 0.25 {
                    light_cnt += 1.0;
                }
                if sat < 0.16 {
                    gray_cnt += 1.0;
                } else {
                    let hue_deg = if delta < 0.001 {
                        0.0
                    } else if (max_c - r).abs() < 0.001 {
                        60.0 * (((g - b) / delta).rem_euclid(6.0))
                    } else if (max_c - g).abs() < 0.001 {
                        60.0 * (((b - r) / delta) + 2.0)
                    } else {
                        60.0 * (((r - g) / delta) + 4.0)
                    };
                    let bin = ((hue_deg / 30.0).floor() as usize).min(11);
                    hue_hist[bin] += sat;
                    if (15.0..=50.0).contains(&hue_deg) && (0.18..=0.58).contains(&lum) && sat >= 0.25
                    {
                        brown_cnt += 1.0;
                    }
                }

                let gx = (x * 9 / w).min(8);
                let gy = (y * 8 / h).min(7);
                let gi = gy * 9 + gx;
                grid[gi] += lum;
                grid_w[gi] += 1.0;
            }
        }
    }

    if total_px < 1.0 {
        return None;
    }

    let hist_sum: f32 = hue_hist.iter().sum();
    if hist_sum > 0.001 {
        for b in &mut hue_hist {
            *b /= hist_sum;
        }
    }

    let mut dhash = 0u64;
    let mut bit = 0u32;
    for gy in 0..8 {
        for gx in 0..8 {
            let l_idx = gy * 9 + gx;
            let r_idx = l_idx + 1;
            let lv = if grid_w[l_idx] > 0.0 {
                grid[l_idx] / grid_w[l_idx]
            } else {
                0.0
            };
            let rv = if grid_w[r_idx] > 0.0 {
                grid[r_idx] / grid_w[r_idx]
            } else {
                0.0
            };
            if lv > rv {
                dhash |= 1u64 << bit;
            }
            bit += 1;
        }
    }

    let aspect = dims
        .filter(|(_, dh)| *dh > 0)
        .map(|(dw, dh)| dw as f32 / dh as f32)
        .unwrap_or(1.0);

    Some(VisualSignature {
        dhash,
        hue_hist,
        dark_frac: dark_cnt / total_px,
        light_frac: light_cnt / total_px,
        gray_frac: gray_cnt / total_px,
        warm_brown_frac: brown_cnt / total_px,
        avg_sat: sat_sum / total_px,
        avg_lum: lum_sum / total_px,
        has_alpha: found_alpha,
        aspect,
        dims,
    })
}

fn compare_visual_sigs(
    a: &VisualSignature,
    b: &VisualSignature,
    reasons: &mut Vec<&'static str>,
) -> f64 {
    let dist = (a.dhash ^ b.dhash).count_ones();
    let dhash_sim = 1.0 - (dist as f64 / 64.0);

    // Histogram intersection for color palette similarity
    let mut pal_inter = 0.0f64;
    for i in 0..12 {
        pal_inter += a.hue_hist[i].min(b.hue_hist[i]) as f64;
    }
    let lum_sim = 1.0 - (a.avg_lum - b.avg_lum).abs().min(1.0) as f64;
    let sat_sim = 1.0 - (a.avg_sat - b.avg_sat).abs().min(1.0) as f64;
    let palette_sim = pal_inter * 0.65 + lum_sim * 0.2 + sat_sim * 0.15;

    let aspect_ratio = (a.aspect.max(0.05) / b.aspect.max(0.05)).max(b.aspect.max(0.05) / a.aspect.max(0.05));
    let aspect_sim = (1.0 / aspect_ratio as f64).clamp(0.0, 1.0);

    if dist <= 6 {
        push_reason(reasons, "near duplicate");
    } else if dhash_sim >= 0.72 {
        push_reason(reasons, "similar layout");
    }
    if pal_inter >= 0.52 {
        push_reason(reasons, "matching colors");
    }
    if aspect_sim >= 0.90 {
        push_reason(reasons, "same aspect");
    }

    (0.55 * dhash_sim + 0.35 * palette_sim + 0.10 * aspect_sim).clamp(0.0, 1.0)
}

fn score_visual_attributes(
    sig: &VisualSignature,
    q: &VisualQuery,
    reasons: &mut Vec<&'static str>,
) -> f64 {
    let mut total = 0.0f64;
    let mut checks = 0usize;
    let mut hits = 0usize;

    if !q.hue_bins.is_empty() {
        checks += 1;
        let mass: f32 = q.hue_bins.iter().map(|&b| sig.hue_hist[b]).sum();
        if mass >= 0.24 && sig.avg_sat >= 0.16 {
            hits += 1;
            total += (mass as f64 * 90.0).min(68.0);
            push_reason(reasons, "color");
        }
    }
    if q.want_warm_brown {
        checks += 1;
        if sig.warm_brown_frac >= 0.18 {
            hits += 1;
            total += (sig.warm_brown_frac as f64 * 120.0).min(56.0);
            push_reason(reasons, "color");
        }
    }
    if q.want_dark {
        checks += 1;
        if sig.avg_lum <= 0.36 || sig.dark_frac >= 0.45 {
            hits += 1;
            total += ((1.0 - sig.avg_lum as f64) * 58.0).min(54.0);
            push_reason(reasons, "dark");
        }
    }
    if q.want_bright {
        checks += 1;
        if sig.avg_lum >= 0.64 || sig.light_frac >= 0.40 {
            hits += 1;
            total += (sig.avg_lum as f64 * 58.0).min(54.0);
            push_reason(reasons, "bright");
        }
    }
    if q.want_gray {
        checks += 1;
        if sig.gray_frac >= 0.68 || sig.avg_sat <= 0.14 {
            hits += 1;
            total += (sig.gray_frac as f64 * 56.0).min(54.0);
            push_reason(reasons, "monochrome");
        }
    }
    if q.want_vibrant {
        checks += 1;
        if sig.avg_sat >= 0.45 {
            hits += 1;
            total += (sig.avg_sat as f64 * 62.0).min(52.0);
            push_reason(reasons, "vibrant");
        }
    }
    if q.want_alpha {
        checks += 1;
        if sig.has_alpha {
            hits += 1;
            total += 48.0;
            push_reason(reasons, "alpha");
        }
    }
    if let Some(ref asp) = q.aspect {
        checks += 1;
        let ok = match asp {
            AspectIntent::Landscape => sig.aspect >= 1.2,
            AspectIntent::Portrait => sig.aspect <= 0.85,
            AspectIntent::Square => (0.85..=1.18).contains(&sig.aspect),
            AspectIntent::Panoramic => sig.aspect >= 2.0,
        };
        if ok {
            hits += 1;
            total += 40.0;
            push_reason(reasons, "aspect");
        }
    }
    if let Some(ref res) = q.res {
        checks += 1;
        if let Some((dw, dh)) = sig.dims {
            let ok = match res {
                ResIntent::HighRes => dw.max(dh) >= 1280,
                ResIntent::SmallIcon => dw.max(dh) <= 512,
            };
            if ok {
                hits += 1;
                total += 36.0;
                push_reason(reasons, "resolution");
            }
        }
    }

    if checks > 0 && hits == 0 {
        return 0.0;
    }
    if checks > 1 && hits == checks {
        total += 16.0;
    }
    total
}

/// Lightweight safe header parser returning `(width, height)` for PNG, GIF, BMP, and JPEG.
fn read_image_dims(path: &Path) -> Option<(u32, u32)> {
    let mut file = File::open(path).ok()?;
    let mut buf = [0u8; 64];
    let n = file.read(&mut buf).ok()?;
    if n < 10 {
        return None;
    }
    // PNG: 8-byte sig + IHDR length + "IHDR" + u32 BE width + u32 BE height
    if n >= 24 && buf.get(..8) == Some(&[137, 80, 78, 71, 13, 10, 26, 10]) {
        let w = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
        let h = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
        return (w > 0 && h > 0).then_some((w, h));
    }
    // GIF: "GIF87a"/"GIF89a" + u16 LE width + u16 LE height
    if n >= 10 && (buf.get(..6) == Some(b"GIF87a") || buf.get(..6) == Some(b"GIF89a")) {
        let w = u16::from_le_bytes([buf[6], buf[7]]) as u32;
        let h = u16::from_le_bytes([buf[8], buf[9]]) as u32;
        return (w > 0 && h > 0).then_some((w, h));
    }
    // BMP: "BM" + ... + i32 LE width @ 18 + i32 LE height @ 22
    if n >= 26 && buf.get(..2) == Some(b"BM") {
        let w = i32::from_le_bytes([buf[18], buf[19], buf[20], buf[21]]).unsigned_abs();
        let h = i32::from_le_bytes([buf[22], buf[23], buf[24], buf[25]]).unsigned_abs();
        return (w > 0 && h > 0).then_some((w, h));
    }
    // JPEG: scan SOF0..SOF3 markers up to first 64 KiB
    if buf.get(..2) == Some(&[0xFF, 0xD8]) {
        let mut f = File::open(path).ok()?;
        let mut jbuf = Vec::new();
        let mut handle = f.by_ref().take(65_536);
        handle.read_to_end(&mut jbuf).ok()?;
        let mut i = 2usize;
        while i + 9 < jbuf.len() {
            if jbuf[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = jbuf[i + 1];
            if marker == 0xD8 || marker == 0xD9 || marker == 0x01 || (0xD0..=0xD7).contains(&marker)
            {
                i += 2;
                continue;
            }
            if marker == 0xFF {
                i += 1;
                continue;
            }
            let seg_len = u16::from_be_bytes([jbuf[i + 2], jbuf[i + 3]]) as usize;
            if matches!(marker, 0xC0 | 0xC1 | 0xC2 | 0xC3) && i + 8 < jbuf.len() {
                let h = u16::from_be_bytes([jbuf[i + 5], jbuf[i + 6]]) as u32;
                let w = u16::from_be_bytes([jbuf[i + 7], jbuf[i + 8]]) as u32;
                return (w > 0 && h > 0).then_some((w, h));
            }
            if seg_len < 2 {
                break;
            }
            i = i.saturating_add(2 + seg_len);
        }
    }
    None
}
