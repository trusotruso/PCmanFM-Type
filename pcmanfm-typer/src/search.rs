//! Local offline hybrid lexical + semantic recursive file search engine.
//! Combines identifier tokenization, lightweight English stemming, curated concept/synonym
//! expansion, natural-language recency/size intents, trigram fuzzy matching, and optional
//! text-content snippet indexing — with zero external API keys or extra crates.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SCANNED_ENTRIES: usize = 30_000;
const MAX_RESULTS: usize = 200;
const MAX_CONTENT_BYTES: u64 = 256 * 1024;
const MAX_DEPTH: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Semantic,
    ExactName,
}

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub root: PathBuf,
    pub query: String,
    pub mode: SearchMode,
    pub include_hidden: bool,
    pub include_contents: bool,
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

struct ParsedQuery {
    raw_lower: String,
    tokens: Vec<String>,
    stems: Vec<String>,
    expanded_terms: HashSet<String>,
    expanded_exts: HashSet<String>,
    time_intent: Option<TimeIntent>,
    size_intent: Option<SizeIntent>,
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
            now_secs,
        }
    }

    fn is_empty(&self) -> bool {
        self.tokens.is_empty() && self.time_intent.is_none() && self.size_intent.is_none()
    }
}

pub fn spawn_search(
    opts: SearchOptions,
    cancel: Arc<AtomicBool>,
) -> mpsc::Receiver<SearchEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let parsed = ParsedQuery::parse(&opts.query);
        if parsed.is_empty() {
            let _ = tx.send(SearchEvent::Done {
                scanned: 0,
                cancelled: false,
                results: Vec::new(),
            });
            return;
        }

        let mut stack: Vec<(PathBuf, usize)> = vec![(opts.root.clone(), 0)];
        let mut scanned = 0usize;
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
