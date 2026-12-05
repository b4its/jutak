use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub const MAX_PREVIEW_BYTES: usize = 1024 * 1024;
pub const MAX_COMPETITION_LINK_LEN: usize = 300;

const LINK_FIELD_PRIORITY: &[&str] = &[
    "link",
    "url_domain",
    "url_domain_tujuan",
    "url_terbaik",
    "source_link",
    "url",
    "website",
    "bentuk_catat",
    "domain",
    "seed_domain",
    "seed_domain_dugaan",
];

const MAX_DUPLICATE_LINK_SAMPLES: usize = 100;

const MULTI_LABEL_PUBLIC_SUFFIXES: &[&str] = &[
    "co.id", "or.id", "ac.id", "go.id", "net.id", "web.id", "my.id", "sch.id", "biz.id",
    "ponpes.id", "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "net.au", "org.au", "co.jp",
    "ne.jp", "or.jp", "com.sg", "com.my", "com.br", "com.tw", "com.hk",
];

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct DuplicateLinkSample {
    pub canonical: String,
    pub total_occurrences: usize,
    pub first_row: usize,
    pub duplicate_rows: Vec<usize>,
    pub raw_examples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct MergeLinkAudit {
    pub checked_records: usize,
    pub unique_links: usize,
    pub unique_registered_domains: usize,
    pub duplicate_rows_found: usize,
    pub duplicate_links_removed: usize,
    pub domain_farm_duplicates_found: usize,
    pub domain_farm_removed: usize,
    pub invalid_rule_rows: usize,
    pub missing_scheme_rows: usize,
    pub sample_duplicates: Vec<DuplicateLinkSample>,
}

fn strip_prefix_ignore_ascii_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// Canonicalizes a link or domain according to competition duplicate rules:
/// strips `http://` / `https://`, strips leading `www.`, lowercases domain only,
/// preserves path case sensitivity, drops `?query` and `#fragment`, and strips trailing `/`.
pub fn canonicalize_competition_link(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let after_scheme = strip_prefix_ignore_ascii_case(trimmed, "https://")
        .or_else(|| strip_prefix_ignore_ascii_case(trimmed, "http://"))
        .unwrap_or(trimmed);

    let before_qf = match after_scheme.find(['?', '#']) {
        Some(idx) => &after_scheme[..idx],
        None => after_scheme,
    };

    let (raw_host, raw_path) = match before_qf.find('/') {
        Some(idx) => (&before_qf[..idx], &before_qf[idx..]),
        None => (before_qf, ""),
    };

    let host_no_www = strip_prefix_ignore_ascii_case(raw_host, "www.").unwrap_or(raw_host);
    let mut out = String::with_capacity(host_no_www.len() + raw_path.len());
    out.push_str(&host_no_www.to_ascii_lowercase());
    out.push_str(raw_path);
    out.trim_end_matches('/').to_string()
}

/// Extracts the registrable apex/root domain for Hackathon 303 Domain Farm checks
/// (e.g., `a.slot123.xyz` and `b.slot123.xyz` both collapse to `slot123.xyz`).
pub fn extract_registered_domain(raw: &str) -> String {
    let canonical = canonicalize_competition_link(raw);
    if canonical.is_empty() {
        return String::new();
    }
    let host_port = canonical.split('/').next().unwrap_or("");
    let bare = host_port
        .rsplit('@')
        .next()
        .unwrap_or(host_port)
        .split(':')
        .next()
        .unwrap_or("");
    if bare.parse::<std::net::Ipv4Addr>().is_ok() {
        return bare.to_string();
    }
    let labels: Vec<&str> = bare.split('.').filter(|s| !s.is_empty()).collect();
    if labels.len() <= 2 {
        return bare.to_string();
    }
    let last_two = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    if MULTI_LABEL_PUBLIC_SUFFIXES.contains(&last_two.as_str()) && labels.len() >= 3 {
        format!("{}.{}", labels[labels.len() - 3], last_two)
    } else {
        last_two
    }
}

pub fn check_competition_link_rules(raw: &str) -> (bool, bool) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (false, false);
    }

    let (has_http_scheme, after_scheme) =
        if let Some(rest) = strip_prefix_ignore_ascii_case(trimmed, "https://") {
            (true, rest)
        } else if let Some(rest) = strip_prefix_ignore_ascii_case(trimmed, "http://") {
            (true, rest)
        } else {
            if trimmed.contains("://")
                || strip_prefix_ignore_ascii_case(trimmed, "javascript:").is_some()
                || strip_prefix_ignore_ascii_case(trimmed, "data:").is_some()
                || strip_prefix_ignore_ascii_case(trimmed, "mailto:").is_some()
            {
                return (false, false);
            }
            (false, trimmed)
        };

    if trimmed.chars().count() > MAX_COMPETITION_LINK_LEN
        || trimmed.chars().any(char::is_whitespace)
    {
        return (false, has_http_scheme);
    }

    let before_qf = match after_scheme.find(['?', '#']) {
        Some(idx) => &after_scheme[..idx],
        None => after_scheme,
    };
    let authority = before_qf.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.starts_with('[') {
        return (false, has_http_scheme);
    }
    if authority.contains(':') {
        return (false, has_http_scheme);
    }

    let host = authority.to_ascii_lowercase();
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::Ipv4Addr>().is_ok()
        || host.chars().all(|c| c.is_ascii_digit())
    {
        return (false, has_http_scheme);
    }

    let valid_host = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.split('.').all(|lbl| {
            !lbl.is_empty()
                && !lbl.starts_with('-')
                && !lbl.ends_with('-')
                && lbl
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || !c.is_ascii())
        });

    (valid_host, has_http_scheme)
}

#[derive(Default)]
struct LinkAuditTracker {
    checked_records: usize,
    duplicate_rows_found: usize,
    duplicate_links_removed: usize,
    domain_farm_duplicates_found: usize,
    domain_farm_removed: usize,
    invalid_rule_rows: usize,
    missing_scheme_rows: usize,
    seen: HashMap<String, (usize, Option<usize>)>,
    seen_apex: HashSet<String>,
    samples: Vec<DuplicateLinkSample>,
    candidate_seq: usize,
}

impl LinkAuditTracker {
    /// Inspects one record's link; returns `true` if record should be kept in merged output.
    fn visit(
        &mut self,
        raw_link: Option<&str>,
        deduplicate_by_link: bool,
        deduplicate_domain_farm: bool,
    ) -> bool {
        let Some(raw) = raw_link.map(str::trim).filter(|s| !s.is_empty()) else {
            return true;
        };
        self.candidate_seq += 1;
        let row_num = self.candidate_seq;
        self.checked_records += 1;

        let (struct_ok, has_scheme) = check_competition_link_rules(raw);
        if !struct_ok {
            self.invalid_rule_rows += 1;
        }
        if !has_scheme {
            self.missing_scheme_rows += 1;
        }

        let canonical = canonicalize_competition_link(raw);
        if canonical.is_empty() {
            return true;
        }

        let apex = extract_registered_domain(&canonical);
        let is_exact_dup = if let Some((first_row, sample_slot)) = self.seen.get_mut(&canonical) {
            self.duplicate_rows_found += 1;
            if let Some(existing_idx) = *sample_slot {
                let sample = &mut self.samples[existing_idx];
                sample.total_occurrences += 1;
                if sample.duplicate_rows.len() < 12 {
                    sample.duplicate_rows.push(row_num);
                }
                if sample.raw_examples.len() < 4 && !sample.raw_examples.iter().any(|x| x == raw) {
                    sample.raw_examples.push(raw.to_string());
                }
            } else if self.samples.len() < MAX_DUPLICATE_LINK_SAMPLES {
                let new_idx = self.samples.len();
                self.samples.push(DuplicateLinkSample {
                    canonical: canonical.clone(),
                    total_occurrences: 2,
                    first_row: *first_row,
                    duplicate_rows: vec![row_num],
                    raw_examples: vec![raw.to_string()],
                });
                *sample_slot = Some(new_idx);
            }
            true
        } else {
            if self.samples.capacity() == 0 {
                self.samples.reserve(32);
            }
            self.seen.insert(canonical, (row_num, None));
            false
        };

        let is_apex_dup = !apex.is_empty() && !self.seen_apex.insert(apex);
        if is_apex_dup && !is_exact_dup {
            self.domain_farm_duplicates_found += 1;
        }

        if is_exact_dup && deduplicate_by_link {
            self.duplicate_links_removed += 1;
            return false;
        }
        if is_apex_dup && deduplicate_domain_farm {
            self.domain_farm_removed += 1;
            return false;
        }
        true
    }

    fn finish(self) -> MergeLinkAudit {
        MergeLinkAudit {
            checked_records: self.checked_records,
            unique_links: self.seen.len(),
            unique_registered_domains: self.seen_apex.len(),
            duplicate_rows_found: self.duplicate_rows_found,
            duplicate_links_removed: self.duplicate_links_removed,
            domain_farm_duplicates_found: self.domain_farm_duplicates_found,
            domain_farm_removed: self.domain_farm_removed,
            invalid_rule_rows: self.invalid_rule_rows,
            missing_scheme_rows: self.missing_scheme_rows,
            sample_duplicates: self.samples,
        }
    }
}

pub(crate) fn find_link_column_order(headers: &[String]) -> Vec<usize> {
    let mut cols = Vec::new();
    for target in LINK_FIELD_PRIORITY {
        if let Some(pos) = headers
            .iter()
            .position(|h| h.trim().eq_ignore_ascii_case(target))
        {
            cols.push(pos);
        }
    }
    cols
}

pub(crate) fn extract_link_from_row<'a>(row: &'a [String], col_order: &[usize]) -> Option<&'a str> {
    for &idx in col_order {
        if let Some(val) = row.get(idx) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

pub(crate) fn extract_link_from_json_item(item: &Value) -> Option<String> {
    let obj = item.as_object()?;
    for target in LINK_FIELD_PRIORITY {
        for (k, v) in obj {
            if k.trim().eq_ignore_ascii_case(target)
                && let Some(s) = v.as_str()
            {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMode {
    Csv,
    Json,
    AllToJson,
    AllToCsv,
}

impl MergeMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "csv" => Ok(Self::Csv),
            "json" => Ok(Self::Json),
            "all_to_json" | "unified_json" => Ok(Self::AllToJson),
            "all_to_csv" | "unified_csv" => Ok(Self::AllToCsv),
            other => Err(format!(
                "Unsupported merge mode \"{other}\". Expected: csv, json, all_to_json, or all_to_csv."
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::AllToJson => "all_to_json",
            Self::AllToCsv => "all_to_csv",
        }
    }

    pub fn output_ext(self) -> &'static str {
        match self {
            Self::Csv | Self::AllToCsv => "csv",
            Self::Json | Self::AllToJson => "json",
        }
    }

    pub fn allows_csv_sources(self) -> bool {
        matches!(self, Self::Csv | Self::AllToJson | Self::AllToCsv)
    }

    pub fn allows_json_sources(self) -> bool {
        matches!(self, Self::Json | Self::AllToJson | Self::AllToCsv)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MergeOptions {
    pub include_source: bool,
    pub deduplicate: bool,
    pub deduplicate_by_link: bool,
    pub deduplicate_domain_farm: bool,
    pub skip_invalid: bool,
    pub pretty_json: bool,
}

impl Default for MergeOptions {
    fn default() -> Self {
        Self {
            include_source: false,
            deduplicate: false,
            deduplicate_by_link: false,
            deduplicate_domain_farm: false,
            skip_invalid: true,
            pretty_json: true,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MergeResultPayload {
    pub output_format: String,
    pub bytes: Vec<u8>,
    pub source_file_count: usize,
    pub merged_file_count: usize,
    pub skipped_count: usize,
    pub source_files: Vec<String>,
    pub skipped_files: Vec<String>,
    pub record_count: usize,
    pub field_count: usize,
    pub fields: Vec<String>,
    pub preview_text: String,
    pub preview_truncated: bool,
    pub link_audit: MergeLinkAudit,
}

fn strip_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{FEFF}').unwrap_or(raw)
}

pub fn truncate_utf8_preview(bytes: &[u8], max_bytes: usize) -> (String, bool) {
    if bytes.len() <= max_bytes {
        return (String::from_utf8_lossy(bytes).into_owned(), false);
    }

    let mut end = max_bytes;
    while end > 0 && std::str::from_utf8(&bytes[..end]).is_err() {
        // Walk back at most 3 bytes to find a valid UTF-8 boundary
        if max_bytes - end >= 4 {
            break;
        }
        end -= 1;
    }

    let text = String::from_utf8_lossy(&bytes[..end]).into_owned();
    (text, true)
}

fn detect_csv_delimiter(normalized: &str) -> char {
    let mut commas = 0usize;
    let mut semis = 0usize;
    let mut tabs = 0usize;
    let mut in_quotes = false;
    let mut chars = normalized.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    let _ = chars.next();
                } else {
                    in_quotes = false;
                }
            }
            continue;
        }

        match ch {
            '"' => in_quotes = true,
            '\n' => break,
            ',' => commas += 1,
            ';' => semis += 1,
            '\t' => tabs += 1,
            _ => {}
        }
    }

    if tabs > commas && tabs >= 1 {
        '\t'
    } else if semis > commas && commas == 0 {
        ';'
    } else {
        ','
    }
}

pub fn parse_csv_rows(raw_text: &str) -> Result<Vec<Vec<String>>, String> {
    let clean = strip_bom(raw_text)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return Err("CSV file is empty".to_string());
    }

    let delimiter = detect_csv_delimiter(trimmed);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell = String::new();
    let mut in_quotes = false;
    let mut chars = trimmed.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current_cell.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current_cell.push(ch);
            }
            continue;
        }

        if ch == '"' {
            in_quotes = true;
        } else if ch == delimiter {
            current_row.push(current_cell.trim().to_string());
            current_cell.clear();
        } else if ch == '\n' {
            current_row.push(current_cell.trim().to_string());
            rows.push(std::mem::take(&mut current_row));
            current_cell.clear();
        } else {
            current_cell.push(ch);
        }
    }

    if !current_cell.is_empty() || !current_row.is_empty() {
        current_row.push(current_cell.trim().to_string());
        rows.push(current_row);
    }

    let filtered: Vec<Vec<String>> = rows
        .into_iter()
        .filter(|row| row.iter().any(|cell| !cell.is_empty()))
        .collect();

    if filtered.is_empty() {
        return Err("CSV contains no header or data rows".to_string());
    }

    let header_len = filtered[0].len();
    let has_delimiter = header_len > 1 || trimmed.contains(delimiter);
    if !has_delimiter && filtered.len() == 1 {
        return Err("CSV requires delimited header columns".to_string());
    }

    Ok(filtered)
}

fn disambiguate_headers(raw_headers: &[String]) -> Vec<String> {
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::with_capacity(raw_headers.len());

    for (idx, raw) in raw_headers.iter().enumerate() {
        let base = if raw.trim().is_empty() {
            format!("column_{}", idx + 1)
        } else {
            raw.trim().to_string()
        };

        let count = used.entry(base.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            out.push(base);
        } else {
            out.push(format!("{base}_{}", *count));
        }
    }

    out
}

fn escape_csv_cell(cell: &str) -> String {
    if cell.contains([',', '"', '\n', '\r']) {
        let escaped = cell.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        cell.to_string()
    }
}

fn write_csv_row(buf: &mut String, cells: &[String]) {
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            buf.push(',');
        }
        buf.push_str(&escape_csv_cell(cell));
    }
    buf.push('\n');
}

fn csv_cell_from_json(val: &Value) -> String {
    match val {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => serde_json::to_string(val).unwrap_or_default(),
    }
}

fn parse_json_value(raw_text: &str) -> Result<Value, String> {
    let clean = strip_bom(raw_text).trim();
    if clean.is_empty() {
        return Err("JSON file is empty".to_string());
    }
    let val: Value =
        serde_json::from_str(clean).map_err(|e| format!("Invalid JSON syntax: {e}"))?;
    match &val {
        Value::Array(_) | Value::Object(_) => Ok(val),
        _ => Err("JSON root must be an object {...} or array [...]".to_string()),
    }
}

fn read_text_for_merge(disk_path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(disk_path).map_err(|e| format!("failed reading file ({e})"))?;
    let text = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    };
    if text.contains('\0') {
        return Err("binary NUL bytes detected in text dataset".to_string());
    }
    Ok(text)
}

fn file_ext_lower(rel_path: &str) -> &str {
    rel_path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .trim()
}

pub fn merge_files_blocking(
    mode: MergeMode,
    files: &[(String, PathBuf)],
    options: MergeOptions,
) -> Result<MergeResultPayload, String> {
    if files.is_empty() {
        return Err("No uploaded files available to merge".to_string());
    }

    match mode {
        MergeMode::Csv | MergeMode::AllToCsv => merge_into_csv(mode, files, options),
        MergeMode::Json | MergeMode::AllToJson => merge_into_json(mode, files, options),
    }
}

fn merge_into_csv(
    mode: MergeMode,
    files: &[(String, PathBuf)],
    options: MergeOptions,
) -> Result<MergeResultPayload, String> {
    let mut global_headers: Vec<String> = Vec::new();
    let mut header_index: HashMap<String, usize> = HashMap::new();
    let mut staged_rows: Vec<(String, Vec<(usize, String)>)> = Vec::new();
    let mut merged_files: Vec<String> = Vec::new();
    let mut skipped_files: Vec<String> = Vec::new();

    let mut ensure_col = |name: &str| -> usize {
        if let Some(&idx) = header_index.get(name) {
            idx
        } else {
            let idx = global_headers.len();
            global_headers.push(name.to_string());
            header_index.insert(name.to_string(), idx);
            idx
        }
    };

    for (rel_path, disk_path) in files {
        let is_csv = file_ext_lower(rel_path).eq_ignore_ascii_case("csv");
        let is_json = file_ext_lower(rel_path).eq_ignore_ascii_case("json");

        if is_csv && !mode.allows_csv_sources() {
            continue;
        }
        if is_json && !mode.allows_json_sources() {
            continue;
        }
        if !is_csv && !is_json {
            let reason = format!("{rel_path}: unsupported file type");
            if !options.skip_invalid {
                return Err(reason);
            }
            skipped_files.push(reason);
            continue;
        }

        let raw_text = match read_text_for_merge(disk_path) {
            Ok(text) => text,
            Err(err) => {
                let reason = format!("{rel_path}: {err}");
                if !options.skip_invalid {
                    return Err(reason);
                }
                skipped_files.push(reason);
                continue;
            }
        };

        if is_csv {
            match parse_csv_rows(&raw_text) {
                Ok(rows) => {
                    let file_headers = disambiguate_headers(&rows[0]);
                    let col_map: Vec<usize> =
                        file_headers.iter().map(|h| ensure_col(h)).collect();

                    for row in rows.into_iter().skip(1) {
                        let mut cells = Vec::with_capacity(col_map.len());
                        for (pos, &global_idx) in col_map.iter().enumerate() {
                            let val = row.get(pos).cloned().unwrap_or_default();
                            if !val.is_empty() {
                                cells.push((global_idx, val));
                            }
                        }
                        staged_rows.push((rel_path.clone(), cells));
                    }
                    merged_files.push(rel_path.clone());
                }
                Err(err) => {
                    let reason = format!("{rel_path}: {err}");
                    if !options.skip_invalid {
                        return Err(reason);
                    }
                    skipped_files.push(reason);
                }
            }
        } else {
            match parse_json_value(&raw_text) {
                Ok(val) => {
                    let items: Vec<Value> = match val {
                        Value::Array(arr) => arr,
                        Value::Object(_) => vec![val],
                        _ => Vec::new(),
                    };

                    for item in items {
                        let mut cells = Vec::new();
                        match item {
                            Value::Object(map) => {
                                for (k, v) in map {
                                    let global_idx = ensure_col(&k);
                                    let cell = csv_cell_from_json(&v);
                                    if !cell.is_empty() {
                                        cells.push((global_idx, cell));
                                    }
                                }
                            }
                            other => {
                                let global_idx = ensure_col("value");
                                let cell = csv_cell_from_json(&other);
                                if !cell.is_empty() {
                                    cells.push((global_idx, cell));
                                }
                            }
                        }
                        staged_rows.push((rel_path.clone(), cells));
                    }
                    merged_files.push(rel_path.clone());
                }
                Err(err) => {
                    let reason = format!("{rel_path}: {err}");
                    if !options.skip_invalid {
                        return Err(reason);
                    }
                    skipped_files.push(reason);
                }
            }
        }
    }

    if merged_files.is_empty() {
        let first_err = skipped_files
            .first()
            .cloned()
            .unwrap_or_else(|| "No valid CSV or JSON files found to merge".to_string());
        return Err(first_err);
    }

    let source_col_name = if options.include_source {
        if global_headers.iter().any(|h| h == "_source_file") {
            Some("_merge_source".to_string())
        } else {
            Some("_source_file".to_string())
        }
    } else {
        None
    };

    let mut final_headers = Vec::with_capacity(global_headers.len() + 1);
    if let Some(ref src_col) = source_col_name {
        final_headers.push(src_col.clone());
    }
    final_headers.extend(global_headers.iter().cloned());

    let mut csv_out = String::new();
    write_csv_row(&mut csv_out, &final_headers);

    let mut seen_rows: HashSet<Vec<String>> = HashSet::new();
    let mut link_tracker = LinkAuditTracker::default();
    let link_col_order = find_link_column_order(&global_headers);
    let mut record_count = 0usize;
    let data_col_count = global_headers.len();

    for (src_path, sparse_cells) in staged_rows {
        let mut data_row = vec![String::new(); data_col_count];
        for (idx, val) in sparse_cells {
            if idx < data_col_count {
                data_row[idx] = val;
            }
        }

        if options.deduplicate && !seen_rows.insert(data_row.clone()) {
            continue;
        }

        if !link_tracker.visit(
            extract_link_from_row(&data_row, &link_col_order),
            options.deduplicate_by_link,
            options.deduplicate_domain_farm,
        ) {
            continue;
        }

        record_count += 1;
        if source_col_name.is_some() {
            let mut full_row = Vec::with_capacity(data_col_count + 1);
            full_row.push(src_path);
            full_row.extend(data_row);
            write_csv_row(&mut csv_out, &full_row);
        } else {
            write_csv_row(&mut csv_out, &data_row);
        }
    }

    let link_audit = link_tracker.finish();
    let bytes = csv_out.into_bytes();
    let (preview_text, preview_truncated) = truncate_utf8_preview(&bytes, MAX_PREVIEW_BYTES);
    let field_count = final_headers.len();
    let fields: Vec<String> = final_headers.into_iter().take(128).collect();

    Ok(MergeResultPayload {
        output_format: "csv".to_string(),
        bytes,
        source_file_count: files.len(),
        merged_file_count: merged_files.len(),
        skipped_count: skipped_files.len(),
        source_files: merged_files,
        skipped_files,
        record_count,
        field_count,
        fields,
        preview_text,
        preview_truncated,
        link_audit,
    })
}

fn merge_into_json(
    mode: MergeMode,
    files: &[(String, PathBuf)],
    options: MergeOptions,
) -> Result<MergeResultPayload, String> {
    let mut merged_items: Vec<Value> = Vec::new();
    let mut seen_canonical: HashSet<String> = HashSet::new();
    let mut link_tracker = LinkAuditTracker::default();
    let mut field_set: Vec<String> = Vec::new();
    let mut field_seen: HashSet<String> = HashSet::new();
    let mut merged_files: Vec<String> = Vec::new();
    let mut skipped_files: Vec<String> = Vec::new();

    let mut push_item = |mut item: Value, src_path: &str| {
        if options.deduplicate {
            let key = serde_json::to_string(&item).unwrap_or_default();
            if !seen_canonical.insert(key) {
                return;
            }
        }

        let extracted = extract_link_from_json_item(&item);
        if !link_tracker.visit(
            extracted.as_deref(),
            options.deduplicate_by_link,
            options.deduplicate_domain_farm,
        ) {
            return;
        }

        if options.include_source {
            item = match item {
                Value::Object(mut map) => {
                    if !map.contains_key("_source_file") {
                        map.insert("_source_file".to_string(), Value::String(src_path.to_string()));
                    } else {
                        map.insert(
                            "_merge_source".to_string(),
                            Value::String(src_path.to_string()),
                        );
                    }
                    Value::Object(map)
                }
                other => {
                    let mut wrapper = Map::new();
                    wrapper.insert(
                        "_source_file".to_string(),
                        Value::String(src_path.to_string()),
                    );
                    wrapper.insert("value".to_string(), other);
                    Value::Object(wrapper)
                }
            };
        }

        if let Value::Object(ref map) = item {
            for k in map.keys() {
                if field_seen.insert(k.clone()) && field_set.len() < 128 {
                    field_set.push(k.clone());
                }
            }
        }

        merged_items.push(item);
    };

    for (rel_path, disk_path) in files {
        let is_csv = file_ext_lower(rel_path).eq_ignore_ascii_case("csv");
        let is_json = file_ext_lower(rel_path).eq_ignore_ascii_case("json");

        if is_csv && !mode.allows_csv_sources() {
            continue;
        }
        if is_json && !mode.allows_json_sources() {
            continue;
        }
        if !is_csv && !is_json {
            let reason = format!("{rel_path}: unsupported file type");
            if !options.skip_invalid {
                return Err(reason);
            }
            skipped_files.push(reason);
            continue;
        }

        let raw_text = match read_text_for_merge(disk_path) {
            Ok(text) => text,
            Err(err) => {
                let reason = format!("{rel_path}: {err}");
                if !options.skip_invalid {
                    return Err(reason);
                }
                skipped_files.push(reason);
                continue;
            }
        };

        if is_json {
            match parse_json_value(&raw_text) {
                Ok(Value::Array(items)) => {
                    for item in items {
                        push_item(item, rel_path);
                    }
                    merged_files.push(rel_path.clone());
                }
                Ok(obj @ Value::Object(_)) => {
                    push_item(obj, rel_path);
                    merged_files.push(rel_path.clone());
                }
                Ok(_) => unreachable!(),
                Err(err) => {
                    let reason = format!("{rel_path}: {err}");
                    if !options.skip_invalid {
                        return Err(reason);
                    }
                    skipped_files.push(reason);
                }
            }
        } else {
            match parse_csv_rows(&raw_text) {
                Ok(rows) => {
                    let file_headers = disambiguate_headers(&rows[0]);
                    for row in rows.into_iter().skip(1) {
                        let mut obj = Map::new();
                        for (idx, h) in file_headers.iter().enumerate() {
                            let val = row.get(idx).cloned().unwrap_or_default();
                            obj.insert(h.clone(), Value::String(val));
                        }
                        push_item(Value::Object(obj), rel_path);
                    }
                    merged_files.push(rel_path.clone());
                }
                Err(err) => {
                    let reason = format!("{rel_path}: {err}");
                    if !options.skip_invalid {
                        return Err(reason);
                    }
                    skipped_files.push(reason);
                }
            }
        }
    }

    if merged_files.is_empty() {
        let first_err = skipped_files
            .first()
            .cloned()
            .unwrap_or_else(|| "No valid CSV or JSON files found to merge".to_string());
        return Err(first_err);
    }

    let link_audit = link_tracker.finish();
    let root = Value::Array(merged_items);
    let bytes = if options.pretty_json {
        serde_json::to_vec_pretty(&root)
    } else {
        serde_json::to_vec(&root)
    }
    .map_err(|e| format!("Failed serializing merged JSON: {e}"))?;

    let record_count = root.as_array().map(|a| a.len()).unwrap_or(0);
    let field_count = field_seen.len();
    let (preview_text, preview_truncated) = truncate_utf8_preview(&bytes, MAX_PREVIEW_BYTES);

    Ok(MergeResultPayload {
        output_format: "json".to_string(),
        bytes,
        source_file_count: files.len(),
        merged_file_count: merged_files.len(),
        skipped_count: skipped_files.len(),
        source_files: merged_files,
        skipped_files,
        record_count,
        field_count,
        fields: field_set.into_iter().take(128).collect(),
        preview_text,
        preview_truncated,
        link_audit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "jutak-merge-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn merges_multiple_csv_files_with_header_alignment_and_delimiters() {
        let dir = make_temp_dir("csv");
        let f1 = dir.join("a.csv");
        let f2 = dir.join("b.csv");

        // File 1 has BOM + comma delimiter
        fs::write(&f1, "\u{FEFF}id,name,role\n1,Alice,admin\n2,\"Bob, Jr\",user\n").unwrap();
        // File 2 has semicolon delimiter and reordered + extra column
        fs::write(&f2, "role;id;email;name\nmod;3;carol@example.com;Carol\nmod;1;alice@dup;Alice\n").unwrap();

        let files = vec![
            ("csv/a.csv".to_string(), f1),
            ("csv/b.csv".to_string(), f2),
        ];

        let merged = merge_files_blocking(
            MergeMode::Csv,
            &files,
            MergeOptions {
                include_source: true,
                deduplicate: false,
                ..Default::default()
            },
        )
        .unwrap();

        let out = String::from_utf8(merged.bytes).unwrap();
        assert_eq!(merged.output_format, "csv");
        assert_eq!(merged.merged_file_count, 2);
        assert_eq!(merged.record_count, 4);
        assert_eq!(
            merged.fields,
            vec!["_source_file", "id", "name", "role", "email"]
        );

        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "_source_file,id,name,role,email");
        assert_eq!(lines[1], "csv/a.csv,1,Alice,admin,");
        assert_eq!(lines[2], "csv/a.csv,2,\"Bob, Jr\",user,");
        assert_eq!(lines[3], "csv/b.csv,3,Carol,mod,carol@example.com");
        assert_eq!(lines[4], "csv/b.csv,1,Alice,mod,alice@dup");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_json_arrays_and_objects_with_dedup() {
        let dir = make_temp_dir("json");
        let f1 = dir.join("1.json");
        let f2 = dir.join("2.json");

        fs::write(
            &f1,
            "\u{FEFF}[{\"id\":1,\"tag\":\"a\"},{\"id\":2,\"tag\":\"b\"}]",
        )
        .unwrap();
        fs::write(&f2, "{\"tag\":\"b\",\"id\":2}").unwrap();

        let files = vec![
            ("json/1.json".to_string(), f1),
            ("json/2.json".to_string(), f2),
        ];

        let merged = merge_files_blocking(
            MergeMode::Json,
            &files,
            MergeOptions {
                include_source: true,
                deduplicate: true,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(merged.output_format, "json");
        assert_eq!(merged.record_count, 2);
        let parsed: Value = serde_json::from_slice(&merged.bytes).unwrap();
        let arr = parsed.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["id"], 1);
        assert_eq!(arr[1]["id"], 2);
        assert_eq!(arr[1]["_source_file"], "json/1.json");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cross_format_unifies_csv_and_json_into_single_file() {
        let dir = make_temp_dir("cross");
        let csv_path = dir.join("one.csv");
        let json_path = dir.join("two.json");

        fs::write(&csv_path, "id,status\n1,active\n").unwrap();
        fs::write(&json_path, "[{\"id\":2,\"status\":\"ready\",\"extra\":true}]").unwrap();

        let files = vec![
            ("csv/one.csv".to_string(), csv_path),
            ("json/two.json".to_string(), json_path),
        ];

        let to_json = merge_files_blocking(
            MergeMode::AllToJson,
            &files,
            MergeOptions::default(),
        )
        .unwrap();
        assert_eq!(to_json.output_format, "json");
        assert_eq!(to_json.merged_file_count, 2);
        assert_eq!(to_json.record_count, 2);

        let to_csv = merge_files_blocking(
            MergeMode::AllToCsv,
            &files,
            MergeOptions::default(),
        )
        .unwrap();
        assert_eq!(to_csv.output_format, "csv");
        assert_eq!(to_csv.merged_file_count, 2);
        assert_eq!(to_csv.record_count, 2);
        let csv_str = String::from_utf8(to_csv.bytes).unwrap();
        assert!(csv_str.contains("id,status,extra"));
        assert!(csv_str.contains("2,ready,true"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_invalid_files_when_enabled_and_errors_if_none_valid() {
        let dir = make_temp_dir("invalid");
        let bad = dir.join("bad.json");
        let good = dir.join("good.json");

        fs::write(&bad, "{invalid json").unwrap();
        fs::write(&good, "{\"ok\":true}").unwrap();

        let res = merge_files_blocking(
            MergeMode::Json,
            &[
                ("json/bad.json".to_string(), bad.clone()),
                ("json/good.json".to_string(), good),
            ],
            MergeOptions {
                skip_invalid: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(res.merged_file_count, 1);
        assert_eq!(res.skipped_count, 1);

        let only_bad = merge_files_blocking(
            MergeMode::Json,
            &[("json/bad.json".to_string(), bad)],
            MergeOptions {
                skip_invalid: true,
                ..Default::default()
            },
        );
        assert!(only_bad.is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_latin1_csv_and_skips_binary_nul_payload() {
        let dir = make_temp_dir("encoding");
        let latin1 = dir.join("latin1.csv");
        let bin = dir.join("binary.csv");
        let extra = dir.join("extra.csv");

        fs::write(&latin1, b"domain,note\nexample.id,caf\xe9 promo\n").unwrap();
        fs::write(&bin, b"domain,note\x00\x01\x02").unwrap();
        let many_cols_hdr: String = (0..45)
            .map(|i| format!("col_{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let many_cols_row: String = (0..45)
            .map(|i| format!("v{i}"))
            .collect::<Vec<_>>()
            .join(",");
        fs::write(&extra, format!("{many_cols_hdr}\n{many_cols_row}\n")).unwrap();

        let res = merge_files_blocking(
            MergeMode::AllToJson,
            &[
                ("csv/latin1.csv".to_string(), latin1),
                ("csv/binary.csv".to_string(), bin),
                ("csv/extra.csv".to_string(), extra),
            ],
            MergeOptions::default(),
        )
        .unwrap();

        assert_eq!(res.merged_file_count, 2);
        assert_eq!(res.skipped_count, 1);
        assert_eq!(res.record_count, 2);
        assert_eq!(res.field_count, 47);
        assert_eq!(res.fields.len(), 47);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn canonicalizes_and_validates_competition_links_accurately() {
        assert_eq!(
            canonicalize_competition_link("https://www.TokoBudi.id/"),
            "tokobudi.id"
        );
        assert_eq!(
            canonicalize_competition_link("tokobudi.id"),
            "tokobudi.id"
        );
        assert_eq!(
            canonicalize_competition_link("http://TOKOBUDI.id/?utm=ig#promo"),
            "tokobudi.id"
        );
        assert_eq!(
            canonicalize_competition_link("tokobudi.id/produk"),
            "tokobudi.id/produk"
        );
        assert_eq!(
            canonicalize_competition_link("https://www.TokoBudi.id/Produk/"),
            "tokobudi.id/Produk"
        );
        assert_eq!(
            canonicalize_competition_link("blog.tokobudi.id"),
            "blog.tokobudi.id"
        );

        assert_eq!(
            check_competition_link_rules("https://www.TokoBudi.id/"),
            (true, true)
        );
        assert_eq!(
            check_competition_link_rules("tokobudi.id/produk"),
            (true, false)
        );
        assert_eq!(
            check_competition_link_rules("https://tokobudi.id:8443/"),
            (false, true)
        );
        assert_eq!(
            check_competition_link_rules("https://user:pass@tokobudi.id/"),
            (false, true)
        );
        assert_eq!(
            check_competition_link_rules("http://127.0.0.1/slot"),
            (false, true)
        );
        assert_eq!(
            check_competition_link_rules("http://localhost/test"),
            (false, true)
        );
        let too_long = format!("https://{}.com", "a".repeat(300));
        assert_eq!(check_competition_link_rules(&too_long), (false, true));
    }

    #[test]
    fn deduplicates_merged_records_by_canonical_competition_link() {
        let dir = make_temp_dir("link-dedup");
        let csv_file = dir.join("links.csv");
        let json_file = dir.join("extra.json");

        fs::write(
            &csv_file,
            "link,catatan\nhttps://www.TokoBudi.id/,first\nhttp://TOKOBUDI.id/?utm=ig#promo,dup1\nhttps://tokobudi.id/Produk,case-sensitive path\nhttps://tokobudi.id/produk,lower path\n",
        )
        .unwrap();
        fs::write(
            &json_file,
            "[{\"link\":\"tokobudi.id\",\"catatan\":\"dup2\"},{\"link\":\"https://blog.tokobudi.id/\",\"catatan\":\"sub\"},{\"link\":\"http://127.0.0.1/bad\",\"catatan\":\"ip\"}]",
        )
        .unwrap();

        let files = vec![
            ("csv/links.csv".to_string(), csv_file),
            ("json/extra.json".to_string(), json_file),
        ];

        let audited =
            merge_files_blocking(MergeMode::AllToJson, &files, MergeOptions::default()).unwrap();
        assert_eq!(audited.record_count, 7);
        assert_eq!(audited.link_audit.checked_records, 7);
        assert_eq!(audited.link_audit.unique_links, 5);
        assert_eq!(audited.link_audit.duplicate_rows_found, 2);
        assert_eq!(audited.link_audit.duplicate_links_removed, 0);
        assert_eq!(audited.link_audit.invalid_rule_rows, 1);

        let deduped = merge_files_blocking(
            MergeMode::AllToJson,
            &files,
            MergeOptions {
                deduplicate_by_link: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(deduped.record_count, 5);
        assert_eq!(deduped.link_audit.duplicate_links_removed, 2);

        // Domain Farm deduplication: blog.tokobudi.id & tokobudi.id share root tokobudi.id
        let apex_deduped = merge_files_blocking(
            MergeMode::AllToJson,
            &files,
            MergeOptions {
                deduplicate_by_link: true,
                deduplicate_domain_farm: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(extract_registered_domain("https://a.slot123.xyz/"), "slot123.xyz");
        assert_eq!(extract_registered_domain("https://sub.tokobudi.co.id/path"), "tokobudi.co.id");
        assert_eq!(apex_deduped.link_audit.unique_registered_domains, 2);
        assert_eq!(apex_deduped.link_audit.domain_farm_removed, 3);
        assert_eq!(apex_deduped.record_count, 2);

        let _ = fs::remove_dir_all(&dir);
    }
}
