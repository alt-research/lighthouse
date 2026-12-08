//! Bounded complete-private-packet reads. Admission is reserved by the caller
//! before this filter, so a partial body must not hold its reservation forever.
use bytes::{Buf, Bytes, BytesMut};
use futures::{Stream, StreamExt, pin_mut};
use std::time::Duration;
use warp::{Filter, Rejection, filters::BoxedFilter};

pub(crate) const NATIVE_BODY_DEADLINE: Duration = Duration::from_secs(8);

pub(crate) fn body(limit: u64) -> BoxedFilter<(Bytes,)> {
    warp::body::content_length_limit(limit)
        .and(warp::body::stream())
        .and_then(move |stream| collect(stream, limit))
        .boxed()
}
async fn collect<S, B>(stream: S, limit: u64) -> Result<Bytes, Rejection>
where
    S: Stream<Item = Result<B, warp::Error>> + Send,
    B: Buf + Send,
{
    tokio::time::timeout(NATIVE_BODY_DEADLINE, async move {
        pin_mut!(stream);
        let mut body = BytesMut::new();
        while let Some(chunk) = stream.next().await {
            let mut chunk = chunk.map_err(|_| {
                warp_utils::reject::custom_bad_request("native request body interrupted".into())
            })?;
            let count = chunk.remaining();
            let total = body.len().checked_add(count).ok_or_else(|| {
                warp_utils::reject::custom_bad_request("native request body length overflow".into())
            })?;
            if total as u128 > u128::from(limit) {
                return Err(warp_utils::reject::custom_bad_request(
                    "native request body exceeds its limit".into(),
                ));
            }
            body.extend_from_slice(&chunk.copy_to_bytes(count));
        }
        Ok(body.freeze())
    })
    .await
    .map_err(|_| {
        warp_utils::reject::custom_bad_request("native request body deadline exceeded".into())
    })?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use warp::Reply;

    #[tokio::test]
    async fn native_partial_body_deadline_releases_admission_on_real_http() {
        let admissions = Arc::new(tokio::sync::Semaphore::new(1));
        let route_admissions = admissions.clone();
        let route = warp::path("packet")
            .and(warp::path::end())
            .and_then(move || {
                let admissions = route_admissions.clone();
                async move {
                    admissions.try_acquire_owned().map_err(|_| {
                        warp_utils::reject::custom_server_error("admission unavailable".into())
                    })
                }
            })
            .and(body(64))
            .map(|_permit: tokio::sync::OwnedSemaphorePermit, bytes: Bytes| {
                warp::reply::json(&bytes.len()).into_response()
            })
            .recover(|error| async move {
                Ok::<_, std::convert::Infallible>(
                    warp_utils::reject::convert_rejection::<warp::reply::Response>(Err(error))
                        .await,
                )
            });
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(warp::serve(route).incoming(listener).run());
        let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
        client.write_all(b"POST /packet HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\nConnection: close\r\n\r\na").await.unwrap();
        // Drive actual socket admission before observing its held reservation.
        tokio::time::timeout(Duration::from_secs(2), async {
            while admissions.available_permits() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let mut response = Vec::new();
        tokio::time::timeout(
            NATIVE_BODY_DEADLINE + Duration::from_secs(3),
            client.read_to_end(&mut response),
        )
        .await
        .unwrap()
        .unwrap();
        let response = String::from_utf8(response).unwrap();
        assert!(response.starts_with("HTTP/1.1 400"), "{response}");
        assert!(
            response.contains("native request body deadline exceeded"),
            "{response}"
        );
        assert_eq!(admissions.available_permits(), 1);
        let result = reqwest::Client::new()
            .post(format!("http://{address}/packet"))
            .body("done")
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), reqwest::StatusCode::OK);
        assert_eq!(result.text().await.unwrap(), "4");
        server.abort();
    }
}
