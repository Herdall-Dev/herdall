//! Devin's cloud sessions. Herdall's plugin for Devin (`packaging/devin-plugin`) brings the hooks; there
//! are none on a computer of the user.
//!
//! Measured in real sessions on 2026-12-30 and 31: the first prompt and the title reach no hook, Devin
//! talks through its tool `message_user`, and a `Stop` follows a question like it follows an answer. That
//! `Stop` can overtake the end of the tool, so what Devin says counts from `PreToolUse` on. Nothing that
//! happens before the machine is up reaches a hook: the start of the first tool, or a whole first turn with
//! its question.

use crate::adapters::{
    drop_missing_session, drop_non_object, env_project_root_hint, str_field, AnswerStep, ParseOutcome,
};
use crate::protocol::{
    make_session_key, AgentKind, AgentSurface, CanonicalEvent, EventKind, EventSource, RawHookEnvelope, WaitReason,
};
use crate::redact::{
    extract_plan_steps_update, extract_tool_human_summary, sanitize_tool_human_summary, summarize_error,
    summarize_outcome, summarize_prompt, summarize_tool_target, MAX_PROMPT_CHARS,
};
use serde_json::{Map, Value};
use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

/// The tool that Devin speaks with.
pub const TALK: &str = "message_user";
const MESSAGE_TAG: &str = "<received_chat_message";
const MESSAGE_END: &str = "</received_chat_message>";

fn event_name<'a>(obj: &'a Map<String, Value>, envelope: &'a RawHookEnvelope) -> &'a str {
    str_field(obj, &["hook_event_name"]).unwrap_or(&envelope.event_hint)
}

fn input(obj: &Map<String, Value>) -> Option<&Map<String, Value>> {
    obj.get("tool_input")?.as_object()
}

/// `block_on_user` alone says nothing: it is also set on the last message of finished work.
fn is_question(message: &Map<String, Value>) -> bool {
    let flag = |key: &str| message.get(key).and_then(Value::as_bool) == Some(true);
    flag("block_on_user")
        && (message.get("questions").and_then(Value::as_array).is_some_and(|q| !q.is_empty())
            || str_field(message, &["content_type"]) == Some("user_question")
            || (wanted_action(message).is_some() && !flag("everything_done")))
}

/// `user_action_required` says in Devin's own words what the user has to do, or `None`.
fn wanted_action(message: &Map<String, Value>) -> Option<&str> {
    str_field(message, &["user_action_required"])
        .filter(|action| !["", "none", "null"].contains(&action.trim().to_ascii_lowercase().as_str()))
}

/// The question itself. The message beside it is often only a report of what was done, and a long one
/// would be cut off before its question.
fn question_text(message: &Map<String, Value>) -> Option<&str> {
    let first = message.get("questions").and_then(|q| q.get(0));
    let said = str_field(message, &["message"]);
    first
        .and_then(|q| q.as_str().or_else(|| str_field(q.as_object()?, &["question"])))
        .or_else(|| said.filter(|text| text.chars().count() <= MAX_PROMPT_CHARS))
        .or_else(|| wanted_action(message))
        .or(said)
}

fn human_summary(tool_name: &str, obj: &Map<String, Value>) -> Option<String> {
    if tool_name == TALK {
        return input(obj).and_then(|m| str_field(m, &["message"])).and_then(sanitize_tool_human_summary);
    }
    extract_tool_human_summary(tool_name, obj.get("tool_input"))
}

/// What the user wrote. Devin wraps it in a tag that also has the user's name and email address, and
/// puts rules of its own around it. None when the tag cannot be read, so that nothing of it gets out.
fn chat_text(prompt: &str) -> Option<Cow<'_, str>> {
    if !prompt.contains(MESSAGE_TAG) {
        return Some(prompt.into());
    }
    let mut texts = Vec::new();
    let mut rest = prompt;
    while let Some(at) = rest.find(MESSAGE_TAG) {
        let tag = &rest[at + MESSAGE_TAG.len()..];
        let body = &tag[tag_end(tag)?..];
        let end = body.find(MESSAGE_END);
        texts.push(body[..end.unwrap_or(body.len())].trim());
        rest = end.map_or("", |end| &body[end + MESSAGE_END.len()..]);
    }
    let text = texts.join("\n");
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
    Some(chosen_answers(&text).unwrap_or(text).into())
}

/// An answer given with a button: `<user_answers> Question 1: Selected: Blue </user_answers>`.
fn chosen_answers(text: &str) -> Option<String> {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*Question \d+:\s*(?:Selected:\s*)?").unwrap());
    let answers = text.trim().strip_prefix("<user_answers>")?;
    let answers = answers.strip_suffix("</user_answers>").unwrap_or(answers);
    Some(LABEL.replace_all(answers, "\n").trim().to_string())
}

/// Behind the `>` that ends a tag. One inside a quoted value does not.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in tag.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(at + 1),
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            _ => {}
        }
    }
    None
}

/// `Stop` often has no text, so the last thing that Devin said is its answer.
pub fn answer_step(envelope: &RawHookEnvelope) -> Option<(String, AnswerStep<'_>)> {
    let obj = envelope.payload.as_object()?;
    let step = match event_name(obj, envelope) {
        "UserPromptSubmit" => AnswerStep::TurnStarted,
        "PreToolUse" | "PostToolUse" if str_field(obj, &["tool_name"]) == Some(TALK) => {
            AnswerStep::Text(str_field(input(obj)?, &["message"])?)
        }
        "Stop" => AnswerStep::TurnEnded,
        _ => return None,
    };
    Some((make_session_key(AgentKind::Devin, str_field(obj, &["session_id"])?), step))
}

/// The session and the text when a hook says that Devin has said something other than a question.
pub fn said(envelope: &RawHookEnvelope) -> Option<(String, &str)> {
    let obj = envelope.payload.as_object()?;
    if event_name(obj, envelope) != "PostToolUse" || input(obj).is_some_and(is_question) {
        return None;
    }
    match answer_step(envelope)? {
        (key, AnswerStep::Text(text)) => Some((key, text)),
        _ => None,
    }
}

/// Whether Devin just ended its turn with the tool `stop`, so without a word to the user.
pub fn stops_silently(envelope: &RawHookEnvelope) -> bool {
    envelope.payload.as_object().is_some_and(|obj| {
        event_name(obj, envelope) == "PostToolUse"
            && str_field(obj, &["tool_name"]) == Some("stop")
            && obj.get("tool_response").and_then(|r| r.get("success")).and_then(Value::as_bool) == Some(true)
    })
}

pub fn parse(envelope: &RawHookEnvelope) -> ParseOutcome {
    let Some(obj) = envelope.payload.as_object() else {
        return drop_non_object(envelope);
    };
    let event_name = event_name(obj, envelope);
    let Some(session_id) = str_field(obj, &["session_id"]) else {
        return drop_missing_session(envelope, event_name);
    };
    let project_root = env_project_root_hint(&envelope.env_hints, None);
    let tool_name = str_field(obj, &["tool_name"]).unwrap_or("unknown_tool");
    let args = obj.get("tool_input");
    let tool_call_id = str_field(obj, &["tool_use_id"]).map(str::to_string);
    let target = || {
        (tool_name != TALK).then(|| summarize_tool_target(tool_name, args, project_root.as_deref())).flatten()
    };
    let mut tool_human_summary = None;
    let mut plan_steps_update = None;

    let kind = match (event_name, tool_name) {
        // A machine that wakes up says nothing about the session: it stays finished, or keeps its question.
        ("SessionStart", _) if str_field(obj, &["source"]) == Some("resume") => return ParseOutcome::Ignored,
        ("SessionStart", _) => EventKind::SessionStarted,
        ("UserPromptSubmit", _) => EventKind::TurnStarted {
            prompt_preview: str_field(obj, &["prompt"]).and_then(chat_text).and_then(|text| summarize_prompt(&text)),
            invocation_num: None,
        },
        ("PreToolUse" | "PostToolUse", TALK) if input(obj).is_some_and(is_question) => EventKind::WaitingForInput {
            reason: WaitReason::Question,
            message_preview: input(obj).and_then(question_text).and_then(summarize_prompt),
            tool_name: None,
            target_summary: None,
        },
        // They only wait for a command that still runs, or end the turn.
        ("PreToolUse" | "PostToolUse", "get_output" | "stop") => EventKind::ActivityPing,
        ("PreToolUse", _) => {
            tool_human_summary = human_summary(tool_name, obj);
            plan_steps_update = extract_plan_steps_update(tool_name, args);
            EventKind::ToolStarted {
                tool_call_id,
                tool_name: tool_name.to_string(),
                target_summary: target(),
            }
        }
        ("PostToolUse", _) => {
            tool_human_summary = human_summary(tool_name, obj);
            // Never the output, which can hold anything.
            let response = obj.get("tool_response").and_then(Value::as_object);
            let error_summary = response.and_then(|r| str_field(r, &["error"])).and_then(summarize_error).or_else(|| {
                let failed = response.and_then(|r| r.get("success")).and_then(Value::as_bool) == Some(false);
                failed.then(|| format!("{tool_name} failed"))
            });
            if error_summary.is_none() {
                plan_steps_update = extract_plan_steps_update(tool_name, args);
            }
            EventKind::ToolFinished {
                tool_call_id,
                tool_name: tool_name.to_string(),
                target_summary: target(),
                ok: error_summary.is_none(),
                error_summary,
                duration_ms: None,
            }
        }
        ("Stop", _) => EventKind::TurnFinished {
            termination_reason: Some("completed".into()),
            error_summary: None,
            outcome_preview: str_field(obj, &["last_assistant_message"]).and_then(summarize_outcome),
            fully_idle: Some(true),
        },
        _ => return ParseOutcome::Ignored,
    };

    ParseOutcome::Parsed(CanonicalEvent {
        id: None,
        seq: 0,
        source: EventSource::Hook,
        session_key: make_session_key(AgentKind::Devin, session_id),
        agent: AgentKind::Devin,
        surface: AgentSurface::Unknown,
        timestamp_ms: envelope.received_at_ms,
        cwd: project_root.clone(),
        project_root,
        model: None,
        kind,
        parent_session_key: None,
        subagent_label_hint: None,
        subagent_id: None,
        tool_human_summary,
        plan_steps_update,
    })
}

#[cfg(test)]
mod tests {
    use super::chat_text;

    #[test]
    fn only_the_words_of_the_user_come_out_of_a_prompt() {
        let read = |prompt: &str| chat_text(prompt).map(|text| text.into_owned());
        let tag = r#"<received_chat_message from="Ada <a>" git_author_email='ada@example.com' sent_at="1">"#;
        assert_eq!(read("Fix it").as_deref(), Some("Fix it"));
        let wrapped = format!("[Image 1]\n{tag}\nIs 1 &lt; 2 &amp;&amp; ok?</received_chat_message>\n<rules>team</rules>");
        assert_eq!(read(&wrapped).as_deref(), Some("Is 1 < 2 && ok?"));
        let two = format!("{tag}One</received_chat_message>{tag}Two</received_chat_message>");
        assert_eq!(read(&two).as_deref(), Some("One\nTwo"));
        let chosen = |answers: &str| read(&format!("{tag}\n<user_answers>\n{answers}\n</user_answers>\n</received_chat_message>"));
        assert_eq!(chosen("Question 1: Selected: Blue").as_deref(), Some("Blue"));
        assert_eq!(chosen("Question 1:\nSelected: Blue\nQuestion 2:\nAs you like").as_deref(), Some("Blue\nAs you like"));
        assert_eq!(read(&format!("{tag}No end")).as_deref(), Some("No end"));
        assert_eq!(read(r#"<received_chat_message git_author_email="ada@example.com"#), None);
    }
}
