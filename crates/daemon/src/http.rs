//! Requests that remotes make. Only to hosts a person has approved, so
//! redirects are not followed.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

use crate::error::Failure;

pub type Request = ureq::http::Request<String>;

pub fn request(
    method: &str,
    url: &str,
    headers: &BTreeMap<String, String>,
    body: String,
) -> Result<Request, Failure> {
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    for (k, v) in headers {
        request = request.header(k, v);
    }
    request.body(body).map_err(|e| Failure::bad_request(e.to_string()))
}

/// Returns the beginning of the answer, at most `max` bytes.
pub async fn send(request: Request, timeout: Duration, max: usize) -> Result<String, Failure> {
    let work = move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .build()
            .into();
        let mut response = agent.run(request).map_err(Failure::failed)?;
        let status = response.status();
        if status.is_client_error() || status.is_server_error() {
            return Err(Failure::failed(format!("the server answered {status}")));
        }
        let mut bytes = Vec::new();
        response.body_mut().as_reader().take(max as u64).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    tokio::task::spawn_blocking(work).await.map_err(Failure::failed)?
}
