use anyhow::{Context, Result};
use reqwest::{redirect::Policy, Client};
use std::time::Duration;

pub struct HttpClientFactory;

impl HttpClientFactory {
    pub fn build(timeout_secs: u64) -> Result<Client> {
        let client = Client::builder()
            .user_agent(format!("rwget/{}", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(timeout_secs))
            .redirect(Policy::limited(10))
            .gzip(true)
            .brotli(true)
            .deflate(true)
            .build()
            .context("failed to build HTTP client")?;
        Ok(client)
    }
}

// Try HEAD first for status/length. If HEAD not supported or length unknown,
// fall back to GET with a 1-byte range to infer total size from Content-Range.
// pub async fn probe_status_len(client: &Client, url: &str) -> Result<(StatusCode, Option<u64>)> {
//     // HEAD
//     if let Ok(resp) = client.head(url).send().await {
//         let status = resp.status();
//         let len = resp
//             .headers()
//             .get(reqwest::header::CONTENT_LENGTH)
//             .and_then(|v| v.to_str().ok())
//             .and_then(|s| s.parse::<u64>().ok());
//         if len.is_some() || status != StatusCode::METHOD_NOT_ALLOWED {
//             return Ok((status, len));
//         }
//         // else fall through to GET
//     }

//     // GET with range 0-0 to avoid full body where possible
//     let resp = client
//         .get(url)
//         .header(reqwest::header::RANGE, "bytes=0-0")
//         .send()
//         .await
//         .with_context(|| format!("request failed for {url}"))?;
//     let status = resp.status();

//     // Prefer Content-Length, else parse Content-Range: bytes 0-0/12345
//     let len = resp
//         .headers()
//         .get(reqwest::header::CONTENT_LENGTH)
//         .and_then(|v| v.to_str().ok())
//         .and_then(|s| s.parse::<u64>().ok())
//         .or_else(|| {
//             resp.headers()
//                 .get(reqwest::header::CONTENT_RANGE)
//                 .and_then(|v| v.to_str().ok())
//                 .and_then(|cr| cr.split('/').last())
//                 .and_then(|total| total.parse::<u64>().ok())
//         });

//     Ok((status, len))
// }