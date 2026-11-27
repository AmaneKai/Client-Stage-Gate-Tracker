use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use domain::{AppError, AppResult};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// Exact 32-char unambiguous alphabet matching `src/shared/lib/inviteCode.ts`.
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LENGTH: usize = 12;

pub const MAX_PDF_BYTES: usize = 15 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

/// Generates a random RFC 7636 PKCE `(code_verifier, code_challenge)` pair using S256.
pub fn generate_pkce_pair() -> (String, String) {
    let mut random_bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut random_bytes);
    let verifier = URL_SAFE_NO_PAD.encode(random_bytes);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// Validates that every non-empty image URL belongs to this project's Supabase public `images` bucket.
pub fn validate_storage_image_urls(urls: &[String], supabase_url: &str) -> AppResult<()> {
    let prefix = format!(
        "{}/storage/v1/object/public/images/",
        supabase_url.trim().trim_end_matches('/')
    );
    for raw in urls {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !trimmed.starts_with(&prefix)
            || trimmed.len() == prefix.len()
            || trimmed.contains("..")
            || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(AppError::BadRequest(
                "Invalid image URL. Images must be uploaded through this application.".into(),
            ));
        }
    }
    Ok(())
}

/// Generates a 12-character invite code with zero modulo bias (32 divides 256 evenly).
pub fn generate_invite_code() -> String {
    let mut bytes = [0u8; CODE_LENGTH];
    rand::rng().fill_bytes(&mut bytes);
    bytes
        .iter()
        .map(|&b| ALPHABET[(b as usize) % ALPHABET.len()] as char)
        .collect()
}

/// Byte-for-byte compatible HMAC-SHA256 hex digest with legacy Node `hashInviteCode`.
pub fn hash_invite_code(code: &str, pepper: &str) -> String {
    let mut mac =
        HmacSha256::new_from_slice(pepper.as_bytes()).expect("HMAC accepts keys of any size");
    let normalized = code.trim().to_uppercase();
    mac.update(normalized.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Validates PDF uploads via `infer` magic-byte sniffing + explicit `%PDF-` prefix + 15MB cap.
pub fn validate_pdf_bytes(bytes: &[u8]) -> AppResult<()> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("No file was provided.".into()));
    }
    if bytes.len() > MAX_PDF_BYTES {
        return Err(AppError::BadRequest(
            "File is too large (max 15 MB).".into(),
        ));
    }
    let kind = infer::get(bytes);
    let is_pdf =
        kind.is_some_and(|k| k.mime_type() == "application/pdf") && bytes.starts_with(b"%PDF-");
    if !is_pdf {
        return Err(AppError::BadRequest("Only PDF files are allowed.".into()));
    }
    Ok(())
}

/// Validates image uploads via `infer` magic-byte sniffing (`image/jpeg`, `image/png`, `image/webp`) + 5MB cap.
pub fn validate_image_bytes(bytes: &[u8]) -> AppResult<(&'static str, &'static str)> {
    if bytes.is_empty() {
        return Err(AppError::BadRequest("No file was provided.".into()));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(AppError::BadRequest("File must be under 5MB.".into()));
    }
    let kind = infer::get(bytes).ok_or_else(|| {
        AppError::BadRequest("Only JPG, PNG, and WebP images are allowed.".into())
    })?;
    match kind.mime_type() {
        "image/jpeg" => Ok(("image/jpeg", "jpg")),
        "image/png" => Ok(("image/png", "png")),
        "image/webp" => Ok(("image/webp", "webp")),
        _ => Err(AppError::BadRequest(
            "Only JPG, PNG, and WebP images are allowed.".into(),
        )),
    }
}
