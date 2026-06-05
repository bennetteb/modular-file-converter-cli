// http downloads for fetching plugin binaries. blocking client on rustls so we
// don't drag in openssl.

use std::time::Duration;

use crate::error::MFCCError;

// open a GET request and hand back the response for the caller to stream. the
// response body implements Read, so large binaries never sit fully in memory.
pub fn get(url: &str) -> Result<reqwest::blocking::Response, MFCCError> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(600))
        .user_agent("omni")
        .build()
        .map_err(|e| MFCCError::Download(e.to_string()))?;

    let response = client
        .get(url)
        .send()
        .map_err(|e| MFCCError::Download(e.to_string()))?;

    let response = response
        .error_for_status()
        .map_err(|e| MFCCError::Download(e.to_string()))?;

    Ok(response)
}
