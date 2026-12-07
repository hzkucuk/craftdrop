use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::Local;
use std::fs;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleMode {
    Separate,
    Combined,
}

/// Normalize filename to Unicode NFC so macOS NFD filenames render cleanly everywhere.
pub fn normalize_filename(path: &Path) -> String {
    let raw = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "dosya".to_string());
    raw.nfc().collect()
}

/// RFC 2047 UTF-8 Base64 encoded-word for non-ASCII headers (Turkish characters, etc.).
pub fn encode_header_value(value: &str) -> String {
    if value.is_ascii() && !value.contains('\r') && !value.contains('\n') {
        value.to_string()
    } else {
        let clean = value.replace(['\r', '\n'], " ");
        format!("=?UTF-8?B?{}?=", BASE64.encode(clean.as_bytes()))
    }
}

/// Wrap base64 data into 76-character CRLF lines per RFC 2045.
fn encode_base64_lines(bytes: &[u8]) -> String {
    let encoded = BASE64.encode(bytes);
    let mut out = String::with_capacity(encoded.len() + (encoded.len() / 76) * 2 + 2);
    for chunk in encoded.as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        out.push_str("\r\n");
    }
    out
}

/// RFC 5987 percent-encoding for `filename*=UTF-8''...`.
fn percent_encode_utf8(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        let keep = matches!(
            *b,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'!' | b'#' | b'$' | b'&'
            | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
        );
        if keep {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn build_single_eml(
    subject: &str,
    from_display: &str,
    from_email: &str,
    body_text: &str,
    attachments: &[PathBuf],
) -> Result<Vec<u8>, String> {
    let boundary = format!("----=_CraftDrop_{}", Uuid::new_v4().simple());
    let date = Local::now().to_rfc2822();
    let msg_id = format!("<{}@craftdrop.local>", Uuid::new_v4());

    let mut eml = String::new();
    eml.push_str(&format!(
        "From: {} <{}>\r\n",
        encode_header_value(from_display),
        from_email
    ));
    eml.push_str(&format!("Subject: {}\r\n", encode_header_value(subject)));
    eml.push_str(&format!("Date: {}\r\n", date));
    eml.push_str(&format!("Message-ID: {}\r\n", msg_id));
    eml.push_str("MIME-Version: 1.0\r\n");
    eml.push_str("X-CraftDrop: true\r\n");
    eml.push_str(&format!(
        "Content-Type: multipart/mixed; boundary=\"{}\"\r\n\r\n",
        boundary
    ));

    // Plain-text body part
    eml.push_str(&format!("--{}\r\n", boundary));
    eml.push_str("Content-Type: text/plain; charset=\"utf-8\"\r\n");
    eml.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    eml.push_str(&encode_base64_lines(body_text.as_bytes()));
    eml.push_str("\r\n");

    // Attachment parts
    for path in attachments {
        let filename = normalize_filename(path);
        let mime = mime_guess::from_path(&filename)
            .first_or_octet_stream()
            .essence_str()
            .to_string();
        let data = fs::read(path)
            .map_err(|e| format!("Dosya okunamadı ({}): {}", path.display(), e))?;

        let header_name = encode_header_value(&filename);
        let rfc5987_name = percent_encode_utf8(&filename);

        eml.push_str(&format!("--{}\r\n", boundary));
        eml.push_str(&format!(
            "Content-Type: {}; name=\"{}\"\r\n",
            mime, header_name
        ));
        eml.push_str(&format!(
            "Content-Disposition: attachment; filename=\"{}\"; filename*=UTF-8''{}\r\n",
            header_name, rfc5987_name
        ));
        eml.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
        eml.push_str(&encode_base64_lines(&data));
        eml.push_str("\r\n");
    }

    eml.push_str(&format!("--{}--\r\n", boundary));
    Ok(eml.into_bytes())
}

/// Generate temporary `.eml` file(s) in `tmp_dir` for the given input files.
pub fn build_eml_files(
    files: &[PathBuf],
    mode: BundleMode,
    from_email: &str,
    combined_subject: Option<&str>,
    tmp_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let safe_email = if from_email.contains('@') {
        from_email
    } else {
        "local@craftdrop.local"
    };

    let mut out_paths = Vec::new();

    match mode {
        BundleMode::Combined => {
            let names: Vec<String> = files.iter().map(|p| normalize_filename(p)).collect();
            let default_subj = if names.len() == 1 {
                names[0].clone()
            } else {
                format!("{} (+{} dosya)", names[0], names.len() - 1)
            };
            let subject = combined_subject
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_subj);
            let body = format!(
                "Ekli dosyalar ({}):\n{}",
                names.len(),
                names
                    .iter()
                    .map(|n| format!("- {}", n))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            let bytes = build_single_eml(subject, "Dosya Arşivi", safe_email, &body, files)?;
            let out_path = tmp_dir.join("combined.eml");
            fs::write(&out_path, bytes)
                .map_err(|e| format!("Geçici EML yazılamadı: {}", e))?;
            out_paths.push(out_path);
        }
        BundleMode::Separate => {
            for (idx, file) in files.iter().enumerate() {
                let name = normalize_filename(file);
                let body = format!("Ekli dosya: {}", name);
                let bytes = build_single_eml(
                    &name,
                    "Dosya Arşivi",
                    safe_email,
                    &body,
                    std::slice::from_ref(file),
                )?;
                let out_path = tmp_dir.join(format!("item_{}.eml", idx + 1));
                fs::write(&out_path, bytes)
                    .map_err(|e| format!("Geçici EML yazılamadı: {}", e))?;
                out_paths.push(out_path);
            }
        }
    }

    Ok(out_paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_turkish_header_utf8_base64() {
        let encoded = encode_header_value("Şubat Faturası.pdf");
        assert!(encoded.starts_with("=?UTF-8?B?"));
        assert!(encoded.ends_with("?="));
    }

    #[test]
    fn builds_separate_and_combined_emls() {
        let dir = std::env::temp_dir().join(format!("craftdrop_unit_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("Fatura_Şubat.pdf");
        let f2 = dir.join("Sözleşme.txt");
        fs::write(&f1, b"%PDF-1.4\n%test\n").unwrap();
        fs::write(&f2, b"Merhaba").unwrap();

        let sep = build_eml_files(
            &[f1.clone(), f2.clone()],
            BundleMode::Separate,
            "user@example.com",
            None,
            &dir,
        )
        .unwrap();
        assert_eq!(sep.len(), 2);
        let content = fs::read_to_string(&sep[0]).unwrap();
        assert!(content.contains("application/pdf"));
        assert!(content.contains("X-CraftDrop: true"));

        let comb = build_eml_files(
            &[f1, f2],
            BundleMode::Combined,
            "user@example.com",
            Some("Ocak Evrakları"),
            &dir,
        )
        .unwrap();
        assert_eq!(comb.len(), 1);
        let content2 = fs::read_to_string(&comb[0]).unwrap();
        assert!(content2.contains("application/pdf"));
        assert!(content2.contains("text/plain"));

        let _ = fs::remove_dir_all(&dir);
    }
}
