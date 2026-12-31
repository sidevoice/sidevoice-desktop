//! Windows: the bundled TLS.

use url::Url;

use super::{bundled, NetError, Os, Request, Response, Socket, SocketRequest, Trust};

pub(super) struct Native;

impl Os for Native {
    async fn send(request: Request, url: Url, trust: Trust) -> Result<Response, NetError> {
        bundled::send(request, url, trust).await
    }

    async fn open_socket(request: SocketRequest, url: Url, trust: Trust) -> Result<Socket, NetError> {
        bundled::open_socket(request, url, trust).await
    }
}
