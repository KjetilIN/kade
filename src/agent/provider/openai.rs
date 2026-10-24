//! OpenAI: its own models over the Responses API. OpenAI's reasoning models
//! only take tools over Responses, and Kade's agent always sends tools.

use rig::driver::DynModel;
use rig::http_client::DynHttpClient;
use rig::operation::Completion;
use rig::providers::openai::OpenAIConfig;

use super::ModelWire;
use crate::agent::models::{FetchError, FetchedModel};

/// `model_id` on the shared reqwest transport.
pub fn build_model(model_id: &str, api_key: String) -> DynModel<Completion> {
    build_model_on(rig_reqwest::shared(), model_id, api_key)
}

/// `model_id` on `http`, so tests can record requests and script replies.
pub fn build_model_on(
    http: DynHttpClient,
    model_id: &str,
    api_key: String,
) -> DynModel<Completion> {
    OpenAIConfig::new(api_key)
        .connect(http)
        .responses(model_id)
        .erase()
}

/// Every model the key can use, from `GET /v1/models`. All of OpenAI's own
/// models go over Responses; `models::fetch_models` drops non-chat ones.
pub async fn list_models(
    api_key: String,
    http: DynHttpClient,
) -> Result<Vec<FetchedModel>, FetchError> {
    let list = OpenAIConfig::new(api_key)
        .connect(http)
        .list_models()
        .await
        .map_err(|error| FetchError::Http(error.to_string()))?;
    Ok(list
        .into_iter()
        .map(|model| FetchedModel::new(model.id, Some(ModelWire::OpenAiResponses)))
        .collect())
}

/// Scripted Responses replies, shared with the agent loop's tests.
#[cfg(test)]
pub mod fixtures {
    /// A Responses reply whose only output is one call of `tool`.
    pub fn tool_call_reply(call_id: &str, tool: &str, arguments: &str) -> String {
        serde_json::json!({
            "id": "resp_1",
            "object": "response",
            "status": "completed",
            "model": "gpt-6-sol",
            "output": [{
                "type": "function_call",
                "id": "fc_1",
                "call_id": call_id,
                "name": tool,
                "arguments": arguments,
                "status": "completed"
            }],
            "usage": { "input_tokens": 10, "output_tokens": 5, "total_tokens": 15 }
        })
        .to_string()
    }

    /// A Responses reply with a plain text answer.
    pub fn text_reply(text: &str) -> String {
        serde_json::json!({
            "id": "resp_2",
            "object": "response",
            "status": "completed",
            "model": "gpt-6-sol",
            "output": [{
                "type": "message",
                "id": "msg_1",
                "role": "assistant",
                "status": "completed",
                "content": [{ "type": "output_text", "text": text, "annotations": [] }]
            }],
            "usage": { "input_tokens": 10, "output_tokens": 5, "total_tokens": 15 }
        })
        .to_string()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use rig::completion::CompletionRequest;
    use rig::test_utils::RecordingHttpClient;

    use super::fixtures::{text_reply, tool_call_reply};
    use super::*;
    use crate::agent::tools::tool_types::ToolType;

    #[tokio::test]
    async fn requests_go_to_the_responses_endpoint_with_the_key_and_tools() {
        let recorder = RecordingHttpClient::new(text_reply("hi"));
        let model = build_model_on(
            DynHttpClient::new(recorder.clone()),
            "gpt-6-sol",
            "sk-test".into(),
        );
        let request =
            CompletionRequest::new("hi").tools(ToolType::ALL.map(ToolType::definition).to_vec());

        let response = model.call(request).await.unwrap();

        assert_eq!(response.text(), "hi");
        let sent = recorder.requests().into_iter().next().unwrap();
        assert_eq!(sent.uri, "https://api.openai.com/v1/responses");
        assert_eq!(sent.headers["authorization"], "Bearer sk-test");
        let body: serde_json::Value = serde_json::from_slice(&sent.body).unwrap();
        assert_eq!(body["model"], "gpt-6-sol");
        let tools: Vec<_> = body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(tools, ToolType::ALL.map(ToolType::name));
    }

    #[tokio::test]
    async fn models_are_listed_from_the_models_endpoint_and_filtered_to_chat() {
        let recorder = RecordingHttpClient::new(
            serde_json::json!({
                "object": "list",
                "data": [
                    { "id": "gpt-6-sol", "object": "model", "created": 1, "owned_by": "openai" },
                    { "id": "text-embedding-3-large", "object": "model", "created": 1, "owned_by": "openai" },
                    { "id": "gpt-7-nova", "object": "model", "created": 1, "owned_by": "openai" }
                ]
            })
            .to_string(),
        );

        let models = crate::agent::models::fetch_models(
            crate::agent::provider::KadeAgentProvider::OpenAi,
            "sk-test".into(),
            DynHttpClient::new(recorder.clone()),
        )
        .await
        .unwrap();

        assert_eq!(
            models,
            [
                FetchedModel::new("gpt-6-sol", Some(ModelWire::OpenAiResponses)),
                FetchedModel::new("gpt-7-nova", Some(ModelWire::OpenAiResponses)),
            ]
        );
        let request = recorder.requests().into_iter().next().unwrap();
        assert_eq!(request.uri, "https://api.openai.com/v1/models");
        assert_eq!(request.headers["authorization"], "Bearer sk-test");
    }

    #[tokio::test]
    async fn a_function_call_reply_becomes_a_tool_call() {
        let recorder = RecordingHttpClient::new(tool_call_reply(
            "call_1",
            "read_table_columns",
            r#"{"table":"users"}"#,
        ));
        let model = build_model_on(DynHttpClient::new(recorder), "gpt-6-sol", "sk-test".into());

        let response = model.call(CompletionRequest::new("hi")).await.unwrap();

        let calls: Vec<_> = response.tool_calls().collect();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id.wire(), "call_1");
        assert_eq!(calls[0].function.name.as_str(), "read_table_columns");
        assert_eq!(
            calls[0].function.arguments_value(),
            serde_json::json!({ "table": "users" })
        );
    }
}
