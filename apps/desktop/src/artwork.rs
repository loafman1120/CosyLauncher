use gpui::http_client::{
    AsyncBody, HttpClient, Method, Request, RequestTimeout, Response, Url, http::HeaderValue,
};
use std::{pin::Pin, sync::Arc, time::Duration};
use tokio::runtime::Handle;

pub struct ArtworkClient {
    client: reqwest::Client,
    runtime: Handle,
}

impl ArtworkClient {
    pub fn new(runtime: Handle) -> reqwest::Result<Arc<Self>> {
        let client = reqwest::Client::builder()
            .https_only(true)
            .user_agent(concat!("CosyLauncher/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()?;
        Ok(Arc::new(Self { client, runtime }))
    }
}

impl HttpClient for ArtworkClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }
    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> Pin<Box<dyn Future<Output = gpui::Result<Response<AsyncBody>>> + Send>> {
        let client = self.client.clone();
        // GPUI polls assets on its own executor, outside the Tokio runtime.
        let task = self.runtime.spawn(async move {
            if request.method() != Method::GET {
                return Err(std::io::Error::other("expected image GET").into());
            }
            let mut get = client.get(request.uri().to_string());
            if let Some(timeout) = request.extensions().get::<RequestTimeout>() {
                get = get.timeout(timeout.0.min(Duration::from_secs(20)));
            }
            let mut response = get.send().await?.error_for_status()?;
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                if bytes.len() + chunk.len() > launcher_core::image::DEFAULT_MAX_BYTES {
                    return Err(std::io::Error::other("image size limit exceeded").into());
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(Response::new(bytes.into()))
        });
        Box::pin(async move { task.await? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_insecure_artwork() {
        let client = ArtworkClient::new(Handle::current()).unwrap();
        assert!(
            client
                .get("http://example.org/icon.png", ().into(), true)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    #[ignore = "requires access to the Modrinth CDN"]
    async fn downloads_modrinth_artwork() {
        let client = ArtworkClient::new(Handle::current()).unwrap();
        let response = client
            .get(
                "https://cdn.modrinth.com/data/P7dR8mSH/icon.png",
                ().into(),
                true,
            )
            .await
            .unwrap();
        let gpui::http_client::Inner::Bytes(data) = response.into_body().0 else {
            panic!("expected image data")
        };
        assert!(data.get_ref().starts_with(b"\x89PNG"));
    }
}
