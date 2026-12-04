//! Export the after-call review as a Word (.docx) file, which opens directly
//! in Google Docs (drag it into Google Drive, or File → Open → Upload), Word
//! and Pages. Built by hand: a .docx is a zip of a few XML files.

use std::io::{Cursor, Write};

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// One run of text; `**bold**` inside a line becomes bold runs.
fn runs(text: &str, base_bold: bool, size_half_points: u32) -> String {
    let mut out = String::new();
    for (i, part) in text.split("**").enumerate() {
        if part.is_empty() {
            continue;
        }
        let bold = base_bold || i % 2 == 1;
        out.push_str(&format!(
            "<w:r><w:rPr>{}<w:sz w:val=\"{size_half_points}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            if bold { "<w:b/>" } else { "" },
            esc(part)
        ));
    }
    out
}

fn paragraph(inner: &str, space_before: u32, indent: Option<u32>) -> String {
    let ind = indent
        .map(|i| format!("<w:ind w:left=\"{i}\" w:hanging=\"260\"/>"))
        .unwrap_or_default();
    format!("<w:p><w:pPr><w:spacing w:before=\"{space_before}\" w:after=\"80\"/>{ind}</w:pPr>{inner}</w:p>")
}

/// "3. Question text" or "3) Question text" → (3, "Question text").
fn numbered(line: &str) -> Option<(u32, &str)> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    let item = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    Some((line[..digits].parse().ok()?, item.trim()))
}

/// Turn the review's Markdown (bold section labels, bullets, paragraphs) into
/// Word document XML.
pub fn document_xml(title: &str, markdown: &str) -> String {
    let mut body = paragraph(&runs(title, true, 32), 0, None);
    for raw in markdown.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let heading = line
            .strip_prefix("**")
            .and_then(|l| l.strip_suffix("**").or_else(|| l.strip_suffix("**:")))
            .filter(|l| !l.contains("**"));
        let hash_heading = line.trim_start_matches('#');
        if let Some(h) = heading {
            body.push_str(&paragraph(&runs(h, true, 26), 240, None));
        } else if hash_heading.len() < line.len() {
            body.push_str(&paragraph(&runs(hash_heading.trim(), true, 26), 240, None));
        } else if let Some((num, item)) = numbered(line) {
            body.push_str(&paragraph(&runs(&format!("{num}.\u{00a0}\u{00a0}{item}"), false, 22), 40, Some(360)));
        } else if let Some(item) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("• "))
        {
            body.push_str(&paragraph(&runs(&format!("•\u{00a0}\u{00a0}{item}"), false, 22), 0, Some(360)));
        } else {
            body.push_str(&paragraph(&runs(line, false, 22), 0, None));
        }
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgMar w:top="1200" w:right="1200" w:bottom="1200" w:left="1200"/></w:sectPr></w:body></w:document>"#
    )
}

pub fn docx_bytes(title: &str, markdown: &str) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    {
        let mut z = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("[Content_Types].xml", CONTENT_TYPES.to_string()),
            ("_rels/.rels", RELS.to_string()),
            ("word/document.xml", document_xml(title, markdown)),
        ] {
            z.start_file(name, opts).map_err(|e| e.to_string())?;
            z.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    const REPORT: &str = "**Summary**\nA technical round, Yash.\n\n**Questions asked**\n- Explain the activity lifecycle\n- Write even/odd in Kotlin\n\n**Where you can improve**\n- Mention **process death**";

    #[test]
    fn builds_a_valid_docx_zip_with_the_report() {
        let bytes = docx_bytes("Interview review", REPORT).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        for name in ["[Content_Types].xml", "_rels/.rels", "word/document.xml"] {
            assert!(z.by_name(name).is_ok(), "{name}");
        }
        let mut xml = String::new();
        z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
        assert!(xml.contains("Interview review"));
        assert!(xml.contains(">Questions asked<"));
        assert!(xml.contains("Explain the activity lifecycle"));
        assert!(xml.contains("<w:b/>"), "bold headings and **bold** text");
    }

    #[test]
    fn questions_keep_their_serial_numbers_one_per_line() {
        let xml = document_xml("T", "**Questions asked**\n1. Explain the lifecycle\n2. Write bubble sort\n10. Why Compose?");
        assert!(xml.contains("1.\u{a0}\u{a0}Explain the lifecycle"));
        assert!(xml.contains("2.\u{a0}\u{a0}Write bubble sort"));
        assert!(xml.contains("10.\u{a0}\u{a0}Why Compose?"));
        assert_eq!(xml.matches("<w:p>").count(), 5, "title, heading and one paragraph per question");
    }

    #[test]
    fn escapes_xml() {
        let xml = document_xml("T", "Use a < b && c > d");
        assert!(xml.contains("a &lt; b &amp;&amp; c &gt; d"));
    }

    #[test]
    fn the_resume_parser_can_read_the_export_back() {
        // Round-trip through our own .docx reader as a sanity check.
        let bytes = docx_bytes("Interview review", &REPORT.repeat(3)).unwrap();
        let text = crate::resume::extract_text("review.docx", &bytes).unwrap();
        assert!(text.contains("Questions asked"));
        assert!(text.contains("Explain the activity lifecycle"));
    }
}
