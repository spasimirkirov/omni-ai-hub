//! Sound on its way to a program: the first part goes out as soon as it is made. It is the same file
//! as when it came whole, only sooner.

use axum::body::Body;
use bytes::Bytes;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::calls::Call;

/// Parts wait here, not at their maker: one who plays while reading must not hold up a voice.
pub type Parts = UnboundedReceiver<Result<Bytes, String>>;

pub struct Sound {
    first: Bytes,
    rest: Option<Parts>,
}

impl Sound {
    pub fn whole(all: Bytes) -> Sound {
        Sound { first: all, rest: None }
    }

    /// Waits for the first part: until then another provider can still be asked.
    pub async fn begin(mut parts: Parts) -> Result<Sound, String> {
        loop {
            match parts.recv().await {
                Some(Ok(first)) if first.is_empty() => {}
                Some(Ok(first)) => return Ok(Sound { first, rest: Some(parts) }),
                Some(Err(why)) => return Err(why),
                None => return Err("No sound was made.".into()),
            }
        }
    }

    /// `limit`: the most bytes that are taken.
    pub fn of_response(mut response: reqwest::Response, limit: usize) -> Parts {
        let (to, parts) = unbounded_channel();
        tokio::spawn(async move {
            let mut size = 0;
            loop {
                let part = match response.chunk().await {
                    Ok(Some(part)) => Ok(part),
                    Ok(None) => return,
                    Err(_) => Err("The connection broke.".to_string()),
                };
                size += part.as_ref().map_or(limit, |p| p.len());
                if to.send(part).is_err() || size >= limit {
                    return;
                }
            }
        });
        parts
    }

    pub async fn all(self) -> Result<Bytes, String> {
        let Some(mut rest) = self.rest else { return Ok(self.first) };
        let mut all = self.first.to_vec();
        while let Some(part) = rest.recv().await {
            all.extend_from_slice(&part?);
        }
        Ok(all.into())
    }

    /// The call ends with the last part.
    pub fn body(self, mut call: Call) -> Body {
        call.first_token();
        let Some(rest) = self.rest else { return Body::from(self.first) };
        // Until the end is seen, a program that hangs up is what ended it.
        call.row.error = "stopped".into();
        Body::from_stream(futures_util::stream::unfold((Some(self.first), Some(rest), call), |(first, rest, mut call)| async move {
            if let Some(first) = first {
                return Some((Ok(first), (None, rest, call)));
            }
            let mut rest = rest?;
            let next = match call.here() {
                Some(here) => here.run(rest.recv()).await?,
                None => rest.recv().await,
            };
            match next {
                Some(Ok(part)) => Some((Ok(part), (None, Some(rest), call))),
                Some(Err(why)) => {
                    call.row.error = "stream_cut".into();
                    Some((Err(std::io::Error::other(why)), (None, None, call)))
                }
                None => {
                    call.row.error.clear();
                    None
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn it_begins_with_the_first_part_and_a_failure_before_it_is_an_error() {
        let (to, parts) = unbounded_channel();
        to.send(Ok(Bytes::new())).unwrap();
        to.send(Ok(Bytes::from("ab"))).unwrap();
        let sound = Sound::begin(parts).await.unwrap();
        to.send(Ok(Bytes::from("cd"))).unwrap();
        drop(to);
        assert_eq!(sound.all().await.unwrap(), "abcd");
        let (to, parts) = unbounded_channel();
        to.send(Err("no voice".into())).unwrap();
        assert_eq!(Sound::begin(parts).await.err().unwrap(), "no voice");
        let (to, parts) = unbounded_channel();
        drop(to);
        assert!(Sound::begin(parts).await.is_err());
        let (to, parts) = unbounded_channel();
        to.send(Ok(Bytes::from("ab"))).unwrap();
        to.send(Err("broke".into())).unwrap();
        assert_eq!(Sound::begin(parts).await.unwrap().all().await.unwrap_err(), "broke");
    }
}
