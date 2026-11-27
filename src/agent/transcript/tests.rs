//! Building the transcript from history and events, and grouping it.

use serde_json::json;

use super::*;

fn id(value: &str) -> ToolCallId {
    ToolCallId(value.into())
}

fn call(call_id: &str) -> KadeAgentMessage {
    KadeAgentMessage::ToolCall {
        id: id(call_id),
        name: "select_query".into(),
        args: json!({ "sql": "SELECT 1" }),
    }
}

fn result(call_id: &str, output: ToolOutput) -> KadeAgentMessage {
    KadeAgentMessage::ToolResult {
        call_id: id(call_id),
        name: "select_query".into(),
        output,
    }
}

#[test]
fn history_becomes_one_item_per_message_with_results_folded_in() {
    let items = from_history(&[
        KadeAgentMessage::User {
            text: "hi".into(),
            context: None,
        },
        KadeAgentMessage::AssistantText {
            text: "Checking.".into(),
        },
        call("a"),
        result("a", ToolOutput::ok("?column?\n1", false)),
        KadeAgentMessage::AssistantText {
            text: "It's 1.".into(),
        },
    ]);

    assert_eq!(items.len(), 4);
    assert_eq!(items[0], ChatItem::User("hi".into()));
    assert!(
        matches!(&items[2], ChatItem::Tool { status: ToolStatus::Done(output), .. }
        if output.content == "?column?\n1")
    );
    assert_eq!(items[3], ChatItem::Assistant("It's 1.".into()));
}

#[test]
fn a_call_without_a_result_shows_as_running() {
    let items = from_history(&[call("a")]);
    assert!(matches!(
        &items[0],
        ChatItem::Tool {
            status: ToolStatus::Running,
            ..
        }
    ));
}

#[test]
fn tool_errors_and_agent_errors_are_kept() {
    let items = from_history(&[
        call("a"),
        result("a", ToolOutput::error("syntax error")),
        KadeAgentMessage::Error {
            notice: AgentNotice::soft("Cancelled."),
        },
    ]);

    assert!(
        matches!(&items[0], ChatItem::Tool { status: ToolStatus::Done(output), .. }
        if output.is_error)
    );
    assert_eq!(items[1], ChatItem::Notice(AgentNotice::soft("Cancelled.")));
}

#[test]
fn a_result_is_matched_to_its_own_call() {
    let items = from_history(&[
        call("a"),
        call("b"),
        result("b", ToolOutput::ok("b's result", false)),
    ]);

    assert!(matches!(
        &items[0],
        ChatItem::Tool {
            status: ToolStatus::Running,
            ..
        }
    ));
    assert!(
        matches!(&items[1], ChatItem::Tool { status: ToolStatus::Done(output), .. }
        if output.content == "b's result")
    );
}

#[test]
fn events_build_the_same_items_as_history() {
    let output = ToolOutput::ok("public.users", false);
    let mut live = vec![ChatItem::User("tables?".into())];
    for event in [
        AgentEvent::AssistantText("Looking.".into()),
        AgentEvent::ToolCallStarted {
            call_id: id("a"),
            name: "select_query".into(),
            args: json!({ "sql": "SELECT 1" }),
        },
        AgentEvent::ToolCallFinished {
            call_id: id("a"),
            output: output.clone(),
        },
        AgentEvent::AssistantText("One table.".into()),
        AgentEvent::TurnFinished,
    ] {
        apply_event(&mut live, event);
    }

    let from_history = from_history(&[
        KadeAgentMessage::User {
            text: "tables?".into(),
            context: None,
        },
        KadeAgentMessage::AssistantText {
            text: "Looking.".into(),
        },
        call("a"),
        result("a", output),
        KadeAgentMessage::AssistantText {
            text: "One table.".into(),
        },
    ]);
    assert_eq!(live, from_history);
}

#[test]
fn approval_marks_the_call_as_waiting() {
    let mut items = Vec::new();
    apply_event(
        &mut items,
        AgentEvent::ApprovalRequired {
            call_id: id("a"),
            name: "select_query".into(),
            args: json!({}),
        },
    );
    assert!(matches!(
        &items[0],
        ChatItem::Tool {
            status: ToolStatus::AwaitingApproval,
            ..
        }
    ));

    // Approving runs it: the same item goes back to running.
    apply_event(
        &mut items,
        AgentEvent::ToolCallStarted {
            call_id: id("a"),
            name: "select_query".into(),
            args: json!({}),
        },
    );
    assert_eq!(items.len(), 1);
    assert!(matches!(
        &items[0],
        ChatItem::Tool {
            status: ToolStatus::Running,
            ..
        }
    ));
}

#[test]
fn a_failure_is_appended_as_an_error() {
    let mut items = Vec::new();
    apply_event(&mut items, AgentEvent::Failed(AgentNotice::alert("boom")));
    assert_eq!(items, vec![ChatItem::Notice(AgentNotice::alert("boom"))]);
}

#[test]
fn a_result_for_an_unknown_call_is_ignored() {
    let mut items = vec![ChatItem::User("hi".into())];
    apply_event(
        &mut items,
        AgentEvent::ToolCallFinished {
            call_id: id("missing"),
            output: ToolOutput::ok("x", false),
        },
    );
    assert_eq!(items, vec![ChatItem::User("hi".into())]);
}

#[test]
fn sql_is_read_from_the_arguments() {
    assert_eq!(sql_of(&json!({ "sql": "SELECT 1" })), Some("SELECT 1"));
    assert_eq!(sql_of(&json!({ "table": "users" })), None);
    assert_eq!(sql_of(&json!({ "sql": 1 })), None);
}

fn tool(call_id: &str, name: &str, status: ToolStatus) -> ChatItem {
    ChatItem::Tool {
        call_id: id(call_id),
        name: name.into(),
        args: json!({}),
        status,
    }
}

fn done(content: &str) -> ToolStatus {
    ToolStatus::Done(ToolOutput::ok(content, false))
}

fn failed() -> ToolStatus {
    ToolStatus::Done(ToolOutput::error("bad"))
}

#[test]
fn paused_calls_can_be_marked_as_waiting() {
    let mut items = from_history(&[call("a")]);
    mark_awaiting_approval(&mut items, &id("a"));
    assert!(matches!(
        &items[0],
        ChatItem::Tool {
            status: ToolStatus::AwaitingApproval,
            ..
        }
    ));
}

#[test]
fn a_turns_tool_calls_become_one_run_above_the_answer() {
    let items = vec![
        ChatItem::User("q".into()),
        ChatItem::Assistant("Let me look.".into()),
        tool("a", "read_schema", done("public.users")),
        tool("b", "select_query", failed()),
        tool("c", "select_query", done("1")),
        ChatItem::Assistant("The answer.".into()),
    ];

    let blocks = blocks(&items);

    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0], Block::User("q".into()));
    let Block::Run(run) = &blocks[1] else {
        panic!("expected a run, got {:?}", blocks[1]);
    };
    assert_eq!(run.key, "a");
    assert_eq!(run.steps, 3);
    assert_eq!(run.recovered, 1);
    assert_eq!(run.items.len(), 4);
    assert!(run.latest);
    assert_eq!(blocks[2], Block::Assistant("The answer.".into()));
}

#[test]
fn a_failure_with_no_later_success_is_not_recovered() {
    let items = vec![
        ChatItem::User("q".into()),
        tool("a", "select_query", failed()),
        tool("b", "read_schema", done("x")),
        ChatItem::Assistant("Sorry.".into()),
    ];
    let Block::Run(run) = &blocks(&items)[1] else {
        panic!("expected a run");
    };
    assert_eq!(run.recovered, 0);
}

#[test]
fn a_turn_without_tools_has_no_run() {
    let items = vec![
        ChatItem::User("hi".into()),
        ChatItem::Assistant("Hello.".into()),
    ];
    assert_eq!(
        blocks(&items),
        vec![Block::User("hi".into()), Block::Assistant("Hello.".into())]
    );
}

#[test]
fn notices_come_after_the_run_and_only_the_last_turn_is_latest() {
    let items = vec![
        ChatItem::User("one".into()),
        tool("a", "read_schema", done("x")),
        ChatItem::Assistant("First.".into()),
        ChatItem::User("two".into()),
        tool("b", "select_query", ToolStatus::Running),
        ChatItem::Notice(AgentNotice::soft("Cancelled.")),
    ];

    let blocks = blocks(&items);

    assert!(matches!(&blocks[1], Block::Run(run) if !run.latest));
    assert!(matches!(&blocks[4], Block::Run(run) if run.latest && run.key == "b"));
    assert_eq!(
        blocks.last(),
        Some(&Block::Notice(AgentNotice::soft("Cancelled.")))
    );
}

#[test]
fn a_notice_without_a_user_message_still_shows() {
    let items = vec![ChatItem::Notice(AgentNotice::alert("Project gone."))];
    assert_eq!(
        blocks(&items),
        vec![Block::Notice(AgentNotice::alert("Project gone."))]
    );
}

#[test]
fn the_run_key_survives_a_rebuild_from_history() {
    let messages = [
        KadeAgentMessage::User {
            text: "q".into(),
            context: None,
        },
        call("a"),
        result("a", ToolOutput::ok("1", false)),
        KadeAgentMessage::AssistantText {
            text: "Done.".into(),
        },
    ];
    let first = blocks(&from_history(&messages));
    let second = blocks(&from_history(&messages));
    assert!(matches!(&first[1], Block::Run(run) if run.key == "a"));
    assert_eq!(first, second);
}

#[test]
fn turn_state_follows_the_latest_turn() {
    let mut items = vec![ChatItem::User("q".into())];
    assert_eq!(
        turn_state(&items, true),
        TurnState::Running {
            action: "Thinking…".into()
        }
    );

    items.push(tool("a", "select_query", ToolStatus::Running));
    assert_eq!(
        turn_state(&items, true),
        TurnState::Running {
            action: "Running select_query…".into()
        }
    );

    items.push(ChatItem::Notice(AgentNotice::alert("Overloaded.")));
    assert_eq!(turn_state(&items, false), TurnState::Failed);

    // A new turn starts clean, and soft notices aren't failures.
    items.push(ChatItem::User("again".into()));
    items.push(ChatItem::Notice(AgentNotice::soft("Cancelled.")));
    assert_eq!(turn_state(&items, false), TurnState::Idle);

    items.push(tool("b", "select_query", ToolStatus::AwaitingApproval));
    assert_eq!(turn_state(&items, false), TurnState::AwaitingApproval);
}

#[test]
fn the_pending_step_shows_while_the_model_is_working() {
    let mut items = vec![ChatItem::User("q".into())];
    assert_eq!(pending_step(&items, false), None);
    assert_eq!(pending_step(&items, true), Some("Thinking…"));

    items.push(tool("a", "read_schema", ToolStatus::Running));
    assert_eq!(pending_step(&items, true), None);

    items[1] = tool("a", "read_schema", done("x"));
    assert_eq!(
        pending_step(&items, true),
        Some("Thinking about the results…")
    );

    items.push(tool("b", "select_query", ToolStatus::AwaitingApproval));
    assert_eq!(pending_step(&items, true), None);

    // A new turn starts over.
    items.push(ChatItem::User("again".into()));
    assert_eq!(pending_step(&items, true), Some("Thinking…"));
}

#[test]
fn diagram_context_shows_after_its_message_and_outside_the_run() {
    let context = SelectionContext {
        tables: vec!["public.orders".into()],
        text: "slice".into(),
    };
    let items = from_history(&[
        KadeAgentMessage::User {
            text: "q".into(),
            context: Some(context.clone()),
        },
        call("a"),
        result("a", ToolOutput::ok("1", false)),
        KadeAgentMessage::AssistantText {
            text: "answer".into(),
        },
    ]);
    assert_eq!(items[1], ChatItem::Context(context.clone()));
    let blocks = blocks(&items);
    assert_eq!(blocks[0], Block::User("q".into()));
    assert_eq!(blocks[1], Block::Context(context));
    let Block::Run(run) = &blocks[2] else {
        panic!("expected the run third, got {blocks:?}");
    };
    assert!(run
        .items
        .iter()
        .all(|item| !matches!(item, ChatItem::Context(_))));
    assert_eq!(blocks[3], Block::Assistant("answer".into()));
}

#[test]
fn a_proposed_note_targets_its_column_when_given() {
    assert_eq!(
        proposed_note(&json!({ "table": "orders", "column": "total", "text": "cents" })),
        Some(("orders.total".to_string(), "cents".to_string()))
    );
    assert_eq!(
        proposed_note(&json!({ "table": "orders", "column": "  ", "text": "x" })),
        Some(("orders".to_string(), "x".to_string()))
    );
    assert_eq!(proposed_note(&json!({ "table": "orders" })), None);
    assert_eq!(proposed_note(&json!({ "text": "x" })), None);
}

#[test]
fn diagrams_are_collected_from_finished_show_in_diagram_calls() {
    let tables = crate::db::schema::test_support::shop();
    let shown = ToolOutput::ok("shown", false).with_ui(UiAction::ShowTables {
        tables: tables.clone(),
        caption: "Orders".into(),
    });
    let items = vec![
        tool("a", "show_in_diagram", ToolStatus::Done(shown)),
        tool("b", "select_query", done("rows")),
        tool("c", "show_in_diagram", ToolStatus::Running),
    ];
    assert_eq!(
        diagrams_in(&items),
        [(id("a"), tables, "Orders".to_string())]
    );
}

#[test]
fn the_run_holding_a_call_is_found_by_its_key() {
    let items = vec![
        ChatItem::User("q".into()),
        tool("first", "read_schema", done("ok")),
        tool("second", "select_query", done("ok")),
        ChatItem::Assistant("a".into()),
    ];
    assert_eq!(
        run_key_of(blocks(&items), &id("second")),
        Some("first".to_string())
    );
    assert_eq!(run_key_of(blocks(&items), &id("missing")), None);
}

#[test]
fn an_answer_sent_back_to_fix_its_modules_is_hidden() {
    let items = from_history(&[
        KadeAgentMessage::User {
            text: "show me".into(),
            context: None,
        },
        call("a"),
        result("a", ToolOutput::ok("1", false)),
        KadeAgentMessage::AssistantText {
            text: "draft".into(),
        },
        KadeAgentMessage::UiFeedback {
            text: "fix it".into(),
        },
        KadeAgentMessage::AssistantText {
            text: "fixed".into(),
        },
    ]);

    assert_eq!(items.len(), 3);
    assert!(items[1].is_tool());
    assert_eq!(items[2], ChatItem::Assistant("fixed".into()));
}

#[test]
fn working_modules_are_collected_from_answers() {
    let module = r#"{"v": 1, "layout": [{"type": "text", "text": "hi"}]}"#;
    let items = vec![
        ChatItem::User("```a2ui\n{}\n```".into()),
        ChatItem::Assistant(format!("A\n```a2ui\n{module}\n```\n```a2ui\nbroken\n```\n")),
    ];
    let modules = modules_in(&items);
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].0, format!("{module}\n"));
}

#[test]
fn the_latest_answer_is_the_last_block_before_any_notices() {
    let answer = Block::Assistant("a".into());
    let notice = Block::Notice(AgentNotice::soft("stopped"));
    assert_eq!(
        latest_answer(&[Block::User("q".into()), answer.clone(), notice]),
        Some(1)
    );
    assert_eq!(latest_answer(&[answer, Block::User("q".into())]), None);
    assert_eq!(latest_answer(&[]), None);
}

#[test]
fn only_read_only_previews_are_used() {
    assert_eq!(
        preview_sql_of(&json!({ "sql": "DELETE FROM t", "preview_sql": " SELECT * FROM t " })),
        Some("SELECT * FROM t".into())
    );
    for preview in [
        json!("DELETE FROM t"),
        json!("SELECT 1; SELECT 2"),
        json!(3),
    ] {
        assert_eq!(preview_sql_of(&json!({ "preview_sql": preview })), None);
    }
    assert_eq!(preview_sql_of(&json!({ "sql": "DELETE FROM t" })), None);
}

#[test]
fn previews_are_collected_only_while_awaiting_approval() {
    let call = |status| ChatItem::Tool {
        call_id: id("a"),
        name: "execute_statement".into(),
        args: json!({ "sql": "DELETE FROM t", "preview_sql": "SELECT * FROM t" }),
        status,
    };
    assert_eq!(
        previews_in(&[call(ToolStatus::AwaitingApproval)]),
        [(id("a"), "SELECT * FROM t".to_string())]
    );
    assert!(previews_in(&[call(ToolStatus::Running)]).is_empty());
}

#[test]
fn module_rows_leave_the_transcript_alone() {
    let mut items = vec![ChatItem::User("hi".into())];
    apply_event(
        &mut items,
        AgentEvent::ModuleRows(vec![(
            "SELECT 1".into(),
            crate::db::result::QueryOutput::message("Query returned no rows."),
        )]),
    );
    assert_eq!(items, [ChatItem::User("hi".into())]);
}
