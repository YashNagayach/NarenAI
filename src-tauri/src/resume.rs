//! Resume import: turn a PDF, Word (.docx) or text file into plain text,
//! locally. The text is what the AI sees; the file itself is not kept.

use std::io::{Cursor, Read};

const MIN_WORDS: usize = 30;

pub fn extract_text(file_name: &str, bytes: &[u8]) -> Result<String, String> {
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let raw = match ext.as_str() {
        "pdf" => pdf(bytes)?,
        "docx" => docx(bytes)?,
        "txt" | "md" | "text" | "rtf" => String::from_utf8_lossy(bytes).into_owned(),
        "doc" => return Err("Old .doc files can't be read. Save it as PDF or .docx, or paste the text.".into()),
        _ => return Err("Use a PDF, Word (.docx) or text file, or paste the text.".into()),
    };
    let text = tidy(&raw);
    if text.split_whitespace().count() < MIN_WORDS {
        return Err("Couldn't read enough text from this file (it may be a scanned image). Paste the text instead.".into());
    }
    Ok(text)
}

fn pdf(bytes: &[u8]) -> Result<String, String> {
    // The PDF parser can panic on unusual files; never let that take the app down.
    let owned = bytes.to_vec();
    std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&owned))
        .map_err(|_| "This PDF couldn't be read. Try exporting it again, or paste the text.".to_string())?
        .map_err(|e| format!("This PDF couldn't be read ({e}). Paste the text instead."))
}

fn docx(bytes: &[u8]) -> Result<String, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "This Word file couldn't be opened.".to_string())?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|_| "This Word file has no document text.".to_string())?
        .read_to_string(&mut xml)
        .map_err(|_| "This Word file couldn't be read.".to_string())?;
    Ok(docx_xml_to_text(&xml))
}

/// Paragraphs and tabs become newlines and spaces; all other tags are dropped.
fn docx_xml_to_text(xml: &str) -> String {
    let xml = xml
        .replace("</w:p>", "\n")
        .replace("<w:tab/>", "\t")
        .replace("<w:br/>", "\n");
    let mut out = String::with_capacity(xml.len() / 4);
    let mut in_tag = false;
    for c in xml.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Trim lines and collapse runs of blank lines.
fn tidy(s: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in s.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank += 1;
            if blank == 1 && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        blank = 0;
        out.push_str(&line);
        out.push('\n');
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const BODY: &str = "Yash Nagayach Senior Android Engineer with six years building consumer apps in Kotlin and Jetpack Compose. Led the rewrite of a payments app used by two million people, cut crash rate by half and set up modular architecture with Hilt and coroutines across four teams.";

    #[test]
    fn reads_plain_text_and_tidies_it() {
        let t = extract_text("resume.txt", format!("  {BODY}  \n\n\n\nSkills:   Kotlin,   Compose").as_bytes()).unwrap();
        assert!(t.starts_with("Yash Nagayach"));
        assert!(t.ends_with("Skills: Kotlin, Compose"));
        assert!(!t.contains("\n\n\n"));
    }

    #[test]
    fn reads_docx() {
        let xml = format!(
            r#"<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:t>{BODY}</w:t></w:r></w:p><w:p><w:r><w:t>Kotlin &amp; Java</w:t></w:r></w:p></w:body></w:document>"#
        );
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(Cursor::new(&mut buf));
            z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(xml.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let t = extract_text("CV.DOCX", &buf).unwrap();
        assert!(t.contains("Senior Android Engineer"));
        assert!(t.ends_with("Kotlin & Java"));
    }

    /// Build a minimal one-page PDF with correct cross-reference offsets.
    fn tiny_pdf(text: &str) -> Vec<u8> {
        let stream = format!("BT /F1 10 Tf 20 700 Td ({text}) Tj ET");
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        pdf
    }

    #[test]
    fn reads_pdf() {
        let t = extract_text("resume.pdf", &tiny_pdf(BODY)).unwrap();
        assert!(t.contains("Senior Android Engineer"), "{t}");
    }

    #[test]
    fn rejects_unreadable_or_unsupported_files() {
        assert!(extract_text("resume.pdf", b"not a pdf").is_err());
        assert!(extract_text("photo.png", b"x").is_err());
        assert!(extract_text("old.doc", b"x").unwrap_err().contains(".docx"));
        assert!(extract_text("short.txt", b"just a few words").unwrap_err().contains("Paste"));
    }
}
