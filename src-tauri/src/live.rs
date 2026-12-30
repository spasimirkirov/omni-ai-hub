//! What a local engine is doing right now, by its own words. Basalt answers this; nothing is saved or passed on.

use std::time::Duration;

use serde_json::{json, Value};

use crate::config::Provider;
use crate::upstream::{auth_headers, read_limited};

const MAX_ANSWER: usize = 8 * 1024 * 1024;

/// Does this provider tell what it is doing?
pub fn tells(provider: &Provider) -> bool {
    provider.preset == "basalt"
}

/// Its figures, its slots and the log lines after `after`. A part that did not come is null: another
/// version of the engine may not have it. An error only when the engine does not answer at all.
pub async fn look(client: &reqwest::Client, provider: &Provider, key: &str, after: Option<u64>) -> Result<Value, String> {
    let root = provider.base_url.trim_end_matches('/').trim_end_matches("/v1").to_string();
    let get = |path: String| {
        let request = client.get(format!("{root}{path}")).headers(auth_headers(provider, key)).timeout(Duration::from_secs(4));
        async move {
            let response = request.header("accept", "application/json").send().await.map_err(|_| None)?;
            if !response.status().is_success() {
                return Err(Some(response.status().as_u16()));
            }
            let raw = read_limited(response, MAX_ANSWER).await.map_err(|_| None)?;
            serde_json::from_slice::<Value>(&raw).map_err(|_| Some(200))
        }
    };
    let logs = after.map_or("/api/logs?limit=200".to_string(), |id| format!("/api/logs?after={id}&limit=500"));
    let (metrics, slots, logs) = tokio::join!(get("/metrics".into()), get("/slots".into()), get(logs));
    match (&metrics, &slots, &logs) {
        (Err(None), Err(None), Err(None)) => return Err(format!("{} is not running.", provider.name)),
        (Err(Some(401 | 403)), ..) => return Err(format!("{} wants its key. Paste it under Connection.", provider.name)),
        _ => {}
    }
    Ok(json!({"metrics": metrics.ok(), "slots": slots.ok(), "logs": logs.ok()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, StatusCode, Uri};
    use axum::routing::get;
    use axum::{Json, Router};

    async fn engine(old: bool) -> Provider {
        let app = Router::new()
            .route("/metrics", get(|headers: HeaderMap| async move {
                if headers["authorization"] == "Bearer right" { Ok(Json(json!({"live": {"state": "idle"}}))) } else { Err(StatusCode::UNAUTHORIZED) }
            }))
            .route("/api/logs", get(|uri: Uri| async move { Json(json!({"asked": uri.query()})) }));
        let app = if old { app } else { app.route("/slots", get(|| async { Json(json!([{"id": 0}])) })) };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://127.0.0.1:{}/v1", listener.local_addr().unwrap().port());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Provider { name: "Basalt".into(), preset: "basalt".into(), base_url, ..Default::default() }
    }

    #[tokio::test]
    async fn every_part_comes_and_a_missing_one_breaks_nothing() {
        let client = crate::upstream::api_client();
        let seen = look(&client, &engine(false).await, "right", None).await.unwrap();
        assert_eq!(seen, json!({"metrics": {"live": {"state": "idle"}}, "slots": [{"id": 0}], "logs": {"asked": "limit=200"}}));
        let seen = look(&client, &engine(true).await, "right", Some(7)).await.unwrap();
        assert_eq!((&seen["slots"], &seen["logs"]["asked"]), (&Value::Null, &json!("after=7&limit=500")));
        assert!(look(&client, &engine(false).await, "wrong", None).await.unwrap_err().contains("wants its key"));
        let gone = Provider { name: "Basalt".into(), preset: "basalt".into(), base_url: "http://127.0.0.1:1/v1".into(), ..Default::default() };
        assert_eq!(look(&client, &gone, "", None).await.unwrap_err(), "Basalt is not running.");
    }
}
