//! Agent runs: their shared state, the controls the panel calls, approvals and finishing.

use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::ai::{self, ChatMessage, ChatPart};
use crate::automation::flows::FlowStep;
use crate::automation::policy::{self, Risk, Verdict};
use crate::automation::{audit, clip, now_ms};
use crate::settings::sleep_site_key;
use crate::{settings, system, tabs};

use super::attach::{self, AgentAttachment};
use super::{run_loop, store};

pub const MAX_RUNS: usize = 100;
/// Older runs drop their thumbnails so each `agent-changed` event stays small.
const THUMB_RUNS: usize = 3;
/// Runs sent with all their steps. Older finished runs send none; `agent_run` loads them.
const FULL_RUNS: usize = 12;
const MAX_STEPS_KEPT: usize = 400;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentStep {
    /// `think`, `action`, `tool`, `approved`, `blocked`, `error`, `user` or `answer`.
    pub kind: String,
    pub text: String,
    pub detail: String,
    pub thumb: Option<String>,
    pub at: u64,
    /// Pointer, as fractions of the viewport, for the live marker.
    pub px: Option<f64>,
    pub py: Option<f64>,
    pub px2: Option<f64>,
    pub py2: Option<f64>,
    /// Model messages that existed before this user message, so an edit can rewind to it.
    /// Missing on older runs; those are found in the transcript instead.
    pub transcript_at: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentApproval {
    pub id: u32,
    /// `confirm` asks allow or deny. `question` asks for a typed answer.
    pub kind: String,
    pub prompt: String,
    /// What a `confirm` could do: `open`, `send`, `destructive`, `payment`, `upload`, `script`,
    /// `desktop` or `budget`. Blank for questions.
    pub risk: String,
}

/// A dialog, download or new tab the panel shows while a run is active.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentNotice {
    pub kind: String,
    pub text: String,
    pub detail: String,
    pub tab_id: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanItem {
    pub text: String,
    /// `pending`, `active`, `done` or `skipped`.
    pub status: String,
}

fn default_page_navigation() -> bool {
    true
}

/// What a run may reach. Tools outside it are not offered to the model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentAccess {
    /// `site` keeps the run on one site. `browser` lets it go anywhere automation may.
    pub sites: String,
    /// The site a `site` run is held to. Filled in from the first web page it works on.
    pub site: String,
    /// Load another website or a search in the current tab. Off, the run stays on the
    /// current domain and can only change pages by clicking.
    #[serde(default = "default_page_navigation")]
    pub page_navigation: bool,
    /// Open, switch, read and close other tabs.
    pub tabs: bool,
    /// History, bookmarks, downloads, boards and saved flows.
    pub browser_data: bool,
    /// Save files to the Downloads folder and upload local files to pages.
    pub files: bool,
    pub clipboard: bool,
    /// Read and write the agent's notes.
    pub memory: bool,
    /// Start helper agents in background tabs.
    pub helpers: bool,
    /// Run JavaScript in pages, when Settings also allows it.
    pub scripts: bool,
    pub notifications: bool,
    /// Use the mouse and keyboard outside the browser, when Settings also allows it.
    pub desktop: bool,
}

impl Default for AgentAccess {
    fn default() -> Self {
        Self {
            sites: "browser".into(),
            site: String::new(),
            page_navigation: true,
            tabs: true,
            browser_data: true,
            files: true,
            clipboard: true,
            memory: true,
            helpers: true,
            scripts: false,
            notifications: true,
            desktop: false,
        }
    }
}

impl AgentAccess {
    pub fn normalize(mut self) -> Self {
        if self.sites != "site" {
            self.sites = "browser".into();
            self.site.clear();
        }
        self.site = clip(self.site.trim(), 200);
        self
    }

    /// The tighter of two access sets, for a helper started by a run.
    fn within(mut self, parent: &AgentAccess) -> Self {
        if parent.sites == "site" {
            self.sites = "site".into();
            self.site = parent.site.clone();
        }
        self.page_navigation &= parent.page_navigation;
        self.tabs &= parent.tabs;
        self.browser_data &= parent.browser_data;
        self.files &= parent.files;
        self.clipboard &= parent.clipboard;
        self.memory &= parent.memory;
        self.scripts &= parent.scripts;
        self.notifications &= parent.notifications;
        self.helpers = false;
        self.desktop = false;
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentRun {
    pub id: u32,
    /// `agent` for runs started from the panel, `mcp` for actions from an MCP client.
    pub source: String,
    pub tab_id: u32,
    pub window: String,
    pub goal: String,
    /// `running`, `waiting`, `paused`, `done`, `failed` or `stopped`.
    pub status: String,
    pub steps: Vec<AgentStep>,
    /// Steps the run has. `steps` is empty for older runs sent in a list.
    pub step_count: u32,
    pub approval: Option<AgentApproval>,
    pub result: String,
    pub started: u64,
    pub finished: u64,
    pub actions: u32,
    pub max_steps: u32,
    /// `ask`, `auto` or `full`.
    pub autonomy: String,
    /// Model override for this run. Blank uses the agent model from Settings.
    pub model: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// Tokens the run may use before it asks to keep going. Zero has no limit.
    pub budget: u64,
    pub plan: Vec<PlanItem>,
    /// The run that started this one as a helper.
    pub parent: Option<u32>,
    /// Works in a background tab and notifies when it finishes.
    pub background: bool,
    /// Page actions that can be saved as a flow.
    pub flow_steps: u32,
    /// Address of the tab when the run started.
    pub start_url: String,
    pub access: AgentAccess,
    /// A JavaScript dialog waiting on this run's tab.
    pub dialog: Option<AgentNotice>,
    /// The download the last page action started.
    pub download: Option<AgentNotice>,
    /// The tab or window the last page action opened.
    pub opened_tab: Option<AgentNotice>,
    /// Latest desktop screenshot, as a small JPEG data URL.
    pub screen: Option<String>,
    /// Risk kinds the user already allowed for the rest of this run (for example `send`).
    pub allowed_risks: Vec<String>,
    /// Sources the run cited while researching (URLs).
    pub sources: Vec<String>,
}

impl AgentRun {
    pub fn active(&self) -> bool {
        matches!(self.status.as_str(), "running" | "waiting" | "paused")
    }
}

/// How a run starts, from the panel or a flow. Blank fields use the settings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StartOptions {
    pub autonomy: String,
    pub model: String,
    pub background: bool,
    /// Other tabs whose text the agent reads before it starts.
    pub context_tabs: Vec<u32>,
    pub budget: u64,
    /// Guidance for the model that the panel doesn't show as part of the goal.
    pub instructions: String,
    /// Blank uses the default access.
    pub access: Option<AgentAccess>,
    /// Images and text files included with the opening message.
    pub attachments: Vec<AgentAttachment>,
    #[serde(skip)]
    pub parent: Option<u32>,
}

pub(super) enum Answer {
    Allow(bool),
    Reply(String),
}

pub(super) struct RunState {
    pub run: AgentRun,
    pub stop: bool,
    /// The next MCP `session` call fails once, then a later call may start a new session.
    /// `stop` itself stays set so an action already in flight still refuses to touch the page.
    pub reject_next: bool,
    pub paused: bool,
    pub answer: Option<(u32, Answer)>,
    pub pending_risk: Option<Risk>,
    pub notes: Vec<String>,
    /// Attachments waiting to go out with the next user note (images/text files).
    pub pending_user_parts: Vec<ChatPart>,
    /// Attachments for the opening task message.
    pub opening_parts: Vec<ChatPart>,
    /// Last activity, for ending idle MCP sessions.
    pub touched: u64,
    /// The model conversation, kept so a finished run can take a follow-up.
    pub transcript: Vec<ChatMessage>,
    pub flow_steps: Vec<FlowStep>,
    /// Tabs this run opened, which it may close.
    pub opened: Vec<u32>,
    pub context_tabs: Vec<u32>,
    pub instructions: String,
    /// The follow-up that restarted a finished run.
    pub follow_up: Option<String>,
    /// The run's thread is still going, perhaps winding down after a stop.
    pub working: bool,
    /// The user already allowed desktop control for this run.
    pub desktop_ok: bool,
    /// Screen pixels per pixel of the last desktop screenshot.
    pub screen_scale: f64,
    /// Registrable domain this tab must stay on while page navigation is off.
    pub nav_domain: String,
    /// The tab was taken to another website while page navigation is off.
    pub page_left: bool,
    /// An edit waiting for the run thread to rewind the live transcript and start again.
    rewind: Option<Edit>,
    /// Bumps when an edit restarts the run, so the old thread cannot finish over it.
    pub(super) epoch: u64,
}

/// A submitted edit: replace this user message and drop everything after it.
#[derive(Debug, Clone)]
struct Edit {
    /// `None` edits the opening task when it is not stored as its own step.
    index: Option<usize>,
    text: String,
}

impl RunState {
    fn new(run: AgentRun) -> Self {
        Self {
            run,
            stop: false,
            reject_next: false,
            paused: false,
            answer: None,
            pending_risk: None,
            notes: Vec::new(),
            pending_user_parts: Vec::new(),
            opening_parts: Vec::new(),
            touched: now_ms(),
            transcript: Vec::new(),
            flow_steps: Vec::new(),
            opened: Vec::new(),
            context_tabs: Vec::new(),
            instructions: String::new(),
            follow_up: None,
            working: false,
            desktop_ok: false,
            screen_scale: 1.0,
            nav_domain: String::new(),
            page_left: false,
            rewind: None,
            epoch: 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Agents {
    pub runs: Vec<RunState>,
    pub next_run: u32,
    pub next_approval: u32,
}

impl Agents {
    pub fn get(&mut self, id: u32) -> Option<&mut RunState> {
        self.runs.iter_mut().find(|state| state.run.id == id)
    }
}

fn shared() -> &'static (Mutex<Agents>, Condvar) {
    static AGENTS: OnceLock<(Mutex<Agents>, Condvar)> = OnceLock::new();
    AGENTS.get_or_init(|| (Mutex::new(Agents::default()), Condvar::new()))
}

pub(super) fn lock() -> MutexGuard<'static, Agents> {
    shared().0.lock().expect("agents lock")
}

pub(super) fn with_run<T>(id: u32, change: impl FnOnce(&mut RunState) -> T) -> Option<T> {
    let mut agents = lock();
    agents.get(id).map(change)
}

pub(super) fn wake() {
    shared().1.notify_all();
}

/// Loads saved runs. Runs that were working when the browser closed count as stopped.
pub fn init(app: &AppHandle) {
    let saved = store::load(app);
    let mut agents = lock();
    for item in saved {
        if agents.runs.iter().any(|state| state.run.id == item.run.id) {
            continue;
        }
        let mut run = item.run;
        if run.active() || run.finished == 0 {
            run.status = "stopped".into();
            run.finished = run.finished.max(run.started);
            run.approval = None;
            if run.result.is_empty() {
                run.result = "The browser closed during this run.".into();
            }
        }
        agents.next_run = agents.next_run.max(run.id);
        let mut state = RunState::new(run);
        state.transcript = item.transcript;
        state.flow_steps = item.flow_steps;
        agents.runs.push(state);
    }
    agents.runs.sort_by_key(|state| state.run.id);
}

fn listed(state: &RunState, full: bool) -> AgentRun {
    let mut run = if full || state.run.active() {
        state.run.clone()
    } else {
        AgentRun {
            steps: Vec::new(),
            ..state.run.clone()
        }
    };
    run.step_count = state.run.steps.len() as u32;
    run.flow_steps = state.flow_steps.len() as u32;
    run
}

/// Every run, newest first. Older finished runs come without their steps.
pub fn runs() -> Vec<AgentRun> {
    let agents = lock();
    let count = agents.runs.len();
    agents
        .runs
        .iter()
        .enumerate()
        .rev()
        .map(|(index, state)| listed(state, index + FULL_RUNS >= count))
        .collect()
}

/// One run with all its steps.
pub fn run_detail(id: u32) -> Option<AgentRun> {
    lock()
        .runs
        .iter()
        .find(|state| state.run.id == id)
        .map(|state| listed(state, true))
}

pub(super) fn emit(app: &AppHandle) {
    let _ = app.emit("agent-changed", runs());
}

/// The model's reply as it is written. Empty text clears it.
pub(super) fn emit_delta(app: &AppHandle, id: u32, text: &str, thinking: &str) {
    let limit = output_chars(&settings::get(app));
    let _ = app.emit(
        "agent-delta",
        json!({ "runId": id, "text": clip(text, limit), "thinking": clip(thinking, limit) }),
    );
}

/// Writes runs to `agent-runs.json` on another thread.
pub(super) fn save(app: &AppHandle) {
    let snapshot = {
        let agents = lock();
        store::snapshot(&agents.runs)
    };
    store::save(app, snapshot);
}

/// The run that is driving `tab`, if any.
pub fn run_for_tab(tab: u32) -> Option<u32> {
    lock()
        .runs
        .iter()
        .find(|state| state.run.tab_id == tab && state.run.active())
        .map(|state| state.run.id)
}

fn check_ready(app: &AppHandle, current: &settings::BrowserSettings) -> Result<(), String> {
    if !current.automation.enabled {
        return Err("Automation is turned off in Settings.".into());
    }
    if !ai::available(app, current) {
        return Err("Set up an AI provider in Settings, under AI, to use the agent.".into());
    }
    Ok(())
}

pub fn start_with(
    app: &AppHandle,
    tab: u32,
    goal: &str,
    options: StartOptions,
) -> Result<u32, String> {
    let prepared = attach::prepare(&options.attachments)?;
    let goal = goal.trim();
    if goal.is_empty() && prepared.parts.is_empty() {
        return Err("Describe what the agent should do.".into());
    }
    let goal = if goal.is_empty() {
        "Look at the attached files."
    } else {
        goal
    };
    let current = settings::get(app);
    check_ready(app, &current)?;
    let info = tabs::tab_info(app, tab).ok_or("That tab is closed.")?;
    if current.ai_blocked(&info.url) {
        return Err(settings::AI_SITE_BLOCKED.into());
    }
    if run_for_tab(tab).is_some() {
        return Err("An agent is already working in this tab.".into());
    }
    let mut autonomy = policy::autonomy(if options.autonomy.trim().is_empty() {
        &current.automation.default_autonomy
    } else {
        &options.autonomy
    });
    let mut model = clip(options.model.trim(), 120);
    let mut access = options.access.clone().unwrap_or_default().normalize();
    if access.sites == "site" && access.site.is_empty() {
        access.site = sleep_site_key(&info.url);
    }
    if let Some(parent) = options.parent
        && let Some((level, parent_model, parent_access)) = with_run(parent, |state| {
            (
                state.run.autonomy.clone(),
                state.run.model.clone(),
                state.run.access.clone(),
            )
        })
    {
        autonomy = policy::lower_autonomy(autonomy, &level);
        if model.is_empty() {
            model = parent_model;
        }
        access = access.within(&parent_access);
    }
    let nav_domain = if access.page_navigation {
        String::new()
    } else {
        crate::paths::site_of(&info.url)
    };
    let context_tabs: Vec<u32> = options
        .context_tabs
        .iter()
        .copied()
        .filter(|id| {
            *id != tab && tabs::tab_info(app, *id).is_some_and(|other| other.window == info.window)
        })
        .take(6)
        .collect();
    let id = {
        let mut agents = lock();
        agents.next_run += 1;
        let id = agents.next_run;
        let mut state = RunState::new(AgentRun {
            id,
            source: "agent".into(),
            tab_id: tab,
            window: info.window.clone(),
            goal: clip(goal, input_chars(&current)),
            status: "running".into(),
            started: now_ms(),
            max_steps: current.automation.max_steps,
            autonomy: autonomy.into(),
            model,
            budget: options.budget,
            parent: options.parent,
            background: options.background,
            start_url: info.url.clone(),
            sources: if info.url.starts_with("http://") || info.url.starts_with("https://") {
                vec![clip(&info.url, 500)]
            } else {
                Vec::new()
            },
            access,
            ..AgentRun::default()
        });
        state.context_tabs = context_tabs;
        state.nav_domain = nav_domain;
        state.instructions = clip(options.instructions.trim(), input_chars(&current));
        state.opening_parts = prepared.parts.clone();
        state.working = true;
        let goal_text = state.run.goal.clone();
        let suffix = attach::step_suffix(&prepared);
        let mut user = step_within(
            "user",
            &if suffix.is_empty() {
                goal_text
            } else {
                format!("{goal_text} {suffix}")
            },
            &prepared.detail,
            input_chars(&current),
        );
        user.thumb = prepared.thumb;
        user.transcript_at = Some(0);
        add_step(&mut state.run, user);
        agents.runs.push(state);
        trim_runs(&mut agents);
        id
    };
    tabs::set_automated(app, tab, true);
    emit(app);
    run_loop::spawn(app, id);
    Ok(id)
}

/// Sends a follow-up to a run. A finished run picks up where it stopped, with its history.
/// `tab` is where to continue when the run's own tab has closed.
pub fn continue_run(
    app: &AppHandle,
    id: u32,
    text: &str,
    tab: Option<u32>,
    attachments: &[AgentAttachment],
) -> Result<(), String> {
    let prepared = attach::prepare(attachments)?;
    let text = text.trim();
    if text.is_empty() && prepared.parts.is_empty() {
        return Ok(());
    }
    let text = if text.is_empty() {
        "Look at the attached files."
    } else {
        text
    };
    let (active, source, own_tab, working) = with_run(id, |state| {
        (
            state.run.active(),
            state.run.source.clone(),
            state.run.tab_id,
            state.working,
        )
    })
    .ok_or("That run was removed.")?;
    if active {
        return reply(app, id, text, attachments);
    }
    if working {
        return Err("The agent is still stopping. Try again in a moment.".into());
    }
    if source != "agent" {
        return Err("MCP sessions can't take follow-ups. Start a new task.".into());
    }
    let current = settings::get(app);
    check_ready(app, &current)?;
    let tab = if tabs::tab_info(app, own_tab).is_some() {
        own_tab
    } else {
        tab.filter(|tab| tabs::tab_info(app, *tab).is_some())
            .ok_or("The run's tab is closed. Open a tab for it to work in.")?
    };
    if run_for_tab(tab).is_some_and(|other| other != id) {
        return Err("An agent is already working in this tab.".into());
    }
    if tabs::tab_info(app, tab).is_some_and(|info| current.ai_blocked(&info.url)) {
        return Err(settings::AI_SITE_BLOCKED.into());
    }
    let suffix = attach::step_suffix(&prepared);
    let restarted = with_run(id, |state| {
        if state.run.active() || state.working {
            return false;
        }
        state.working = true;
        let earlier = std::mem::take(&mut state.run.result);
        let previous_status = state.run.status.clone();
        state.follow_up = Some(if state.transcript.is_empty() && !earlier.is_empty() {
            format!(
                "{text}\n\n(Your earlier answer was: {})",
                clip(&earlier, 3000)
            )
        } else {
            text.to_string()
        });
        state.opening_parts = prepared.parts.clone();
        state.run.status = "running".into();
        state.run.finished = 0;
        state.run.approval = None;
        state.run.tab_id = tab;
        state.run.max_steps = current.automation.max_steps;
        state.stop = false;
        state.paused = false;
        state.answer = None;
        state.notes.clear();
        // The result card unmounts once the run is active again. Keep that text in the chat
        // when no step already shows it, then record the follow-up under it.
        keep_result_visible(
            &mut state.run,
            &earlier,
            previous_status == "failed",
            output_chars(&current),
        );
        let mut user = step_within(
            "user",
            &if suffix.is_empty() {
                text.to_string()
            } else {
                format!("{text} {suffix}")
            },
            &prepared.detail,
            input_chars(&current),
        );
        user.thumb = prepared.thumb.clone();
        user.transcript_at = Some(state.transcript.len() as u32);
        add_step(&mut state.run, user);
        true
    })
    .unwrap_or(false);
    if !restarted {
        return reply(app, id, text, attachments);
    }
    tabs::set_automated(app, tab, true);
    emit(app);
    run_loop::spawn(app, id);
    Ok(())
}

/// The run that shows an MCP client's actions, moved to `tab`. Starts one when none is active.
pub fn session(app: &AppHandle, tab: u32, client: &str) -> Result<u32, String> {
    let existing = {
        let mut agents = lock();
        agents
            .runs
            .iter_mut()
            .find(|state| state.run.source == "mcp" && (state.run.active() || state.reject_next))
            .map(|state| {
                state.touched = now_ms();
                (
                    state.run.id,
                    state.stop || state.reject_next,
                    state.run.tab_id,
                )
            })
    };
    if let Some((id, stopped, current)) = existing {
        if stopped {
            with_run(id, |state| state.reject_next = false);
            finish(app, id, "stopped", "Stopped by the user.");
            return Err("The user stopped this MCP session in the agent panel. Call again to start a new one.".into());
        }
        if current != tab && tab != 0 {
            switch_to(app, id, current, tab);
        }
        return Ok(id);
    }
    let window = tabs::tab_info(app, tab)
        .map(|info| info.window)
        .unwrap_or_else(|| tabs::focused_window(app));
    let id = {
        let mut agents = lock();
        agents.next_run += 1;
        let id = agents.next_run;
        agents.runs.push(RunState::new(AgentRun {
            id,
            source: "mcp".into(),
            tab_id: tab,
            window,
            goal: if client.trim().is_empty() {
                "MCP client".into()
            } else {
                clip(client.trim(), 120)
            },
            status: "running".into(),
            started: now_ms(),
            autonomy: "ask".into(),
            ..AgentRun::default()
        }));
        trim_runs(&mut agents);
        id
    };
    if tab != 0 {
        tabs::set_automated(app, tab, true);
    }
    emit(app);
    Ok(id)
}

/// Waits while the user has taken over an MCP session. Errors once they stop it.
pub fn session_checkpoint(id: u32) -> Result<(), String> {
    checkpoint(id).map_err(|_| "The user stopped this MCP session.".to_string())
}

/// Records one MCP action in the panel.
pub fn session_step(app: &AppHandle, id: u32, ok: bool, text: &str, detail: &str) {
    with_run(id, |state| {
        state.touched = now_ms();
        state.run.actions += 1;
        add_step(
            &mut state.run,
            step(if ok { "action" } else { "error" }, text, detail),
        );
    });
    emit(app);
}

/// Applies a policy verdict to an MCP action, asking the user in the agent panel when needed.
pub fn session_gate(app: &AppHandle, id: u32, verdict: Verdict) -> Result<(), String> {
    if let Verdict::Ask { .. } = &verdict {
        let window = with_run(id, |state| state.run.window.clone()).unwrap_or_default();
        if !window.is_empty() {
            let _ = crate::automation::panel::toggle(app, &window, Some(true));
        }
    }
    gate(app, id, verdict)
}

/// Ends MCP sessions with no calls for `idle_ms`.
pub fn end_idle_sessions(app: &AppHandle, idle_ms: u64) {
    let now = now_ms();
    let idle: Vec<u32> = lock()
        .runs
        .iter()
        .filter(|state| {
            state.run.source == "mcp"
                && state.run.active()
                && state.run.approval.is_none()
                && !state.paused
                && now.saturating_sub(state.touched) > idle_ms
        })
        .map(|state| state.run.id)
        .collect();
    for id in idle {
        finish(app, id, "done", "The MCP client went quiet.");
    }
}

fn trim_runs(agents: &mut Agents) {
    while agents.runs.len() > MAX_RUNS {
        let Some(index) = agents.runs.iter().position(|state| !state.run.active()) else {
            break;
        };
        agents.runs.remove(index);
    }
    let count = agents.runs.len();
    for state in agents
        .runs
        .iter_mut()
        .take(count.saturating_sub(THUMB_RUNS))
    {
        for step in &mut state.run.steps {
            step.thumb = None;
        }
    }
}

fn children(id: u32) -> Vec<u32> {
    lock()
        .runs
        .iter()
        .filter(|state| state.run.parent == Some(id) && state.run.active())
        .map(|state| state.run.id)
        .collect()
}

/// Active helpers this run started.
pub(super) fn active_children(id: u32) -> Vec<(u32, String)> {
    lock()
        .runs
        .iter()
        .filter(|state| state.run.parent == Some(id) && state.run.active())
        .map(|state| (state.run.id, state.run.goal.clone()))
        .collect()
}

pub fn stop(app: &AppHandle, id: u32) {
    let active = with_run(id, |state| {
        if !state.run.active() {
            return false;
        }
        // A stop cancels an edit that has not restarted yet, so the chat is left as it is.
        state.rewind = None;
        state.stop = true;
        state.paused = false;
        if state.run.source == "mcp" {
            state.reject_next = true;
        }
        true
    })
    .unwrap_or(false);
    wake();
    if active {
        finish(app, id, "stopped", "Stopped.");
    }
}

/// Stops every active run in the focused window. Escape uses this so a key aimed at the page
/// wins over a click or keystroke the model already chose.
pub fn stop_focused(app: &AppHandle) -> bool {
    stop_window(app, &tabs::focused_window(app))
}

fn stop_window(app: &AppHandle, window: &str) -> bool {
    let ids: Vec<u32> = lock()
        .runs
        .iter()
        .filter(|state| state.run.window == window && state.run.active())
        .map(|state| state.run.id)
        .collect();
    if ids.is_empty() {
        return false;
    }
    for id in ids {
        stop(app, id);
    }
    true
}

pub fn answer(app: &AppHandle, id: u32, approval: u32, allow: bool) {
    with_run(id, |state| {
        if state
            .run
            .approval
            .as_ref()
            .is_some_and(|item| item.id == approval)
        {
            state.answer = Some((approval, Answer::Allow(allow)));
        }
    });
    wake();
    emit(app);
}

/// Answers the agent's question, or adds an instruction to a running agent.
pub fn reply(
    app: &AppHandle,
    id: u32,
    text: &str,
    attachments: &[AgentAttachment],
) -> Result<(), String> {
    let prepared = attach::prepare(attachments)?;
    let text = text.trim();
    if text.is_empty() && prepared.parts.is_empty() {
        return Ok(());
    }
    let text = if text.is_empty() {
        "Look at the attached files."
    } else {
        text
    };
    let tab = with_run(id, |state| state.run.tab_id).ok_or("That run has finished.")?;
    let current = settings::get(app);
    if tabs::tab_info(app, tab).is_some_and(|info| current.ai_blocked(&info.url)) {
        return Err(settings::AI_SITE_BLOCKED.into());
    }
    let message_limit = input_chars(&current);
    let suffix = attach::step_suffix(&prepared);
    with_run(id, |state| {
        if !state.run.active() {
            return Err("That run has finished.".to_string());
        }
        match &state.run.approval {
            Some(approval) if approval.kind == "question" => {
                state.answer = Some((approval.id, Answer::Reply(text.to_string())));
                state.pending_user_parts.extend(prepared.parts.clone());
            }
            _ => {
                state.notes.push(format!("Message from the user: {text}"));
                state.pending_user_parts.extend(prepared.parts.clone());
            }
        }
        let mut user = step_within(
            "user",
            &if suffix.is_empty() {
                text.to_string()
            } else {
                format!("{text} {suffix}")
            },
            &prepared.detail,
            message_limit,
        );
        user.thumb = prepared.thumb.clone();
        add_step(&mut state.run, user);
        Ok(())
    })
    .ok_or("That run has finished.")??;
    wake();
    emit(app);
    Ok(())
}

/// Replaces a user message and drops the chat after it, then runs again from that point.
/// `step_index` is none when the opening task is shown without its own step.
pub fn edit_message(
    app: &AppHandle,
    id: u32,
    step_index: Option<u32>,
    text: &str,
) -> Result<(), String> {
    let current = settings::get(app);
    check_ready(app, &current)?;
    let text = clip(text.trim(), input_chars(&current));
    if text.is_empty() {
        return Err("Write a message.".into());
    }
    let edit = Edit {
        index: step_index.map(|index| index as usize),
        text,
    };
    for child in children(id) {
        stop(app, child);
    }
    let (deferred, tab) = with_run(id, |state| {
        if state.run.source != "agent" {
            return Err("MCP sessions can't be edited.".to_string());
        }
        let tab = state.run.tab_id;
        if tabs::tab_info(app, tab).is_none() {
            return Err("The run's tab is closed. Open a tab for it to work in.".into());
        }
        if tabs::tab_info(app, tab).is_some_and(|info| current.ai_blocked(&info.url)) {
            return Err(settings::AI_SITE_BLOCKED.into());
        }
        if state.working {
            state.rewind = Some(edit);
            state.stop = true;
            return Ok((true, tab));
        }
        let mut messages = std::mem::take(&mut state.transcript);
        restart_from_edit(state, &mut messages, edit)?;
        state.transcript = messages;
        state.working = true;
        Ok((false, tab))
    })
    .ok_or("That run was removed.")??;
    if deferred {
        wake();
        emit_delta(app, id, "", "");
        emit(app);
        return Ok(());
    }
    tabs::set_automated(app, tab, true);
    emit_delta(app, id, "", "");
    emit(app);
    save(app);
    run_loop::spawn(app, id);
    Ok(())
}

pub(super) enum TurnEnd {
    /// An edit rewound the transcript. Run another turn.
    Resume,
    /// The turn is over. `already_finished` means a stop already closed the run.
    Done { already_finished: bool },
}

/// Stores the transcript and ends the turn, unless an edit is waiting. One lock, so an edit
/// cannot land between "keep going" and "this run is idle".
pub(super) fn end_turn(id: u32, messages: Vec<ChatMessage>) -> TurnEnd {
    with_run(id, |state| {
        let mut messages = messages;
        if let Some(edit) = state.rewind.take()
            && restart_from_edit(state, &mut messages, edit).is_ok()
        {
            state.transcript = messages;
            state.working = true;
            return TurnEnd::Resume;
        }
        state.transcript = messages;
        state.follow_up = None;
        state.working = false;
        TurnEnd::Done {
            already_finished: state.run.finished != 0,
        }
    })
    .unwrap_or(TurnEnd::Done {
        already_finished: true,
    })
}

fn restart_from_edit(state: &mut RunState, messages: &mut Vec<ChatMessage>, edit: Edit) -> Result<(), String> {
    let first = match edit.index {
        None => true,
        Some(index) => {
            let step = state
                .run
                .steps
                .get(index)
                .ok_or("That message is gone.")?;
            if step.kind != "user" {
                return Err("Only your messages can be edited.".into());
            }
            state
                .run
                .steps
                .iter()
                .take(index + 1)
                .filter(|step| step.kind == "user")
                .count()
                == 1
        }
    };
    let ordinal = match edit.index {
        Some(index) => state.run.steps.iter().take(index).filter(|step| step.kind == "user").count(),
        None => 0,
    };
    let removed_actions = match edit.index {
        Some(index) => state.run.steps[index + 1..]
            .iter()
            .filter(|step| step.kind == "action")
            .count(),
        None => state.run.steps.iter().filter(|step| step.kind == "action").count(),
    };
    if let Some(index) = edit.index {
        state.run.steps.truncate(index + 1);
        state.run.steps[index].text = edit.text.clone();
    } else {
        state.run.steps.clear();
        let mut user = step("user", &edit.text, "");
        user.transcript_at = Some(0);
        add_step(&mut state.run, user);
    }
    if edit.index.is_none() {
        state.flow_steps.clear();
    } else if removed_actions > 0 {
        let keep = state.flow_steps.len().saturating_sub(removed_actions);
        state.flow_steps.truncate(keep);
    }
    if first {
        state.run.goal = edit.text.clone();
        state.follow_up = None;
        messages.clear();
    } else {
        cut_transcript(messages, &state.run.steps, ordinal);
        state.follow_up = Some(edit.text);
    }
    state.run.actions = state.run.actions.saturating_sub(removed_actions as u32);
    state.run.result.clear();
    state.run.approval = None;
    state.run.plan.clear();
    state.run.dialog = None;
    state.run.download = None;
    state.run.opened_tab = None;
    state.run.screen = None;
    state.run.finished = 0;
    state.run.status = "running".into();
    state.stop = false;
    state.paused = false;
    state.answer = None;
    state.pending_risk = None;
    state.notes.clear();
    state.pending_user_parts.clear();
    state.opening_parts.clear();
    state.epoch = state.epoch.wrapping_add(1);
    Ok(())
}

/// Drops model messages from this user turn onward. Earlier notes that shared its
/// transcript message are put back, because the edited text is sent on its own.
fn cut_transcript(messages: &mut Vec<ChatMessage>, steps: &[AgentStep], ordinal: usize) {
    let keep = message_keep(steps, messages, ordinal).min(messages.len());
    let stamp = user_stamp(steps, ordinal);
    let prior = stamp
        .map(|stamp| {
            steps
                .iter()
                .filter(|step| step.kind == "user")
                .take(ordinal)
                .filter(|step| step.transcript_at == Some(stamp))
                .map(|step| step.text.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    messages.truncate(keep);
    if prior.is_empty() {
        return;
    }
    messages.push(ChatMessage::User(
        prior
            .into_iter()
            .map(|text| ChatPart::Text(format!("Message from the user: {text}")))
            .collect(),
    ));
}

fn user_stamp(steps: &[AgentStep], ordinal: usize) -> Option<u32> {
    steps
        .iter()
        .filter(|step| step.kind == "user")
        .nth(ordinal)
        .and_then(|step| step.transcript_at)
}

/// How many transcript messages to keep so the `ordinal`th user turn is dropped.
fn message_keep(steps: &[AgentStep], messages: &[ChatMessage], ordinal: usize) -> usize {
    if ordinal == 0 {
        return 0;
    }
    if let Some(at) = user_stamp(steps, ordinal) {
        return at as usize;
    }
    let marks = user_markers(messages);
    marks.get(ordinal).copied().unwrap_or(messages.len())
}

/// Transcript index where each user turn begins, in chat order.
fn user_markers(messages: &[ChatMessage]) -> Vec<usize> {
    let mut marks = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        let ChatMessage::User(parts) = message else {
            continue;
        };
        let mut saw_opening = false;
        for part in parts {
            let ChatPart::Text(text) = part else {
                continue;
            };
            let text = text.trim_start();
            if !saw_opening
                && (text.starts_with("Task:") || text.starts_with("Follow-up from the user:"))
            {
                let summary = text.starts_with("Task:")
                    && text.contains("PROGRESS SO FAR")
                    && !text.contains("Follow-up from the user:");
                if !summary {
                    marks.push(index);
                }
                saw_opening = true;
                continue;
            }
            if text.starts_with("Message from the user:") {
                marks.push(index);
            }
        }
    }
    marks
}

/// Records where a mid-run user note sits in the live transcript, before that note is added.
pub(super) fn stamp_recent_user_steps(id: u32, count: usize, at: u32) {
    if count == 0 {
        return;
    }
    with_run(id, |state| {
        let mut left = count;
        for step in state.run.steps.iter_mut().rev() {
            if step.kind != "user" {
                continue;
            }
            if step.transcript_at.is_some() {
                break;
            }
            step.transcript_at = Some(at);
            left -= 1;
            if left == 0 {
                break;
            }
        }
    });
}

/// Changes how much a run may do without asking. A waiting approval the new level covers is
/// allowed at once.
pub fn set_autonomy(app: &AppHandle, id: u32, level: &str) -> Result<(), String> {
    let level = policy::autonomy(level);
    with_run(id, |state| {
        if state.run.source != "agent" {
            return Err("MCP sessions always ask.".to_string());
        }
        state.run.autonomy = level.into();
        if let (Some(approval), Some(risk)) = (&state.run.approval, state.pending_risk)
            && approval.kind == "confirm"
            && policy::autonomy_allows(level, risk)
        {
            state.answer = Some((approval.id, Answer::Allow(true)));
        }
        Ok(())
    })
    .ok_or("That run was removed.")??;
    wake();
    emit(app);
    Ok(())
}

/// Changes what a run may reach. Holding a run to one site uses the site of its current tab.
pub fn set_access(app: &AppHandle, id: u32, access: AgentAccess) -> Result<(), String> {
    let mut access = access.normalize();
    let tab = with_run(id, |state| state.run.tab_id).ok_or("That run was removed.")?;
    if access.sites == "site" && access.site.is_empty() {
        access.site = tabs::tab_info(app, tab)
            .map(|info| sleep_site_key(&info.url))
            .unwrap_or_default();
    }
    let site = tabs::tab_info(app, tab)
        .map(|info| crate::paths::site_of(&info.url))
        .unwrap_or_default();
    with_run(id, |state| {
        if state.run.source != "agent" {
            return Err("MCP sessions use the MCP server's settings.".to_string());
        }
        let turning_off = state.run.access.page_navigation && !access.page_navigation;
        state.run.access = access;
        if state.run.access.page_navigation {
            state.nav_domain.clear();
            state.page_left = false;
        } else if turning_off || state.nav_domain.is_empty() {
            state.nav_domain = site;
            state.page_left = false;
        }
        Ok(())
    })
    .ok_or("That run was removed.")??;
    emit(app);
    Ok(())
}

/// Replaces the run's plan checklist. Used by the panel when the user edits it.
pub fn update_plan(app: &AppHandle, id: u32, plan: Vec<PlanItem>) -> Result<(), String> {
    let plan: Vec<PlanItem> = plan
        .into_iter()
        .filter_map(|item| {
            let text = clip(item.text.trim(), 200);
            if text.is_empty() {
                return None;
            }
            let status = match item.status.as_str() {
                "active" | "done" | "skipped" => item.status,
                _ => "pending".into(),
            };
            Some(PlanItem { text, status })
        })
        .take(25)
        .collect();
    with_run(id, |state| {
        if !state.run.active() && state.run.finished != 0 {
            return Err("That run has finished.".to_string());
        }
        state.run.plan = plan;
        Ok(())
    })
    .ok_or("That run was removed.")??;
    emit(app);
    Ok(())
}

/// Allows this risk kind for the rest of the run, and approves the waiting prompt when it matches.
pub fn allow_risk(app: &AppHandle, id: u32, risk: &str) -> Result<(), String> {
    let risk = risk.trim().to_ascii_lowercase();
    if risk.is_empty() || risk == "budget" || risk == "payment" || risk == "upload" {
        return Err("That action still needs a one-off yes.".into());
    }
    with_run(id, |state| {
        if state.run.source != "agent" {
            return Err("MCP sessions always ask.".to_string());
        }
        if !state
            .run
            .allowed_risks
            .iter()
            .any(|item| item.eq_ignore_ascii_case(&risk))
        {
            state.run.allowed_risks.push(risk.clone());
        }
        if let Some(approval) = &state.run.approval
            && approval.kind == "confirm"
            && approval.risk.eq_ignore_ascii_case(&risk)
        {
            state.answer = Some((approval.id, Answer::Allow(true)));
        }
        Ok(())
    })
    .ok_or("That run was removed.")??;
    wake();
    emit(app);
    Ok(())
}

/// Steers a run from the execution cockpit: retry, skip, replan, or verify.
pub fn cockpit(app: &AppHandle, id: u32, action: &str) -> Result<(), String> {
    let note = match action.trim() {
        "retry" => {
            "User cockpit: retry the last failed or blocked action. Use a different approach if the same one failed."
        }
        "skip" => {
            "User cockpit: skip the current plan step or last failing action and continue with the rest."
        }
        "replan" => {
            "User cockpit: stop and rewrite the plan from the current page state, then continue carefully."
        }
        "verify" => {
            "User cockpit: verify the last consequential action succeeded (page state, confirmation, or result), then continue or report what is wrong."
        }
        _ => return Err("Unknown cockpit action.".into()),
    };
    let active = with_run(id, |state| state.run.active()).ok_or("That run was removed.")?;
    if active {
        reply(app, id, note, &[])
    } else {
        continue_run(app, id, note, None, &[])
    }
}

/// Records a page URL on the run (start page, navigations, and research reads).
pub(super) fn note_source(app: &AppHandle, id: u32, url: &str) {
    let url = url.trim();
    if url.is_empty() || !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    let clipped = clip(url, 500);
    let changed = with_run(id, |state| {
        if state
            .run
            .sources
            .iter()
            .any(|item| item.eq_ignore_ascii_case(&clipped))
        {
            return false;
        }
        if state.run.sources.len() >= 40 {
            state.run.sources.remove(0);
        }
        state.run.sources.push(clipped);
        true
    })
    .unwrap_or(false);
    if changed {
        emit(app);
    }
}

/// What the run may reach now.
pub(super) fn access(id: u32) -> AgentAccess {
    with_run(id, |state| state.run.access.clone()).unwrap_or_default()
}

/// Why opening `site` (a registrable domain, or empty) is refused while page navigation
/// is off and the tab is held to `domain`.
pub(super) fn page_destination(domain: &str, site: &str) -> Result<(), String> {
    if site.is_empty() || site == domain {
        return Ok(());
    }
    if domain.is_empty() {
        return Err(
            "Page navigation is off, and this tab is not on a website, so opening one is refused. Click links on this page, or turn Page navigation on."
                .into(),
        );
    }
    Err(format!(
        "Page navigation is off, so this tab stays on {domain}. {site} is a different website. Click a link on {domain}, or go back."
    ))
}

struct PageLock {
    domain: String,
    left: bool,
}

/// `adopt` records the current page as the domain the tab must stay on.
fn decide_hold(navigation: bool, lock: &mut PageLock, site: &str, adopt: bool) -> Result<(), String> {
    if navigation {
        lock.left = false;
        return Ok(());
    }
    if adopt && lock.domain.is_empty() && !lock.left && !site.is_empty() {
        lock.domain = site.to_string();
        return Ok(());
    }
    if !site.is_empty() && (lock.domain.is_empty() || site != lock.domain) {
        lock.left = true;
        return page_destination(&lock.domain, site);
    }
    lock.left = false;
    Ok(())
}

/// The domain a run must stay on while page navigation is off.
pub(super) fn nav_domain(id: u32) -> String {
    with_run(id, |state| state.nav_domain.clone()).unwrap_or_default()
}

/// The tab is showing `url`. When page navigation is off, leaving its domain is refused.
/// `adopt` locks an empty domain to this page, which is for the page already open, not a destination.
pub(super) fn hold_page(id: u32, url: &str, adopt: bool) -> Result<(), String> {
    let site = crate::paths::site_of(url);
    with_run(id, |state| {
        let mut lock = PageLock {
            domain: state.nav_domain.clone(),
            left: state.page_left,
        };
        let result = decide_hold(state.run.access.page_navigation, &mut lock, &site, adopt);
        state.nav_domain = lock.domain;
        state.page_left = lock.left;
        result
    })
    .unwrap_or(Ok(()))
}

/// Whether the run may open `url` in this tab. Clicks on the current site are allowed.
pub(super) fn destination_allowed(id: u32, url: &str) -> Result<(), String> {
    let site = crate::paths::site_of(url);
    with_run(id, |state| {
        if state.run.access.page_navigation {
            Ok(())
        } else {
            page_destination(&state.nav_domain, &site)
        }
    })
    .unwrap_or(Ok(()))
}

/// Holds a `site` run to its site. The first web page fills the site in when it is blank.
pub(super) fn site_allowed(id: u32, url: &str) -> Result<(), String> {
    let host = sleep_site_key(url);
    if host.is_empty() {
        return Ok(());
    }
    with_run(id, |state| {
        let access = &mut state.run.access;
        if access.sites != "site" {
            return Ok(());
        }
        if access.site.is_empty() {
            access.site = host.clone();
            return Ok(());
        }
        if host == access.site || host.ends_with(&format!(".{}", access.site)) {
            Ok(())
        } else {
            Err(format!(
                "This run may only work on {}, and {host} is another site. Go back, or finish and tell the user. They can allow the whole browser from the lock menu.",
                access.site
            ))
        }
    })
    .unwrap_or(Ok(()))
}

/// Pauses the agent before its next action so the user can use the page.
pub fn take_over(app: &AppHandle, id: u32) {
    with_run(id, |state| {
        if state.run.active() {
            state.paused = true;
            state.run.status = "paused".into();
        }
    });
    emit(app);
}

pub fn resume(app: &AppHandle, id: u32) {
    let site = with_run(id, |state| {
        (!state.run.access.page_navigation).then_some(state.run.tab_id)
    })
    .flatten()
    .and_then(|tab| tabs::tab_info(app, tab))
    .map(|info| crate::paths::site_of(&info.url))
    .unwrap_or_default();
    with_run(id, |state| {
        if state.paused {
            state.paused = false;
            state.run.status = "running".into();
            if !state.run.access.page_navigation {
                state.nav_domain = site;
                state.page_left = false;
            }
            state.notes.push(
                "The user took over the page for a while and may have changed it. Look at the new page state before acting.".into(),
            );
        }
    });
    wake();
    emit(app);
}

/// Forgets finished runs.
pub fn clear(app: &AppHandle) {
    lock().runs.retain(|state| state.run.active());
    save(app);
    emit(app);
}

/// Forgets one run, stopping it first.
pub fn delete(app: &AppHandle, id: u32) {
    stop(app, id);
    lock().runs.retain(|state| state.run.id != id);
    save(app);
    emit(app);
}

/// Stops runs whose tab closed.
pub fn tab_closed(app: &AppHandle, tab: u32) {
    if let Some(id) = run_for_tab(tab) {
        stop(app, id);
    }
    let mut agents = lock();
    for state in &mut agents.runs {
        state.opened.retain(|opened| *opened != tab);
    }
}

pub(super) fn step(kind: &str, text: &str, detail: &str) -> AgentStep {
    step_within(kind, text, detail, 4_000)
}

/// A chat message. `limit` is in characters and follows the token setting, so a long
/// task or reply is not cut off while tokens remain.
fn step_within(kind: &str, text: &str, detail: &str, limit: usize) -> AgentStep {
    AgentStep {
        kind: kind.into(),
        text: clip(text, limit),
        detail: clip(detail, limit),
        thumb: None,
        at: now_ms(),
        ..AgentStep::default()
    }
}

/// Characters the prompt may keep. About four characters to a token, and never
/// shorter than the old 4,000-character task.
fn input_chars(settings: &settings::BrowserSettings) -> usize {
    chars_for_tokens(settings.ai_max_input_tokens).max(4_000)
}

/// Characters a reply may keep. Never shorter than the old 8,000-character result.
fn output_chars(settings: &settings::BrowserSettings) -> usize {
    chars_for_tokens(settings.ai_max_output_tokens).max(8_000)
}

fn chars_for_tokens(tokens: u32) -> usize {
    (tokens as usize).saturating_mul(4)
}

fn add_step(run: &mut AgentRun, step: AgentStep) {
    run.steps.push(step);
    if run.steps.len() > MAX_STEPS_KEPT {
        run.steps.remove(0);
    }
}

/// Copies a finished run's result into the chat before a follow-up clears the result card.
/// A think, answer, or error step that already shows the text is left as it is.
fn keep_result_visible(run: &mut AgentRun, result: &str, failed: bool, limit: usize) {
    let result = result.trim();
    if result.is_empty() || result == "Stopped." || result == "Finished." {
        return;
    }
    let clipped = clip(result, limit);
    for step in run.steps.iter_mut().rev() {
        if step.kind == "user" {
            break;
        }
        if !matches!(step.kind.as_str(), "think" | "answer" | "error") {
            continue;
        }
        let text = step.text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if text == clipped {
            return;
        }
        // The step was stored shorter than the result card. Lengthen that same message.
        if text.len() >= 80 && clipped.starts_with(&text) {
            step.text = clipped;
            return;
        }
    }
    let mut kept = step(if failed { "think" } else { "answer" }, &clipped, "");
    kept.text = clipped;
    add_step(run, kept);
}

pub(super) fn push_step(app: &AppHandle, id: u32, kind: &str, text: &str, detail: &str) {
    let settings = settings::get(app);
    let limit = match kind {
        "user" => input_chars(&settings),
        "think" | "answer" => output_chars(&settings),
        _ => 4_000,
    };
    with_run(id, |state| {
        add_step(&mut state.run, step_within(kind, text, detail, limit))
    });
    emit(app);
}

pub(super) fn set_last_thumb(id: u32, thumb: String) {
    with_run(id, |state| {
        if let Some(last) = state
            .run
            .steps
            .iter_mut()
            .rev()
            .find(|step| step.kind == "action")
            && last.thumb.is_none()
        {
            last.thumb = Some(thumb);
        }
    });
}

/// Draws the live marker on the action just recorded.
pub(super) fn set_last_point(id: u32, px: f64, py: f64, px2: Option<f64>, py2: Option<f64>) {
    with_run(id, |state| {
        if let Some(last) = state.run.steps.last_mut() {
            last.px = Some(px.clamp(0.0, 1.0));
            last.py = Some(py.clamp(0.0, 1.0));
            last.px2 = px2.map(|value| value.clamp(0.0, 1.0));
            last.py2 = py2.map(|value| value.clamp(0.0, 1.0));
        }
    });
}

/// Replaces the download and new-tab lines. `None` clears that line.
pub(super) fn set_page_result(
    app: &AppHandle,
    id: u32,
    download: Option<AgentNotice>,
    opened: Option<AgentNotice>,
) {
    with_run(id, |state| {
        state.run.download = download;
        state.run.opened_tab = opened;
    });
    emit(app);
}

/// Shows a JavaScript dialog on the run that is driving `tab`.
pub fn note_dialog(app: &AppHandle, tab: u32, kind: &str, message: &str, default_text: &str) {
    let Some(id) = run_for_tab(tab) else {
        return;
    };
    with_run(id, |state| {
        state.run.dialog = Some(AgentNotice {
            kind: kind.into(),
            text: clip(message, 500),
            detail: clip(default_text, 300),
            tab_id: tab,
        });
    });
    emit(app);
}

/// Clears the dialog banner for every run on `tab`.
pub fn clear_dialog(app: &AppHandle, tab: u32) {
    let mut changed = false;
    {
        let mut agents = lock();
        for state in &mut agents.runs {
            if state
                .run
                .dialog
                .as_ref()
                .is_some_and(|notice| notice.tab_id == tab)
            {
                state.run.dialog = None;
                changed = true;
            }
        }
    }
    if changed {
        emit(app);
    }
}

/// The tab a run is driving.
pub fn run_tab(id: u32) -> Option<u32> {
    with_run(id, |state| state.run.tab_id)
}

/// Asks the first time this run wants the Windows desktop, then remembers the answer.
pub(super) fn approve_desktop(app: &AppHandle, id: u32) -> Result<(), String> {
    let done = with_run(id, |state| state.desktop_ok).unwrap_or(false);
    if done {
        return Ok(());
    }
    gate(
        app,
        id,
        policy::Verdict::ask(
            Risk::Desktop,
            "Let the agent use the mouse and keyboard outside the browser for this task?",
        ),
    )?;
    with_run(id, |state| state.desktop_ok = true);
    Ok(())
}

pub(super) fn screen_scale(id: u32) -> f64 {
    with_run(id, |state| state.screen_scale).unwrap_or(1.0)
}

pub(super) fn set_screen(app: &AppHandle, id: u32, thumb: String, scale: f64) {
    with_run(id, |state| {
        state.run.screen = Some(thumb);
        if scale.is_finite() && scale > 0.0 {
            state.screen_scale = scale;
        }
    });
    emit(app);
}

pub(super) struct Stopped;

/// Waits while the user has taken over. Errors once the run is stopped.
pub(super) fn checkpoint(id: u32) -> Result<(), Stopped> {
    let (mutex, condvar) = shared();
    let mut agents = mutex.lock().expect("agents lock");
    loop {
        let Some(state) = agents.get(id) else {
            return Err(Stopped);
        };
        if state.stop || state.run.finished != 0 {
            return Err(Stopped);
        }
        if !state.paused {
            return Ok(());
        }
        agents = condvar
            .wait_timeout(agents, Duration::from_millis(500))
            .expect("agents lock")
            .0;
    }
}

/// Sleeps, returning as soon as the user stops the run.
pub(super) fn pause(id: u32, total: Duration) -> Result<(), Stopped> {
    let slice = Duration::from_millis(100);
    let mut left = total;
    loop {
        checkpoint(id)?;
        if left.is_zero() {
            return Ok(());
        }
        let step = if left < slice { left } else { slice };
        std::thread::sleep(step);
        left = left.saturating_sub(step);
    }
}

pub(super) fn halted(id: u32) -> bool {
    with_run(id, |state| {
        state.stop || state.run.finished != 0 || !state.run.active()
    })
    .unwrap_or(true)
}

pub(super) fn halt(id: u32) -> Result<(), String> {
    if halted(id) {
        Err("Stopped.".into())
    } else {
        Ok(())
    }
}

pub fn risk_name(risk: Risk) -> &'static str {
    match risk {
        Risk::Open => "open",
        Risk::Send => "send",
        Risk::Destructive => "destructive",
        Risk::Payment => "payment",
        Risk::Upload => "upload",
        Risk::Script => "script",
        Risk::Desktop => "desktop",
    }
}

fn panel_hidden(app: &AppHandle, window: &str) -> bool {
    tabs::agent_panel_width(app, window) <= 0.0
}

/// Shows a prompt in the agent panel and waits for the user. `None` when the run stopped.
pub(super) fn ask(
    app: &AppHandle,
    id: u32,
    kind: &str,
    prompt: &str,
    risk: Option<Risk>,
    label: &str,
) -> Option<Answer> {
    let (approval, notify) = {
        let mut agents = lock();
        if agents
            .get(id)
            .is_none_or(|state| state.stop || state.run.finished != 0)
        {
            return None;
        }
        agents.next_approval += 1;
        let approval = agents.next_approval;
        let state = agents.get(id)?;
        state.answer = None;
        state.pending_risk = risk;
        state.run.status = "waiting".into();
        state.run.approval = Some(AgentApproval {
            id: approval,
            kind: kind.into(),
            prompt: clip(prompt, 600),
            risk: label.into(),
        });
        let notify = (state.run.source == "agent").then(|| {
            (
                state.run.background,
                state.run.window.clone(),
                state.run.goal.clone(),
            )
        });
        (approval, notify)
    };
    emit(app);
    if let Some((background, window, goal)) = notify
        && settings::get(app).automation.agent_notify
        && (background || panel_hidden(app, &window))
    {
        system::toast(
            &format!("Agent needs you: {}", clip(&goal, 60)),
            &clip(prompt, 200),
            "",
        );
    }
    let (mutex, condvar) = shared();
    let mut agents = mutex.lock().expect("agents lock");
    let answer = loop {
        let Some(state) = agents.get(id) else {
            break None;
        };
        if state.stop || state.run.finished != 0 {
            break None;
        }
        if let Some((answered, _)) = &state.answer
            && *answered == approval
        {
            break state.answer.take().map(|(_, answer)| answer);
        }
        agents = condvar
            .wait_timeout(agents, Duration::from_millis(500))
            .expect("agents lock")
            .0;
    };
    if let Some(state) = agents.get(id) {
        state.run.approval = None;
        state.pending_risk = None;
        if state.run.status == "waiting" && !state.stop && state.run.finished == 0 {
            state.run.status = if state.paused {
                "paused".into()
            } else {
                "running".into()
            };
        }
    }
    drop(agents);
    emit(app);
    answer
}

/// Runs or refuses an action after the policy, the run's autonomy and the user decide.
pub(super) fn gate(app: &AppHandle, id: u32, verdict: Verdict) -> Result<(), String> {
    match verdict {
        Verdict::Allow => Ok(()),
        Verdict::Block(reason) => Err(reason),
        Verdict::Ask { prompt, risk } => {
            let (level, allowed) = with_run(id, |state| {
                (state.run.autonomy.clone(), state.run.allowed_risks.clone())
            })
            .unwrap_or_default();
            let risk_label = risk_name(risk);
            if policy::autonomy_allows(&level, risk)
                || allowed
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(risk_label))
            {
                let how = if policy::autonomy_allows(&level, risk) {
                    format!("{level} autonomy")
                } else {
                    format!("allowed {risk_label} for this run")
                };
                push_step(
                    app,
                    id,
                    "approved",
                    &prompt,
                    &format!("Went ahead without asking ({how})."),
                );
                return Ok(());
            }
            match ask(app, id, "confirm", &prompt, Some(risk), risk_label) {
                Some(Answer::Allow(true)) => Ok(()),
                Some(_) => Err(
                    "The user declined this action. Don't try it again. Find another way or finish."
                        .into(),
                ),
                None => Err("Stopped.".into()),
            }
        }
    }
}

/// Asks whether to go on past a limit. True to keep going.
pub(super) fn ask_more(app: &AppHandle, id: u32, prompt: &str) -> bool {
    matches!(
        ask(app, id, "confirm", prompt, None, "budget"),
        Some(Answer::Allow(true))
    )
}

pub(super) fn current_tab(id: u32) -> Option<u32> {
    with_run(id, |state| state.run.tab_id)
}

pub(super) fn finish(app: &AppHandle, id: u32, status: &str, result: &str) {
    finish_at(app, id, None, status, result);
}

/// Finishes only when this thread still owns the run. An edit bumps the epoch and the old
/// thread must not write "stopped" over the restarted chat.
pub(super) fn finish_if_current(app: &AppHandle, id: u32, epoch: u64, status: &str, result: &str) {
    finish_at(app, id, Some(epoch), status, result);
}

fn finish_at(app: &AppHandle, id: u32, epoch: Option<u64>, status: &str, result: &str) {
    let result_limit = output_chars(&settings::get(app));
    let closed = with_run(id, |state| {
        if state.run.finished != 0 || epoch.is_some_and(|epoch| state.epoch != epoch) {
            return None;
        }
        // A stop already requested wins over a model reply that finishes in the same moment.
        let status = if state.stop { "stopped" } else { status };
        let result = if state.stop {
            "Stopped.".to_string()
        } else {
            clip(result, result_limit)
        };
        state.run.status = status.into();
        state.run.result = result.clone();
        state.run.finished = now_ms();
        state.run.approval = None;
        state.pending_risk = None;
        state.paused = false;
        Some((
            state.run.tab_id,
            state.run.source.clone(),
            status.to_string(),
            result,
            state.run.parent,
            state.run.background,
            state.run.window.clone(),
            state.run.goal.clone(),
        ))
    });
    let Some(Some((tab, source, status, result, parent, background, window, goal))) = closed else {
        return;
    };
    tabs::set_automated(app, tab, false);
    audit(app, &source, tab, &status, &result);
    for child in children(id) {
        stop(app, child);
    }
    if let Some(parent) = parent {
        with_run(parent, |state| {
            state.notes.push(format!(
                "Helper #{id} ({}) finished with status {status}: {}",
                clip(&goal, 120),
                clip(&result, 3000)
            ));
        });
    }
    if source == "agent"
        && parent.is_none()
        && status != "stopped"
        && settings::get(app).automation.agent_notify
        && (background || panel_hidden(app, &window))
    {
        let title = if status == "done" {
            "Agent finished"
        } else {
            "Agent couldn't finish"
        };
        system::toast(
            &format!("{title}: {}", clip(&goal, 60)),
            &clip(&result, 200),
            "",
        );
    }
    emit_delta(app, id, "", "");
    wake();
    emit(app);
    if source == "agent" {
        save(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_with(steps: &[(&str, &str)]) -> AgentRun {
        let mut run = AgentRun::default();
        for (kind, text) in steps {
            add_step(&mut run, step(kind, text, ""));
        }
        run
    }

    #[test]
    fn follow_up_keeps_a_result_the_chat_does_not_already_show() {
        let mut run = run_with(&[("think", "Looking at the page.")]);
        keep_result_visible(&mut run, "Paris is the capital.", false, 8_000);
        assert_eq!(run.steps.len(), 2);
        assert_eq!(run.steps[1].kind, "answer");
        assert_eq!(run.steps[1].text, "Paris is the capital.");
    }

    #[test]
    fn follow_up_does_not_copy_a_result_already_in_the_chat() {
        let mut run = run_with(&[("answer", "Paris is the capital.")]);
        keep_result_visible(&mut run, "Paris is the capital.", false, 8_000);
        assert_eq!(run.steps.len(), 1);
    }

    #[test]
    fn follow_up_lengthens_a_clipped_copy_of_the_same_answer() {
        let body = "a".repeat(100);
        let full = format!("{body} and more");
        let mut run = run_with(&[("think", &body)]);
        keep_result_visible(&mut run, &full, false, 8_000);
        assert_eq!(run.steps.len(), 1);
        assert_eq!(run.steps[0].text, full);
    }

    #[test]
    fn follow_up_skips_a_stopped_note() {
        let mut run = AgentRun::default();
        keep_result_visible(&mut run, "Stopped.", false, 8_000);
        assert!(run.steps.is_empty());
    }

    #[test]
    fn a_failed_result_is_kept_as_an_agent_message() {
        let mut run = AgentRun::default();
        keep_result_visible(&mut run, "The page never loaded.", true, 8_000);
        assert_eq!(run.steps[0].kind, "think");
        assert_eq!(run.steps[0].text, "The page never loaded.");
    }

    #[test]
    fn missing_page_navigation_stays_allowed() {
        let access: AgentAccess = serde_json::from_str("{}").expect("parse");
        assert!(access.page_navigation);
        let denied: AgentAccess =
            serde_json::from_str(r#"{"pageNavigation":false}"#).expect("parse");
        assert!(!denied.page_navigation);
    }

    #[test]
    fn page_navigation_stays_on_the_registrable_domain() {
        let domain = crate::paths::site_of("https://www.example.co.uk/start");
        let same = crate::paths::site_of("https://blog.example.co.uk/next");
        let other = crate::paths::site_of("https://example.com/search");
        assert_eq!(domain, "example.co.uk");
        assert!(page_destination(&domain, &same).is_ok());
        assert!(page_destination(&domain, &other).is_err());
        assert!(page_destination(&domain, "").is_ok());
        assert!(page_destination("", &other).is_err());

        let mut lock = PageLock {
            domain: domain.clone(),
            left: false,
        };
        assert!(decide_hold(false, &mut lock, &same, false).is_ok());
        assert!(!lock.left);
        assert!(decide_hold(false, &mut lock, &other, false).is_err());
        assert!(lock.left);
        assert_eq!(lock.domain, domain);

        lock.left = true;
        lock.domain.clear();
        assert!(decide_hold(false, &mut lock, &other, true).is_err());
        assert!(lock.domain.is_empty());

        lock.left = false;
        assert!(decide_hold(false, &mut lock, &domain, true).is_ok());
        assert_eq!(lock.domain, domain);
        assert!(decide_hold(true, &mut lock, &other, false).is_ok());
    }

    fn user_msg(text: &str) -> ChatMessage {
        ChatMessage::User(vec![ChatPart::Text(text.into())])
    }

    fn assistant(text: &str) -> ChatMessage {
        ChatMessage::Assistant {
            text: text.into(),
            calls: Vec::new(),
        }
    }

    fn stamped(text: &str, at: u32) -> AgentStep {
        let mut step = step("user", text, "");
        step.transcript_at = Some(at);
        step
    }

    #[test]
    fn editing_the_opening_message_drops_the_transcript() {
        let mut run = AgentRun::default();
        run.goal = "old".into();
        add_step(&mut run, stamped("old", 0));
        add_step(&mut run, step("think", "did it", ""));
        add_step(&mut run, stamped("next", 2));
        let mut state = RunState::new(run);
        let mut messages = vec![
            user_msg("Task: old"),
            assistant("did it"),
            user_msg("Follow-up from the user: next"),
        ];
        restart_from_edit(
            &mut state,
            &mut messages,
            Edit {
                index: Some(0),
                text: "new".into(),
            },
        )
        .expect("edit");
        assert_eq!(state.run.goal, "new");
        assert_eq!(state.run.steps.len(), 1);
        assert_eq!(state.run.steps[0].text, "new");
        assert!(messages.is_empty());
        assert!(state.follow_up.is_none());
        assert_eq!(state.run.status, "running");
        assert_eq!(state.epoch, 1);
    }

    #[test]
    fn editing_a_later_message_keeps_the_prefix() {
        let mut run = AgentRun::default();
        run.goal = "old".into();
        add_step(&mut run, stamped("old", 0));
        add_step(&mut run, step("think", "did it", ""));
        add_step(&mut run, stamped("next", 2));
        add_step(&mut run, step("think", "after", ""));
        let mut state = RunState::new(run);
        let mut messages = vec![
            user_msg("Task: old"),
            assistant("did it"),
            user_msg("Follow-up from the user: next"),
            assistant("after"),
        ];
        restart_from_edit(
            &mut state,
            &mut messages,
            Edit {
                index: Some(2),
                text: "changed".into(),
            },
        )
        .expect("edit");
        assert_eq!(state.run.steps.len(), 3);
        assert_eq!(state.run.steps[2].text, "changed");
        assert_eq!(state.run.goal, "old");
        assert_eq!(messages.len(), 2);
        assert_eq!(state.follow_up.as_deref(), Some("changed"));
    }

    #[test]
    fn notes_that_share_a_stamp_are_put_back() {
        let steps = vec![stamped("open", 0), stamped("first note", 4), stamped("second note", 4)];
        let mut messages = vec![
            user_msg("Task: open"),
            assistant("a"),
            assistant("b"),
            assistant("c"),
            user_msg("Message from the user: first note"),
        ];
        messages[4] = ChatMessage::User(vec![
            ChatPart::Text("Message from the user: first note".into()),
            ChatPart::Text("Message from the user: second note".into()),
        ]);
        cut_transcript(&mut messages, &steps, 2);
        assert_eq!(messages.len(), 5);
        let ChatMessage::User(parts) = &messages[4] else {
            panic!("prior note");
        };
        assert_eq!(parts.len(), 1);
        let ChatPart::Text(text) = &parts[0] else {
            panic!("text");
        };
        assert_eq!(text, "Message from the user: first note");
    }

    #[test]
    fn markers_skip_a_progress_summary() {
        let messages = vec![
            user_msg("Task: open\n\nPROGRESS SO FAR\nlooked around"),
            assistant("still going"),
            user_msg("Follow-up from the user: now do this"),
            user_msg("Message from the user: and this"),
        ];
        let marks = user_markers(&messages);
        assert_eq!(marks, vec![2, 3]);
        let steps = vec![step("user", "open", ""), step("user", "now do this", ""), step("user", "and this", "")];
        assert_eq!(message_keep(&steps, &messages, 0), 0);
        assert_eq!(message_keep(&steps, &messages, 1), 2);
        assert_eq!(message_keep(&steps, &messages, 2), 3);
    }
}

pub(super) fn switch_to(app: &AppHandle, id: u32, from: u32, to: u32) {
    with_run(id, |state| state.run.tab_id = to);
    if from != to {
        tabs::set_automated(app, from, false);
        tabs::set_automated(app, to, true);
    }
    emit(app);
}
