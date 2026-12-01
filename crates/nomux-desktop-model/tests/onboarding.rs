//! The offer of the agent status, the steps of the setup, the saved "Not now",
//! and the hint on a row.

mod sample;

use nomux_client::{AgentState, SessionState, Sourced, StatusSource};
use nomux_desktop_model::onboarding::{
    AGENT_TOOLS, AgentTool, Choices, Flow, HooksFact, Offer, Onboarding, Subject, ToolFacts,
    ToolStatus, agent_tool,
};
use nomux_desktop_model::sidebar::sidebar_with_unset_tools;
use nomux_desktop_model::{Selection, Tabs};

const CLAUDE: &str = "claude";

fn claude() -> &'static AgentTool {
    agent_tool(CLAUDE).expect("claude is a known tool")
}

fn facts(found: bool, extension_installed: bool, hooks: Option<HooksFact>) -> ToolFacts {
    ToolFacts {
        found,
        extension_installed,
        hooks,
    }
}

fn onboarding_with(facts: ToolFacts) -> Onboarding {
    let mut onboarding = Onboarding::default();
    onboarding.set_facts(claude(), facts);
    onboarding
}

#[test]
fn the_offer_needs_a_found_tool_that_is_not_set_up() {
    let missing = facts(true, false, None);
    let hooks_missing = facts(true, true, Some(HooksFact::Missing));
    let hooks_different = facts(true, true, Some(HooksFact::Different));
    let set_up = facts(true, true, Some(HooksFact::Installed));
    let not_found = facts(false, false, None);

    assert_eq!(
        onboarding_with(missing).offer(),
        Some(Offer::Agent(claude()))
    );
    assert_eq!(
        onboarding_with(hooks_missing).offer(),
        Some(Offer::Agent(claude()))
    );
    assert_eq!(
        onboarding_with(hooks_different).offer(),
        Some(Offer::Agent(claude()))
    );
    assert_eq!(onboarding_with(set_up).offer(), None);
    assert_eq!(onboarding_with(not_found).offer(), None);
    assert_eq!(Onboarding::default().offer(), None);
}

#[test]
fn not_now_hides_the_offer_and_the_choice_survives_a_restart() {
    let mut onboarding = onboarding_with(facts(true, false, None));
    let saved = onboarding.not_now(claude()).expect("a new choice");
    assert_eq!(onboarding.offer(), None);
    assert_eq!(onboarding.not_now(claude()), None, "saved only once");

    let mut restarted = Onboarding::new(Choices::from_text(&saved));
    restarted.set_facts(claude(), facts(true, false, None));
    assert_eq!(restarted.offer(), None);
}

#[test]
fn a_saved_choice_keeps_each_line_and_drops_the_empty_ones() {
    let choices = Choices::from_text("claude\ngit:/home/user/acme\n\n");
    assert_eq!(choices.to_text(), "claude\ngit:/home/user/acme\n");
}

#[test]
fn the_status_for_the_settings_window_follows_the_facts_and_not_now() {
    assert_eq!(Onboarding::default().status(claude()), ToolStatus::Unknown);
    let mut onboarding = onboarding_with(facts(true, false, None));
    assert_eq!(onboarding.status(claude()), ToolStatus::NotSetUp);

    onboarding.not_now(claude());
    assert_eq!(onboarding.status(claude()), ToolStatus::NotNow);
    assert_eq!(onboarding.offer(), None);

    let saved = onboarding.undo_not_now(claude()).expect("a saved choice");
    assert_eq!(saved, "");
    assert_eq!(onboarding.status(claude()), ToolStatus::NotSetUp);
    assert_eq!(
        onboarding.offer(),
        Some(Offer::Agent(claude())),
        "the offer comes back"
    );
    assert_eq!(onboarding.undo_not_now(claude()), None);

    onboarding.not_now(claude());
    onboarding.set_facts(claude(), facts(true, true, Some(HooksFact::Installed)));
    assert_eq!(onboarding.status(claude()), ToolStatus::SetUp);
}

#[test]
fn not_now_keeps_the_hint_on_the_rows() {
    let mut onboarding = onboarding_with(facts(true, false, None));
    onboarding.not_now(claude());
    assert_eq!(onboarding.unset_programs(), [CLAUDE]);
}

#[test]
fn a_set_up_tool_has_no_hint_and_an_unknown_one_neither() {
    let set_up = onboarding_with(facts(true, true, Some(HooksFact::Installed)));
    assert!(set_up.unset_programs().is_empty());
    assert!(Onboarding::default().unset_programs().is_empty());
}

#[test]
fn the_setup_goes_from_the_introduction_to_apply_and_nothing_skips_a_step() {
    let mut onboarding = onboarding_with(facts(true, false, None));
    assert_eq!(onboarding.apply(), None, "nothing to apply");
    assert_eq!(onboarding.confirm(), None, "nothing to confirm");

    onboarding.open(CLAUDE);
    assert_eq!(onboarding.flow(), &Flow::Intro(Subject::Agent(claude())));
    assert_eq!(onboarding.offer(), None, "no offer while a setup runs");
    assert_eq!(onboarding.apply(), None, "the introduction has no change");

    assert_eq!(onboarding.confirm(), Some(Subject::Agent(claude())));
    assert_eq!(onboarding.flow(), &Flow::Working(Subject::Agent(claude())));
    assert_eq!(onboarding.apply(), None, "no change is planned yet");

    onboarding.review("settings.json".to_owned(), "+hook".to_owned());
    assert!(matches!(onboarding.flow(), Flow::Review(_)));
    assert_eq!(onboarding.apply(), Some(Subject::Agent(claude())));
    assert_eq!(onboarding.flow(), &Flow::Working(Subject::Agent(claude())));

    onboarding.finish();
    assert_eq!(onboarding.flow(), &Flow::Idle);
}

#[test]
fn cancel_closes_a_step_and_keeps_the_offer() {
    let mut onboarding = onboarding_with(facts(true, false, None));
    onboarding.open(CLAUDE);
    onboarding.cancel();
    assert_eq!(onboarding.flow(), &Flow::Idle);
    assert_eq!(onboarding.offer(), Some(Offer::Agent(claude())));
}

#[test]
fn a_step_that_runs_cannot_be_cancelled_and_a_failure_can_be_closed() {
    let mut onboarding = onboarding_with(facts(true, false, None));
    onboarding.open(CLAUDE);
    onboarding.confirm();
    onboarding.cancel();
    assert_eq!(onboarding.flow(), &Flow::Working(Subject::Agent(claude())));

    onboarding.fail("no".to_owned());
    assert!(matches!(onboarding.flow(), Flow::Failed { .. }));
    onboarding.cancel();
    assert_eq!(onboarding.flow(), &Flow::Idle);
}

#[test]
fn a_set_up_tool_opens_no_introduction() {
    let mut onboarding = onboarding_with(facts(true, true, Some(HooksFact::Installed)));
    onboarding.open(CLAUDE);
    onboarding.open("not-a-tool");
    assert_eq!(onboarding.flow(), &Flow::Idle);
}

#[test]
fn a_tool_is_one_entry_of_the_list() {
    assert!(AGENT_TOOLS.iter().any(|tool| tool.program == CLAUDE));
    assert!(agent_tool("not-a-tool").is_none());
}

#[test]
fn a_session_that_runs_claude_without_a_status_report_gets_the_hint() {
    let directory = "/home/user/acme-web";
    let host = sample::host(
        vec![
            sample::session(
                "claude",
                directory,
                "/usr/local/bin/claude",
                SessionState::Running,
            ),
            sample::session("shell", directory, "bash", SessionState::Running),
            sample::session("adapter", directory, "claude", SessionState::Running),
            sample::session("guessed", directory, "zsh", SessionState::Running),
        ],
        vec![sample::run("adapter", AgentState::Working), {
            let mut run = sample::run("guessed", AgentState::Idle);
            run.status = sample::status(AgentState::Idle, true, StatusSource::ForegroundProgram);
            run.status.tool = Some(Sourced {
                value: CLAUDE.to_owned(),
                source: StatusSource::None,
            });
            run
        }],
    );
    let mut selection = Selection::default();
    selection.reconcile(&host);
    let hint = |unset: &[&str]| -> Vec<(String, Option<&str>)> {
        sidebar_with_unset_tools(&host, &selection, &Tabs::default(), 0, None, unset)
            .expect("a selected Project")
            .rows
            .into_iter()
            .map(|row| (row.session_id, row.status_off))
            .collect()
    };

    let hints = hint(&[CLAUDE]);
    let of = |id: &str| hints.iter().find(|(row, _)| row == id).expect("a row").1;
    assert_eq!(of("claude"), Some(CLAUDE), "the program of the session");
    assert_eq!(
        of("guessed"),
        Some(CLAUDE),
        "the tool that the daemon guessed"
    );
    assert_eq!(of("shell"), None);
    assert_eq!(of("adapter"), None, "an adapter reports its status");
    assert!(hint(&[]).iter().all(|(_, status_off)| status_off.is_none()));
}
