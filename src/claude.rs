//! Claude as Lookout's brain, through Anthropic's own SDK. The key or sign-in is found by the SDK
//! (ANTHROPIC_API_KEY, or `ant auth login`): Lookout never asks for it, stores it or logs it.

use anthropic::error::RequestError;
use anthropic::types::beta::messages::*;
use anthropic::{ApiErrorKind, CallError, Client};
use anyhow::{Result, anyhow, bail};
use serde_json::Value;
use std::time::Duration;

pub const MODELS: [(&str, &str); 3] = [("opus", "claude-opus-5-6"), ("sonnet", "claude-sonnet-5-6"), ("haiku", "claude-haiku-5-5")];

/// Ask with the same chat messages the local models get; the reply's text comes back.
pub fn ask(model: &str, messages: &Value) -> Result<String> {
    // the SDK is async and Lookout isn't: a small runtime for the one call
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async {
        let client = Client::from_env()?;
        send(&client, model, messages).await
    })
}

fn params(model: &str, messages: &Value) -> MessageCreateParams {
    let (mut system, mut turns) = (String::new(), vec![]);
    for m in messages.as_array().into_iter().flatten() {
        if m["role"] == "system" {
            system.push_str(m["content"].as_str().unwrap_or(""));
            continue;
        }
        let mut blocks: Vec<BetaContentBlockParam> = vec![];
        if let Some(t) = m["content"].as_str() {
            blocks.push(t.into());
        }
        for p in m["content"].as_array().into_iter().flatten() {
            if let Some(t) = p["text"].as_str() {
                blocks.push(t.into());
            } else if let Some(d) = p["image_url"]["url"].as_str().and_then(|u| u.strip_prefix("data:image/jpeg;base64,")) {
                blocks.push(BetaImageBlockParam::from_base64(d, BetaBase64ImageSourceMediaType::Jpeg).into());
            }
        }
        turns.push(BetaMessageParam::user(blocks));
    }
    let mut p = MessageCreateParams::new(model, turns, 16000).output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium));
    if !system.is_empty() {
        p = p.system(system);
    }
    // a declined request is retried on another Claude model by the API (Haiku has no such fallback)
    if !model.contains("haiku") {
        p = p.add_beta("server-side-fallback-2026-07-01").fallbacks(BetaFallbacksParam::Default);
    }
    p
}

async fn send(client: &Client, model: &str, messages: &Value) -> Result<String> {
    let reply = client.beta().messages().create(params(model, messages)).timeout(Duration::from_secs(120)).await.map_err(|e| match e {
        CallError::Request(RequestError::MissingCredentials { .. }) => anyhow!("Claude needs your sign-in: run `ant auth login`, or set ANTHROPIC_API_KEY, then restart Lookout"),
        CallError::Api(e) if e.kind() == ApiErrorKind::Authentication => anyhow!("Claude didn't accept the sign-in or key: it may have expired"),
        CallError::Api(e) if e.kind() == ApiErrorKind::RateLimit => anyhow!("Claude says too many requests: wait a little"),
        CallError::Timeout(_) => anyhow!("Claude took too long to answer"),
        CallError::Connection(_) => anyhow!("I can't reach Claude: is the internet on?"),
        e => anyhow!("Claude: {e}"),
    })?;
    match reply.stop_reason {
        Some(BetaStopReason::Refusal) => bail!("Claude declined that request"),
        Some(BetaStopReason::MaxTokens) => bail!("Claude's answer was too long and got cut off"),
        _ => Ok(reply.text()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block<T>(f: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    #[test]
    fn sends_words_and_screenshot_and_reads_the_answer() {
        let api = anthropic::transport::mock::MockHttpClient::new();
        api.push_message(BetaMessage::mock("click #3"));
        let m = json!([
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": [{"type": "text", "text": "what is this"}, {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,AAAA"}}]},
        ]);
        assert_eq!(block(send(&api.client(), "claude-opus-5-6", &m)).unwrap(), "click #3");
        let sent = api.last_request().json();
        assert_eq!(sent["model"], "claude-opus-5-6");
        assert!(sent["system"].to_string().contains("be brief"));
        assert_eq!(sent["messages"][0]["content"][0]["text"], "what is this");
        assert_eq!(sent["messages"][0]["content"][1]["source"]["data"], "AAAA");
        assert_eq!(sent["fallbacks"], "default");
        assert!(sent.get("temperature").is_none(), "current models refuse it");
    }

    #[test]
    fn a_bad_key_is_said_plainly() {
        let api = anthropic::transport::mock::MockHttpClient::new();
        api.push_json(401, json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}).to_string());
        let e = block(send(&api.client(), "claude-haiku-5-5", &json!([{"role": "user", "content": "hi"}]))).unwrap_err().to_string();
        assert!(e.contains("sign-in or key"), "{e}");
        assert!(api.last_request().json().get("fallbacks").is_none());
    }
}
