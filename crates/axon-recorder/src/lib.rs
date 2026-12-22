//! Optional provenance from an allowlist of environment variables, independent of Axon's core.
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub struct Recorder {
    pub actor: String,
    pub data: BTreeMap<String, String>,
}

/// Reads only inherited environment values; never searches logs or checks session liveness.
pub fn detect() -> Option<Recorder> {
    detect_with(|key| std::env::var(key).ok())
}

fn detect_with(mut read: impl FnMut(&str) -> Option<String>) -> Option<Recorder> {
    let mut get = |key: &str| read(key).filter(|value| !value.trim().is_empty());
    let explicit = get("AXON_ACTOR");
    let (actor, session) = if let Some(actor) = explicit {
        (actor, get("AXON_SESSION_ID"))
    } else if let Some(session) = get("CODEX_THREAD_ID") {
        ("codex".into(), Some(session))
    } else if get("CODEX_SANDBOX").is_some() {
        ("codex".into(), None)
    } else if get("CLAUDECODE").is_some() || get("CLAUDE_CODE").is_some() {
        // CLAUDE_CODE_SESSION_ID is not in Claude Code's published environment variable list.
        // It matched the session ID in the Bash tool environment of Claude Code 2.1.274
        // (checked 2026-09-18), so it is read only alongside the markers above.
        ("claude-code".into(), get("CLAUDE_CODE_SESSION_ID"))
    } else if get("ANTIGRAVITY_AGENT").is_some() {
        // Observed in top-level and subagent tool environments of agy 1.6.2 (checked 2026-12-22):
        // ANTIGRAVITY_AGENT, ANTIGRAVITY_ROOT_CONVERSATION_ID and ANTIGRAVITY_CONVERSATION_ID.
        // Prefer the root conversation ID so subagent work stays tied to the top-level session.
        (
            "antigravity".into(),
            get("ANTIGRAVITY_ROOT_CONVERSATION_ID").or_else(|| get("ANTIGRAVITY_CONVERSATION_ID")),
        )
    } else if let Some(actor) = get("AI_AGENT") {
        (actor, None)
    } else {
        (get("USER")?, None)
    };
    let mut data = BTreeMap::new();
    if let Some(session) = session {
        data.insert("session_id".into(), session);
    }
    Some(Recorder { actor, data })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn detect(values: &[(&str, &str)]) -> Option<Recorder> {
        detect_with(|key| {
            values
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).into())
        })
    }

    #[test]
    fn absent_and_empty_information_is_optional() {
        assert_eq!(detect(&[]), None);
        assert_eq!(detect(&[("AXON_ACTOR", " "), ("USER", "")]), None);
        let r = detect(&[("CODEX_SANDBOX", "seatbelt")]).unwrap();
        assert_eq!(r.actor, "codex");
        assert!(r.data.is_empty());
    }

    #[test]
    fn automatic_session_and_precedence() {
        let r = detect(&[
            ("CODEX_THREAD_ID", "thread"),
            ("CLAUDECODE", "1"),
            ("USER", "human"),
        ])
        .unwrap();
        assert_eq!(r.actor, "codex");
        assert_eq!(r.data["session_id"], "thread");
        let r = detect(&[("AXON_ACTOR", "human"), ("CODEX_THREAD_ID", "thread")]).unwrap();
        assert_eq!(r.actor, "human");
        assert!(r.data.is_empty());
        let r = detect(&[("AXON_ACTOR", "custom"), ("AXON_SESSION_ID", "session")]).unwrap();
        assert_eq!(r.data["session_id"], "session");
    }

    #[test]
    fn claude_code_session_needs_claude_code_detection() {
        for key in ["CLAUDECODE", "CLAUDE_CODE"] {
            let r = detect(&[(key, "1"), ("CLAUDE_CODE_SESSION_ID", "session")]).unwrap();
            assert_eq!(r.actor, "claude-code");
            assert_eq!(r.data["session_id"], "session");
        }
        let r = detect(&[("CLAUDECODE", "1"), ("CLAUDE_CODE_SESSION_ID", " ")]).unwrap();
        assert_eq!(r.actor, "claude-code");
        assert!(r.data.is_empty());
        let r = detect(&[("CLAUDE_CODE_SESSION_ID", "session"), ("USER", "human")]).unwrap();
        assert_eq!(r.actor, "human");
        assert!(r.data.is_empty());
        for (key, value, actor, session) in [
            ("AXON_ACTOR", "human", "human", None),
            ("CODEX_THREAD_ID", "thread", "codex", Some("thread")),
        ] {
            let r = detect(&[
                (key, value),
                ("CLAUDECODE", "1"),
                ("CLAUDE_CODE_SESSION_ID", "session"),
            ])
            .unwrap();
            assert_eq!(r.actor, actor);
            assert_eq!(r.data.get("session_id").map(String::as_str), session);
        }
    }

    #[test]
    fn antigravity_session_prefers_root_conversation_and_falls_back() {
        let r = detect(&[
            ("ANTIGRAVITY_AGENT", "1"),
            ("ANTIGRAVITY_ROOT_CONVERSATION_ID", "root-conv"),
            ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
        ])
        .unwrap();
        assert_eq!(r.actor, "antigravity");
        assert_eq!(r.data["session_id"], "root-conv");

        for values in [
            vec![
                ("ANTIGRAVITY_AGENT", "1"),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ],
            vec![
                ("ANTIGRAVITY_AGENT", "1"),
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", ""),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ],
            vec![
                ("ANTIGRAVITY_AGENT", "1"),
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", " \t"),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ],
        ] {
            let r = detect(&values).unwrap();
            assert_eq!(r.actor, "antigravity");
            assert_eq!(r.data["session_id"], "subagent-conv");
        }

        for values in [
            vec![("ANTIGRAVITY_AGENT", "1")],
            vec![
                ("ANTIGRAVITY_AGENT", "1"),
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", " "),
                ("ANTIGRAVITY_CONVERSATION_ID", "\t"),
            ],
        ] {
            let r = detect(&values).unwrap();
            assert_eq!(r.actor, "antigravity");
            assert!(r.data.is_empty());
        }
    }

    #[test]
    fn antigravity_requires_marker_and_follows_precedence() {
        let marker_cases = [
            vec![
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", "root-conv"),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ],
            vec![
                ("ANTIGRAVITY_AGENT", ""),
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", "root-conv"),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ],
            vec![
                ("ANTIGRAVITY_AGENT", " \t"),
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", "root-conv"),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ],
        ];
        for base in &marker_cases {
            assert_eq!(detect(base), None);
            for (key, value) in [("AI_AGENT", "other"), ("USER", "human")] {
                let mut values = base.clone();
                values.push((key, value));
                let r = detect(&values).unwrap();
                assert_eq!(r.actor, value);
                assert!(r.data.is_empty());
            }
        }

        for (key, value, actor, session) in [
            ("AXON_ACTOR", "human", "human", None),
            ("CODEX_THREAD_ID", "thread", "codex", Some("thread")),
            ("CODEX_SANDBOX", "seatbelt", "codex", None),
            ("CLAUDECODE", "1", "claude-code", None),
            ("CLAUDE_CODE", "1", "claude-code", None),
        ] {
            let r = detect(&[
                (key, value),
                ("ANTIGRAVITY_AGENT", "1"),
                ("ANTIGRAVITY_ROOT_CONVERSATION_ID", "root-conv"),
                ("ANTIGRAVITY_CONVERSATION_ID", "subagent-conv"),
            ])
            .unwrap();
            assert_eq!(r.actor, actor);
            assert_eq!(r.data.get("session_id").map(String::as_str), session);
        }

        let r = detect(&[
            ("ANTIGRAVITY_AGENT", "1"),
            ("ANTIGRAVITY_ROOT_CONVERSATION_ID", "root-conv"),
            ("AI_AGENT", "other"),
            ("USER", "human"),
        ])
        .unwrap();
        assert_eq!(r.actor, "antigravity");
        assert_eq!(r.data["session_id"], "root-conv");
    }

    proptest! {
        #[test]
        fn source_precedence_and_metadata(
            sources in prop::collection::vec("[a-z]{1,8}", 8),
            sessions in prop::collection::vec(
                prop_oneof![
                    Just(None),
                    Just(Some(String::new())),
                    Just(Some(" \t".into())),
                    "[a-z]{1,8}".prop_map(Some),
                ],
                4,
            ),
            absent in prop::collection::vec(any::<bool>(), 8),
            unrelated in "[a-z]{1,8}",
        ) {
            const KEYS: [&str; 8] = [
                "AXON_ACTOR", "CODEX_THREAD_ID", "CODEX_SANDBOX", "CLAUDECODE",
                "CLAUDE_CODE", "ANTIGRAVITY_AGENT", "AI_AGENT", "USER",
            ];
            fn nonblank(value: Option<&str>) -> Option<&str> {
                value.filter(|v| !v.trim().is_empty())
            }

            for selected in 0..=KEYS.len() {
                let mut values = Vec::from([
                    ("AXON_SESSION_ID", sessions[0].as_deref()),
                    ("CLAUDE_CODE_SESSION_ID", sessions[1].as_deref()),
                    ("ANTIGRAVITY_ROOT_CONVERSATION_ID", sessions[2].as_deref()),
                    ("ANTIGRAVITY_CONVERSATION_ID", sessions[3].as_deref()),
                    ("SECRET_TOKEN", Some(unrelated.as_str())),
                ]);
                for (index, key) in KEYS.iter().enumerate() {
                    let value = if index < selected {
                        if absent[index] { None } else { Some(" \t") }
                    } else {
                        Some(sources[index].as_str())
                    };
                    values.push((key, value));
                }

                let actual = detect_with(|key| {
                    values.iter().find(|(name, _)| *name == key)
                        .and_then(|(_, value)| value.map(str::to_owned))
                });
                let expected = if selected == KEYS.len() {
                    None
                } else {
                    let actor = match selected {
                        0 | 6 | 7 => sources[selected].clone(),
                        1 | 2 => "codex".into(),
                        3 | 4 => "claude-code".into(),
                        5 => "antigravity".into(),
                        _ => unreachable!(),
                    };
                    let session = match selected {
                        0 => nonblank(sessions[0].as_deref()),
                        1 => Some(sources[1].as_str()),
                        3 | 4 => nonblank(sessions[1].as_deref()),
                        5 => nonblank(sessions[2].as_deref())
                            .or_else(|| nonblank(sessions[3].as_deref())),
                        _ => None,
                    };
                    let data = session.map(|value| BTreeMap::from([("session_id".into(), value.into())]))
                        .unwrap_or_default();
                    Some(Recorder { actor, data })
                };
                prop_assert_eq!(actual, expected);
            }
        }
    }
}
