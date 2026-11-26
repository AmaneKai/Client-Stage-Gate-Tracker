use serde::Deserialize;
use uuid::Uuid;

pub const MAX_IMAGE_BYTES: f64 = 5.0 * 1024.0 * 1024.0;
pub const MAX_PDF_BYTES: f64 = 15.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Deserialize)]
pub struct UploadedImagesResult {
    pub urls: Vec<String>,
    pub paths: Vec<String>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug, Clone, Deserialize)]
struct UploadErrorBody {
    error: String,
}

/// Uploads browser `web_sys::File` instances to `/api/uploads/images` (magic-byte validated server-side).
#[cfg(target_arch = "wasm32")]
pub async fn upload_image_files(
    files: &[web_sys::File],
    folder: &str,
) -> Result<UploadedImagesResult, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    if files.is_empty() {
        return Ok(UploadedImagesResult {
            urls: vec![],
            paths: vec![],
        });
    }

    let form = web_sys::FormData::new().map_err(|_| "Failed to initialize upload.".to_string())?;
    form.append_with_str("folder", folder)
        .map_err(|_| "Failed to set upload folder.".to_string())?;

    for f in files {
        if f.size() > MAX_IMAGE_BYTES {
            return Err(format!("\"{}\" must be under 5MB.", f.name()));
        }
        form.append_with_blob_and_filename("files", f, &f.name())
            .map_err(|_| "Failed to append image file.".to_string())?;
    }

    let opts = web_sys::RequestInit::new();
    opts.set_method("POST");
    opts.set_body(&form.into());

    let window = web_sys::window().ok_or_else(|| "Browser window unavailable.".to_string())?;
    let resp_val = JsFuture::from(window.fetch_with_str_and_init("/api/uploads/images", &opts))
        .await
        .map_err(|_| "Network error uploading images.".to_string())?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "Invalid upload response.".to_string())?;

    let text_promise = resp
        .text()
        .map_err(|_| "Failed to read upload response.".to_string())?;
    let text = JsFuture::from(text_promise)
        .await
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();

    if !resp.ok() {
        let msg = serde_json::from_str::<UploadErrorBody>(&text)
            .map(|e| e.error)
            .unwrap_or_else(|_| "Failed to upload images.".to_string());
        return Err(msg);
    }

    serde_json::from_str::<UploadedImagesResult>(&text)
        .map_err(|_| "Unexpected response from image upload.".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn upload_image_files(
    _files: &[web_sys::File],
    _folder: &str,
) -> Result<UploadedImagesResult, String> {
    Ok(UploadedImagesResult {
        urls: vec![],
        paths: vec![],
    })
}

/// Uploads a PDF contract to `/api/uploads/contracts/{project_id}`.
#[cfg(target_arch = "wasm32")]
pub async fn upload_contract_pdf(
    project_id: Uuid,
    contract_name: &str,
    file: &web_sys::File,
) -> Result<(), String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    if file.size() > MAX_PDF_BYTES {
        return Err("File is too large (max 15 MB).".to_string());
    }

    let form = web_sys::FormData::new().map_err(|_| "Failed to prepare upload.".to_string())?;
    form.append_with_str("contract_name", contract_name)
        .map_err(|_| "Failed to attach contract name.".to_string())?;
    form.append_with_blob_and_filename("file", file, &file.name())
        .map_err(|_| "Failed to attach PDF file.".to_string())?;

    let opts = web_sys::RequestInit::new();
    opts.set_method("POST");
    opts.set_body(&form.into());

    let window = web_sys::window().ok_or_else(|| "Browser window unavailable.".to_string())?;
    let url = format!("/api/uploads/contracts/{project_id}");
    let resp_val = JsFuture::from(window.fetch_with_str_and_init(&url, &opts))
        .await
        .map_err(|_| "Upload failed. Please try again.".to_string())?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "Invalid upload response.".to_string())?;

    if !resp.ok() {
        let text = resp.text().ok().map(JsFuture::from);
        let body = match text {
            Some(fut) => fut
                .await
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default(),
            None => String::new(),
        };
        let msg = serde_json::from_str::<UploadErrorBody>(&body)
            .map(|e| e.error)
            .unwrap_or_else(|_| "Upload failed. Please try again.".to_string());
        return Err(msg);
    }

    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn upload_contract_pdf(
    _project_id: Uuid,
    _contract_name: &str,
    _file: &web_sys::File,
) -> Result<(), String> {
    Ok(())
}

/// Fetches a contract PDF as a browser `blob:` URL (no `#toolbar=0` fragment) so Chromium embeds it cleanly.
#[cfg(target_arch = "wasm32")]
pub async fn fetch_pdf_blob_url(url: &str) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or_else(|| "Browser window unavailable.".to_string())?;
    let resp_val = JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(|_| "Failed to fetch contract PDF.".to_string())?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "Invalid PDF response.".to_string())?;
    if !resp.ok() {
        return Err("Failed to load contract PDF.".to_string());
    }
    let blob_val = JsFuture::from(
        resp.blob()
            .map_err(|_| "Failed to read PDF blob.".to_string())?,
    )
    .await
    .map_err(|_| "Failed to read PDF blob.".to_string())?;
    let blob: web_sys::Blob = blob_val
        .dyn_into()
        .map_err(|_| "Invalid blob.".to_string())?;
    web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Failed to create preview URL.".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_pdf_blob_url(_url: &str) -> Result<String, String> {
    Ok(String::new())
}

/// Safely creates an object URL for image preview; pair with `revoke_object_url` on remove/reset/cleanup (Bug Fix #6).
#[cfg(target_arch = "wasm32")]
pub fn create_file_object_url(file: &web_sys::File) -> Option<String> {
    web_sys::Url::create_object_url_with_blob(file).ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn create_file_object_url(_file: &web_sys::File) -> Option<String> {
    None
}

#[cfg(target_arch = "wasm32")]
pub fn revoke_object_url(url: &str) {
    if url.starts_with("blob:") {
        let _ = web_sys::Url::revoke_object_url(url);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn revoke_object_url(_url: &str) {}
