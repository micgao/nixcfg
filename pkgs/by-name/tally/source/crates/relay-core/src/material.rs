//! Rendering of delivery material (design §4.2 letter format).
//!
//! ```text
//! ---
//! relay_item: R-0001
//! grant_display: G-0003
//! purpose: WORK
//! from: Mailbox-A
//! to: Mailbox-B
//! thread: proving-1
//! ---
//!
//! ## Original correspondence
//!
//! <exact body bytes to end of file>
//! ```
//!
//! Header values are Relay-controlled single-line tokens. The quoted body is always the last
//! section and runs to end of file, so its bytes are carried verbatim with no trailing newline
//! added. Relay's own statements appear only as `relay_note` header lines, separate from the
//! resident's quoted words (charter: "I distinguish those words from my own statements").
use crate::ids::sha256_hex;
use crate::ops::Material;

pub struct MaterialSpec {
    pub file_name: String,
    pub headers: Vec<(String, String)>,
    pub heading: String,
    pub body: Vec<u8>,
}

fn one_line(v: &str) -> String {
    v.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

pub fn render(spec: MaterialSpec) -> Material {
    let mut out: Vec<u8> = b"---\n".to_vec();
    for (k, v) in &spec.headers {
        out.extend_from_slice(format!("{}: {}\n", k, one_line(v)).as_bytes());
    }
    out.extend_from_slice(b"---\n\n## ");
    out.extend_from_slice(one_line(&spec.heading).as_bytes());
    out.extend_from_slice(b"\n\n");
    let body_offset = out.len();
    out.extend_from_slice(&spec.body);
    Material {
        file_name: spec.file_name,
        file_sha256: sha256_hex(&out),
        body_sha256: sha256_hex(&spec.body),
        bytes: out,
        body_offset,
    }
}

/// Split a rendered file into (front matter, heading, body) using only the visible format,
/// as a resident runtime would. Returns `None` if the file is not a Relay letter.
pub fn split(file: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    if !file.starts_with(b"---\n") {
        return None;
    }
    let close = find(file, b"\n---\n\n## ", 3)?;
    let front = &file[4..close + 1];
    let heading_start = close + b"\n---\n\n## ".len();
    let heading_end = find(file, b"\n\n", heading_start)?;
    let heading = &file[heading_start..heading_end];
    let body = &file[heading_end + 2..];
    Some((front, heading, body))
}

/// Value of a front-matter key in a rendered file.
pub fn header(file: &[u8], key: &str) -> Option<String> {
    let (front, _, _) = split(file)?;
    let text = std::str::from_utf8(front).ok()?;
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(": ")?;
        (k == key).then(|| v.to_string())
    })
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_survives_render_and_split_exactly() {
        let body = "line one\n\n---\n\n## Original correspondence\n\n  indented\t\r\n🦀 trailing   ".as_bytes().to_vec();
        let m = render(MaterialSpec {
            file_name: "G-0001.md".into(),
            headers: vec![("relay_item".into(), "R-0001".into()), ("purpose".into(), "WORK".into())],
            heading: "Original correspondence".into(),
            body: body.clone(),
        });
        assert_eq!(&m.bytes[m.body_offset..], &body[..]);
        let (_, heading, b) = split(&m.bytes).unwrap();
        assert_eq!(heading, b"Original correspondence");
        assert_eq!(b, &body[..]);
        assert_eq!(header(&m.bytes, "relay_item").as_deref(), Some("R-0001"));
        assert_eq!(sha256_hex(b), m.body_sha256);
    }
}
