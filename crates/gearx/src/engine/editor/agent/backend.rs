//! E1.10 — agent backends.
//!
//! The default backend is deterministic and offline: it maps a small
//! set of Chinese / English intents to tool calls. A real LLM adapter
//! can implement the same trait later without touching the panel.

use serde_json::json;

use super::protocol::{AgentReply, AgentRequest};

/// Turns a user prompt into prose + tool calls.
pub trait EditorAgentBackend: Send {
    fn respond(&mut self, request: &AgentRequest) -> AgentReply;
}

/// Offline intent matcher used by the editor by default.
#[derive(Debug, Default)]
pub struct RuleBasedBackend;

impl EditorAgentBackend for RuleBasedBackend {
    fn respond(&mut self, request: &AgentRequest) -> AgentReply {
        let prompt = request.prompt.trim();
        if prompt.is_empty() {
            return AgentReply::text("Empty prompt.");
        }
        let lower = prompt.to_lowercase();

        if prompt.contains("概览")
            || prompt.contains("场景状态")
            || lower.contains("summary")
            || lower.contains("scene state")
        {
            return AgentReply::call("get_scene_summary", json!({}));
        }
        if prompt.contains("列出")
            || prompt.contains("所有实体")
            || lower.contains("list")
            || lower.contains("entities")
        {
            return AgentReply::call("list_entities", json!({}));
        }
        if prompt.contains("加一个")
            || prompt.contains("生成一个")
            || prompt.contains("添加")
            || lower.contains("spawn")
            || lower.contains("add ")
        {
            return AgentReply::call(
                "spawn_entity",
                json!({
                    "name": spawn_name(prompt),
                    "position": [0.0, 0.0],
                    "color": color_for(&lower, prompt),
                }),
            );
        }
        if prompt.contains("删除选中") || lower.contains("delete selected") {
            return AgentReply::call("despawn_entity", json!({ "selected": true }));
        }
        if let Some((from, to)) = parse_rename(prompt) {
            return AgentReply::call("set_entity_name", json!({ "target": from, "name": to }));
        }
        if prompt.contains("保存场景") || lower.contains("save scene") {
            return AgentReply::text("Use `save_scene` with {path} (for example scenes/main.ron).");
        }
        if prompt.contains("加载场景") || lower.contains("load scene") {
            return AgentReply::text("Use `load_scene` with {path} (for example scenes/main.ron).");
        }

        AgentReply::text(
            "Available offline commands: 列出所有 entity / 场景概览 / 加一个红色方块 / 删除选中 / 把 X 改名为 Y.",
        )
    }
}

fn color_for(lower: &str, prompt: &str) -> [f32; 3] {
    if prompt.contains('红') || lower.contains("red") {
        [0.90, 0.25, 0.30]
    } else if prompt.contains('绿') || lower.contains("green") {
        [0.25, 0.80, 0.45]
    } else if prompt.contains('蓝') || lower.contains("blue") {
        [0.25, 0.55, 0.95]
    } else if prompt.contains('黄') || lower.contains("yellow") {
        [0.95, 0.80, 0.25]
    } else if prompt.contains('紫') || lower.contains("purple") {
        [0.80, 0.40, 0.90]
    } else {
        [0.55, 0.65, 0.85]
    }
}

fn spawn_name(prompt: &str) -> String {
    if let Some(index) = prompt.find("叫") {
        let name = prompt[index + "叫".len()..].trim();
        if !name.is_empty() {
            return name
                .trim_matches(|c| c == '"' || c == '“' || c == '”')
                .to_owned();
        }
    }
    if let Some(start) = prompt.find('"') {
        if let Some(end) = prompt[start + 1..].find('"') {
            return prompt[start + 1..start + 1 + end].to_owned();
        }
    }
    "Sprite".to_owned()
}

fn parse_rename(prompt: &str) -> Option<(String, String)> {
    if let Some(rest) = prompt.strip_prefix("把") {
        if let Some((from, to)) = rest.split_once("改名为") {
            return Some((from.trim().to_owned(), to.trim().to_owned()));
        }
    }
    let lower = prompt.to_lowercase();
    if lower.starts_with("rename ") {
        let rest = &prompt["rename ".len()..];
        if let Some((from, to)) = rest.split_once(" to ") {
            return Some((from.trim().to_owned(), to.trim().to_owned()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(prompt: &str) -> AgentReply {
        RuleBasedBackend.respond(&AgentRequest {
            prompt: prompt.to_owned(),
            tools: Vec::new(),
        })
    }

    #[test]
    fn lists_entities() {
        let reply = reply("列出所有 entity");
        assert_eq!(reply.calls.len(), 1);
        assert_eq!(reply.calls[0].name, "list_entities");
    }

    #[test]
    fn spawns_red_sprite() {
        let reply = reply("加一个红色方块");
        assert_eq!(reply.calls[0].name, "spawn_entity");
        let color = reply.calls[0].args["color"].as_array().unwrap();
        assert_eq!(color.len(), 3);
        assert!((color[0].as_f64().unwrap() - 0.90).abs() < 1e-5);
        assert!((color[1].as_f64().unwrap() - 0.25).abs() < 1e-5);
        assert!((color[2].as_f64().unwrap() - 0.30).abs() < 1e-5);
    }

    #[test]
    fn deletes_selection() {
        let reply = reply("删除选中");
        assert_eq!(reply.calls[0].name, "despawn_entity");
        assert_eq!(reply.calls[0].args["selected"], true);
    }

    #[test]
    fn renames_entity() {
        let reply = reply("把 hero 改名为 villain");
        assert_eq!(reply.calls[0].name, "set_entity_name");
        assert_eq!(reply.calls[0].args["target"], "hero");
        assert_eq!(reply.calls[0].args["name"], "villain");
    }

    #[test]
    fn falls_back_to_help() {
        let reply = reply("hello there");
        assert!(reply.calls.is_empty());
        assert!(reply.text.contains("list_entities") || reply.text.contains("列出"));
    }
}
