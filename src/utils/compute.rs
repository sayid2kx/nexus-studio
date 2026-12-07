//! Workspace compute utilities: text hashing, formatting, statistics,
//! complexity analysis, diff calculation, and conversions.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextStats {
    pub char_count: usize,
    pub word_count: usize,
    pub line_count: usize,
    pub non_empty_lines: usize,
    pub byte_count: usize,
}

pub fn analyze_text(input: &str) -> TextStats {
    let char_count = input.chars().count();
    let byte_count = input.len();
    let lines: Vec<&str> = input.lines().collect();
    let line_count = lines.len();
    let non_empty_lines = lines.iter().filter(|l| !l.trim().is_empty()).count();
    let word_count = input.split_whitespace().count();

    TextStats {
        char_count,
        word_count,
        line_count,
        non_empty_lines,
        byte_count,
    }
}

pub fn compute_simple_checksum(input: &str) -> u32 {
    let mut hash: u32 = 0x811c9dc5;
    for byte in input.as_bytes() {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

pub fn compute_crc32(input: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in input {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = -( (crc & 1) as i32 ) as u32;
            crc = (crc >> 1) ^ (0xEDB88320 & mask);
        }
    }
    !crc
}

pub fn compute_sha256(input: &[u8]) -> String {
    crate::crypto::pqc::sha256_hex(input)
}

pub fn compute_sha3_256(input: &[u8]) -> String {
    crate::crypto::pqc::sha3_256_hex(input)
}

pub fn compute_sha3_512(input: &[u8]) -> String {
    crate::crypto::pqc::sha3_512_hex(input)
}

pub fn to_hex_string(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };

        let idx0 = (b0 >> 2) as usize;
        let idx1 = (((b0 & 0x03) << 4) | (b1 >> 4)) as usize;
        let idx2 = (((b1 & 0x0F) << 2) | (b2 >> 6)) as usize;
        let idx3 = (b2 & 0x3F) as usize;

        result.push(TABLE[idx0] as char);
        result.push(TABLE[idx1] as char);

        if chunk.len() == 1 {
            result.push('=');
            result.push('=');
        } else if chunk.len() == 2 {
            result.push(TABLE[idx2] as char);
            result.push('=');
        } else {
            result.push(TABLE[idx2] as char);
            result.push(TABLE[idx3] as char);
        }
    }
    result
}

pub fn decode_base64(encoded: &str) -> Result<Vec<u8>, String> {
    fn decode_char(c: u8) -> Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            b'=' => Ok(0),
            _ => Err(format!("Invalid base64 character: {}", c as char)),
        }
    }

    let clean: Vec<u8> = encoded.bytes().filter(|&b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    if !clean.len().is_multiple_of(4) {
        return Err("Invalid base64 length (not multiple of 4)".to_string());
    }

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks(4) {
        let c0 = decode_char(chunk[0])?;
        let c1 = decode_char(chunk[1])?;
        let c2 = decode_char(chunk[2])?;
        let c3 = decode_char(chunk[3])?;

        let b0 = (c0 << 2) | (c1 >> 4);
        out.push(b0);

        if chunk[2] != b'=' {
            let b1 = ((c1 & 0x0F) << 4) | (c2 >> 2);
            out.push(b1);
        }
        if chunk[3] != b'=' {
            let b2 = ((c2 & 0x03) << 6) | c3;
            out.push(b2);
        }
    }
    Ok(out)
}

pub fn format_json_string(raw: &str, indent: bool) -> Result<String, String> {
    let val: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if indent {
        serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
    } else {
        serde_json::to_string(&val).map_err(|e| e.to_string())
    }
}

pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();

    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }

    let mut dp = vec![vec![0usize; n + 1]; m + 1];

    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }

    for i in 1..=m {
        for j in 1..=n {
            let cost = if a_chars[i - 1] == b_chars[j - 1] { 0 } else { 1 };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }

    dp[m][n]
}

pub fn similarity_ratio(a: &str, b: &str) -> f64 {
    let dist = levenshtein_distance(a, b);
    let max_len = a.chars().count().max(b.chars().count());
    if max_len == 0 {
        return 1.0;
    }
    1.0 - (dist as f64 / max_len as f64)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeComplexityReport {
    pub total_lines: usize,
    pub code_lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub branch_count: usize,
    pub estimated_cyclomatic: usize,
    pub maintainability_score: usize,
}

pub fn analyze_code_complexity(code: &str) -> CodeComplexityReport {
    let lines: Vec<&str> = code.lines().collect();
    let total_lines = lines.len();
    let mut code_lines = 0;
    let mut comment_lines = 0;
    let mut blank_lines = 0;
    let mut branch_count = 1; // base complexity is 1

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            blank_lines += 1;
        } else if t.starts_with("//") || t.starts_with('#') || t.starts_with("/*") || t.starts_with('*') {
            comment_lines += 1;
        } else {
            code_lines += 1;
            // Branch heuristics
            for keyword in &["if ", "else if ", "match ", "case ", "for ", "while ", "&&", "||", "catch ", "?:"] {
                if t.contains(keyword) {
                    branch_count += 1;
                }
            }
        }
    }

    // Maintainability score index from 0 to 100
    let mi = if code_lines == 0 {
        100
    } else {
        let ratio = (comment_lines as f64 / (code_lines + 1) as f64) * 20.0;
        let penalty = (branch_count as f64 * 1.5).min(50.0);
        let base = 85.0 + ratio - penalty;
        base.clamp(10.0, 100.0).round() as usize
    };

    CodeComplexityReport {
        total_lines,
        code_lines,
        comment_lines,
        blank_lines,
        branch_count,
        estimated_cyclomatic: branch_count,
        maintainability_score: mi,
    }
}

pub fn csv_to_markdown_table(csv_content: &str) -> String {
    let lines: Vec<&str> = csv_content.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return String::new();
    }

    let parse_row = |line: &str| -> Vec<String> {
        line.split(',')
            .map(|cell| cell.trim().trim_matches('"').to_string())
            .collect()
    };

    let header = parse_row(lines[0]);
    if header.is_empty() {
        return String::new();
    }

    let mut md = String::new();
    md.push_str("| ");
    md.push_str(&header.join(" | "));
    md.push_str(" |\n");

    md.push_str("| ");
    let delims: Vec<&str> = header.iter().map(|_| "---").collect();
    md.push_str(&delims.join(" | "));
    md.push_str(" |\n");

    for line in lines.iter().skip(1) {
        let row = parse_row(line);
        md.push_str("| ");
        let mut row_cells = Vec::new();
        for i in 0..header.len() {
            let cell = row.get(i).map(|s| s.as_str()).unwrap_or("");
            row_cells.push(cell);
        }
        md.push_str(&row_cells.join(" | "));
        md.push_str(" |\n");
    }

    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_stats() {
        let stats = analyze_text("hello world\n\nrust workspace");
        assert_eq!(stats.word_count, 4);
        assert_eq!(stats.non_empty_lines, 2);
    }

    #[test]
    fn test_crc32() {
        let crc = compute_crc32(b"123456789");
        assert_eq!(crc, 0xCBF43926);
    }

    #[test]
    fn test_base64_roundtrip() {
        let data = b"Nexus RS Port 2026";
        let encoded = encode_base64(data);
        assert_eq!(encoded, "TmV4dXMgUlMgUG9ydCAyMDI2");
        let decoded = decode_base64(&encoded).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_levenshtein() {
        assert_eq!(levenshtein_distance("kitten", "sitting"), 3);
        let sim = similarity_ratio("hello", "hello");
        assert!((sim - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_complexity() {
        let code = "fn run() {\n    if true {\n        println!(\"hi\");\n    }\n}";
        let rep = analyze_code_complexity(code);
        assert!(rep.code_lines > 0);
        assert!(rep.estimated_cyclomatic >= 2);
    }

    #[test]
    fn test_csv_to_md() {
        let csv = "name,role,status\nAlice,admin,active\nBob,user,pending";
        let md = csv_to_markdown_table(csv);
        assert!(md.contains("| name | role | status |"));
        assert!(md.contains("| Alice | admin | active |"));
    }
}
