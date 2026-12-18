use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, ClipboardItem, Context, ElementId,
    Entity, Hsla, Image, ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ObjectFit, ParentElement, Render, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, StyledImage, Task, Window, div, img, px, relative, svg,
};
use tokio::sync::mpsc;

use crate::components::Modal;
use crate::components::input::TextInput;
use crate::components::modal::PixelsOrPercent;
use crate::components::select::{Select, SelectOption};
use crate::services::servers::{
    self, MoveDirection, PingTarget, ResourcePolicy, ServerAction, ServerIcon, ServerInput,
    ServerList, ServerStatus, ServerStatusEvent,
};
use crate::services::tasks;
use crate::theme::Tokens;

const PAGE_SIZE: usize = 50;
const STATUS_TTL: Duration = Duration::from_secs(30);
const ICON_TTL: Duration = Duration::from_secs(300);

type ConnectHandler = Rc<dyn Fn(String, &mut Window, &mut App)>;

#[derive(Clone)]
struct ServerRow {
    index: usize,
    name: String,
    address: String,
    resource_policy: ResourcePolicy,
    has_icon: bool,
    key: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalAction {
    Add,
    Edit,
    Delete,
}

#[derive(Clone, Copy)]
enum ApplyOutcome {
    Added,
    Edited(usize),
    Deleted(usize),
    Moved(usize, MoveDirection),
}

struct CacheEntry<T> {
    value: T,
    expires: Instant,
}

#[derive(Clone, Copy)]
struct MoveAnim {
    index: usize,
    direction: MoveDirection,
    seq: u64,
}

pub struct ServersView {
    tokens: Tokens,
    instance_uuid: String,
    instance_name: String,
    instance_path: String,
    running: bool,
    downloading: bool,
    servers: Vec<ServerRow>,
    revision: String,
    next_key: u64,
    statuses: HashMap<usize, ServerStatus>,
    icons: HashMap<usize, Option<Arc<Image>>>,
    selected_index: Option<usize>,
    search: Entity<TextInput>,
    search_text: String,
    page: usize,
    loading: bool,
    working: bool,
    querying: bool,
    error: String,
    copying: bool,
    copy_feedback: Option<(String, bool)>,
    copy_token: u64,
    modal_open: bool,
    modal_action: ModalAction,
    draft_index: Option<usize>,
    draft_revision: String,
    draft_name_text: String,
    draft_address_text: String,
    draft_policy: ResourcePolicy,
    draft_name: Entity<TextInput>,
    draft_address: Entity<TextInput>,
    draft_policy_select: Entity<Select>,
    on_connect: Option<ConnectHandler>,
    generation: u64,
    resource_generation: u64,
    show_debounce: u64,
    show_signature: String,
    active: HashMap<usize, (u64, String)>,
    status_cache: HashMap<String, CacheEntry<ServerStatus>>,
    icon_cache: HashMap<u64, CacheEntry<Option<Arc<Image>>>>,
    ping_task: Option<Task<()>>,
    icon_task: Option<Task<()>>,
    last_click: Option<(usize, Instant)>,
    move_anim: Option<MoveAnim>,
    move_seq: u64,
}

impl ServersView {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        instance_uuid: String,
        instance_name: String,
        instance_path: String,
    ) -> Self {
        let weak = cx.weak_entity();
        let search = {
            let weak = weak.clone();
            let tokens = tokens.clone();
            cx.new(|cx| {
                TextInput::new(cx, tokens, "servers-search", "Buscar servidores…", "").on_change(
                    move |value, _window, cx| {
                        let value = value.to_string();
                        weak.update(cx, |view, cx| {
                            view.search_text = value;
                            view.page = 0;
                            view.schedule_show(cx);
                            cx.notify();
                        })
                        .ok();
                    },
                )
            })
        };
        let draft_name = {
            let weak = weak.clone();
            let tokens = tokens.clone();
            cx.new(|cx| {
                TextInput::new(cx, tokens, "server-name", "", "").on_change(
                    move |value, _window, cx| {
                        let value = value.to_string();
                        weak.update(cx, |view, cx| {
                            view.draft_name_text = value;
                            cx.notify();
                        })
                        .ok();
                    },
                )
            })
        };
        let draft_address = {
            let weak = weak.clone();
            let tokens = tokens.clone();
            cx.new(|cx| {
                TextInput::new(cx, tokens, "server-address", "play.example.com:25565", "")
                    .on_change(move |value, _window, cx| {
                        let value = value.to_string();
                        weak.update(cx, |view, cx| {
                            view.draft_address_text = value;
                            cx.notify();
                        })
                        .ok();
                    })
            })
        };
        let draft_policy_select = {
            let weak = weak.clone();
            let tokens = tokens.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "server-policy",
                    "prompt",
                    vec![
                        SelectOption::new("prompt", "Preguntar"),
                        SelectOption::new("enabled", "Aceptar"),
                        SelectOption::new("disabled", "Rechazar"),
                    ],
                )
                .on_change(move |value, _window, cx| {
                    let policy = policy_from_str(&value);
                    weak.update(cx, |view, cx| {
                        view.draft_policy = policy;
                        cx.notify();
                    })
                    .ok();
                })
            })
        };

        let mut view = Self {
            tokens,
            instance_uuid,
            instance_name,
            instance_path,
            running: false,
            downloading: false,
            servers: Vec::new(),
            revision: String::new(),
            next_key: 0,
            statuses: HashMap::new(),
            icons: HashMap::new(),
            selected_index: None,
            search,
            search_text: String::new(),
            page: 0,
            loading: true,
            working: false,
            querying: false,
            error: String::new(),
            copying: false,
            copy_feedback: None,
            copy_token: 0,
            modal_open: false,
            modal_action: ModalAction::Add,
            draft_index: None,
            draft_revision: String::new(),
            draft_name_text: String::new(),
            draft_address_text: String::new(),
            draft_policy: ResourcePolicy::Prompt,
            draft_name,
            draft_address,
            draft_policy_select,
            on_connect: None,
            generation: 0,
            resource_generation: 0,
            show_debounce: 0,
            show_signature: String::new(),
            active: HashMap::new(),
            status_cache: HashMap::new(),
            icon_cache: HashMap::new(),
            ping_task: None,
            icon_task: None,
            last_click: None,
            move_anim: None,
            move_seq: 0,
        };
        view.load(false, cx);
        view
    }

    pub fn set_instance(
        &mut self,
        uuid: String,
        name: String,
        path: String,
        cx: &mut Context<Self>,
    ) {
        self.instance_uuid = uuid;
        self.instance_name = name;
        self.instance_path = path;
        self.generation = self.generation.wrapping_add(1);
        self.pause_resources();
        self.servers.clear();
        self.revision.clear();
        self.next_key = 0;
        self.selected_index = None;
        self.page = 0;
        self.loading = true;
        self.working = false;
        self.error.clear();
        self.copying = false;
        self.copy_feedback = None;
        self.modal_open = false;
        self.draft_index = None;
        self.draft_revision.clear();
        self.draft_name_text.clear();
        self.draft_address_text.clear();
        self.draft_policy = ResourcePolicy::Prompt;
        self.search_text.clear();
        self.last_click = None;
        self.move_anim = None;
        self.status_cache.clear();
        self.icon_cache.clear();
        self.search.update(cx, |input, cx| input.set_value("", cx));
        self.draft_name
            .update(cx, |input, cx| input.set_value("", cx));
        self.draft_address
            .update(cx, |input, cx| input.set_value("", cx));
        self.draft_policy_select
            .update(cx, |select, cx| select.set_value("prompt", cx));
        self.sync_policy_disabled(cx);
        cx.notify();
        self.load(false, cx);
    }

    pub fn set_runtime(&mut self, running: bool, downloading: bool, cx: &mut Context<Self>) {
        let was_running = self.running;
        self.running = running;
        self.downloading = downloading;
        self.sync_policy_disabled(cx);
        cx.notify();
        if was_running && !running {
            self.load(false, cx);
        }
    }

    pub fn set_on_connect(&mut self, handler: ConnectHandler) {
        self.on_connect = Some(handler);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.load(true, cx);
    }

    fn disabled(&self) -> bool {
        self.loading || self.working
    }

    fn selected(&self) -> Option<&ServerRow> {
        let selected = self.selected_index?;
        self.servers.iter().find(|server| server.index == selected)
    }

    fn sync_policy_disabled(&mut self, cx: &mut Context<Self>) {
        let disabled = self.working || self.running;
        self.draft_policy_select
            .update(cx, |select, cx| select.set_disabled(disabled, cx));
    }

    fn filtered_rows(&self) -> Vec<ServerRow> {
        let query = self.search_text.trim().to_lowercase();
        if query.is_empty() {
            return self.servers.clone();
        }
        self.servers
            .iter()
            .filter(|server| {
                server.name.to_lowercase().contains(query.as_str())
                    || server.address.to_lowercase().contains(query.as_str())
            })
            .cloned()
            .collect()
    }

    fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        self.load_inner(force, None, cx);
    }

    fn load_inner(&mut self, force: bool, keep_error: Option<String>, cx: &mut Context<Self>) {
        let token = self.next_generation();
        if force {
            self.status_cache.clear();
            self.icon_cache.clear();
        }
        self.pause_resources();
        self.loading = true;
        self.error = keep_error.unwrap_or_default();
        self.sync_policy_disabled(cx);
        cx.notify();
        let path = self.instance_path.clone();
        let handle = tasks::spawn_blocking(move || servers::list(Path::new(&path)));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |view, cx| {
                if token != view.generation {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(list)) => {
                        let selected_valid = view.selected_index.is_some_and(|selected| {
                            list.servers.iter().any(|server| server.index == selected)
                        });
                        view.apply_list(list, None);
                        if !selected_valid {
                            view.selected_index = view.servers.first().map(|server| server.index);
                        }
                    }
                    Ok(Err(error)) => view.error = format_error(&error),
                    Err(error) => view.error = error.to_string(),
                }
                view.sync_policy_disabled(cx);
                cx.notify();
                if !view.disabled() {
                    view.schedule_show(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn apply_list(&mut self, list: ServerList, outcome: Option<ApplyOutcome>) {
        let ServerList { revision, servers } = list;
        let mut previous: Vec<Option<ServerRow>> = self.servers.drain(..).map(Some).collect();
        match outcome {
            Some(ApplyOutcome::Moved(index, direction)) => {
                let other = match direction {
                    MoveDirection::Up => index.checked_sub(1),
                    MoveDirection::Down => index.checked_add(1),
                };
                if let Some(other) = other
                    && other < previous.len()
                    && index < previous.len()
                {
                    previous.swap(index, other);
                }
            }
            Some(ApplyOutcome::Deleted(index)) => {
                if index < previous.len()
                    && let Some(removed) = previous.remove(index)
                {
                    self.icon_cache.remove(&removed.key);
                }
            }
            _ => {}
        }
        if outcome.is_none() && revision != self.revision {
            self.icon_cache.clear();
        }
        let mut rows = Vec::with_capacity(servers.len());
        for (position, server) in servers.into_iter().enumerate() {
            let old = previous.get(position).and_then(|row| row.clone());
            let reuse = old.as_ref().is_some_and(|old| {
                outcome.is_some() || (old.name == server.name && old.address == server.address)
            });
            let key = if reuse {
                old.as_ref().map(|old| old.key).unwrap_or(0)
            } else {
                self.next_key = self.next_key.wrapping_add(1);
                self.next_key
            };
            if let Some(old) = old.as_ref()
                && (!server.has_icon || old.address != server.address)
            {
                self.icon_cache.remove(&old.key);
            }
            rows.push(ServerRow {
                index: server.index,
                name: server.name,
                address: server.address,
                resource_policy: server.resource_policy,
                has_icon: server.has_icon,
                key,
            });
        }
        self.servers = rows;
        self.revision = revision;
        if self.servers.is_empty() {
            self.status_cache.clear();
            self.icon_cache.clear();
        }
    }

    fn pause_resources(&mut self) {
        self.resource_generation = self.resource_generation.wrapping_add(1);
        self.show_debounce = self.show_debounce.wrapping_add(1);
        self.ping_task = None;
        self.icon_task = None;
        self.show_signature.clear();
        self.active.clear();
        self.statuses.clear();
        self.icons.clear();
        self.querying = false;
    }

    fn schedule_show(&mut self, cx: &mut Context<Self>) {
        self.show_debounce = self.show_debounce.wrapping_add(1);
        let token = self.show_debounce;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            this.update(cx, |view, cx| {
                if view.show_debounce == token && !view.disabled() && !view.revision.is_empty() {
                    view.show_active(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_active(&mut self, cx: &mut Context<Self>) {
        if self.disabled() || self.revision.is_empty() {
            return;
        }
        let filtered = self.filtered_rows();
        let pages = filtered.len().div_ceil(PAGE_SIZE).max(1);
        let page = self.page.min(pages.saturating_sub(1));
        let mut active_rows: Vec<ServerRow> = filtered
            .into_iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .collect();
        if let Some(selected) = self.selected().cloned()
            && !active_rows.iter().any(|row| row.index == selected.index)
        {
            active_rows.push(selected);
        }
        let signature = format!(
            "{}:{}",
            self.revision,
            active_rows
                .iter()
                .map(|row| row.key.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
        if signature == self.show_signature {
            return;
        }

        self.resource_generation = self.resource_generation.wrapping_add(1);
        let token = self.resource_generation;
        self.ping_task = None;
        self.icon_task = None;
        self.active.clear();
        self.statuses.clear();
        self.icons.clear();
        self.querying = false;
        self.show_signature = signature;

        let now = Instant::now();
        self.status_cache.retain(|_, entry| entry.expires > now);
        self.icon_cache.retain(|_, entry| entry.expires > now);

        let mut targets = Vec::new();
        let mut missing_icons = Vec::new();
        for row in &active_rows {
            self.active
                .insert(row.index, (row.key, row.address.clone()));
            let key = address_key(&row.address);
            let cached_status = self
                .status_cache
                .get(&key)
                .filter(|entry| entry.expires > now)
                .map(|entry| entry.value.clone());
            if let Some(status) = cached_status {
                if let Some(icon) = status.icon.as_deref() {
                    let decoded = decode_icon(icon);
                    self.icons.insert(row.index, decoded);
                }
                self.statuses.insert(row.index, status);
            } else {
                targets.push(PingTarget {
                    index: row.index,
                    address: row.address.clone(),
                });
            }
            let status_has_icon = self
                .statuses
                .get(&row.index)
                .is_some_and(|status| status.icon.is_some());
            if !row.has_icon || status_has_icon {
                continue;
            }
            let cached_icon = self
                .icon_cache
                .get(&row.key)
                .filter(|entry| entry.expires > now)
                .map(|entry| entry.value.clone());
            if let Some(icon) = cached_icon {
                self.icons.insert(row.index, icon);
            } else {
                missing_icons.push(row.index);
            }
        }
        self.querying = !targets.is_empty();
        cx.notify();

        if !targets.is_empty() {
            let (tx, mut rx) = mpsc::unbounded_channel::<ServerStatusEvent>();
            tasks::spawn(servers::ping(targets, tx));
            let task = cx.spawn(async move |this, cx| {
                while let Some(event) = rx.recv().await {
                    let ServerStatusEvent {
                        indices,
                        status,
                        done,
                    } = event;
                    let result = this.update(cx, |view, cx| {
                        if view.resource_generation != token {
                            return;
                        }
                        if let Some(status) = status {
                            for index in indices {
                                let Some((row_key, address)) = view.active.get(&index).cloned()
                                else {
                                    continue;
                                };
                                view.statuses.insert(index, status.clone());
                                let key = address_key(&address);
                                view.status_cache.insert(
                                    key,
                                    CacheEntry {
                                        value: status.clone(),
                                        expires: Instant::now() + STATUS_TTL,
                                    },
                                );
                                if let Some(icon) = status.icon.as_deref() {
                                    view.icon_cache.remove(&row_key);
                                    let decoded = decode_icon(icon);
                                    view.icons.insert(index, decoded);
                                }
                            }
                        }
                        if done {
                            view.querying = false;
                        }
                        cx.notify();
                    });
                    if result.is_err() || done {
                        break;
                    }
                }
            });
            self.ping_task = Some(task);
        }

        if !missing_icons.is_empty() {
            let path = self.instance_path.clone();
            let revision = self.revision.clone();
            let handle = tasks::spawn_blocking(move || {
                servers::icons(Path::new(&path), &revision, missing_icons)
            });
            let task = cx.spawn(async move |this, cx| {
                let result = handle.await;
                this.update(cx, |view, cx| {
                    if view.resource_generation != token {
                        return;
                    }
                    match result {
                        Ok(Ok(icons)) => {
                            for ServerIcon { index, icon } in icons {
                                let Some((row_key, _)) = view.active.get(&index).cloned() else {
                                    continue;
                                };
                                if view
                                    .statuses
                                    .get(&index)
                                    .is_some_and(|status| status.icon.is_some())
                                {
                                    continue;
                                }
                                let decoded = icon.as_deref().and_then(decode_icon);
                                view.icon_cache.insert(
                                    row_key,
                                    CacheEntry {
                                        value: decoded.clone(),
                                        expires: Instant::now() + ICON_TTL,
                                    },
                                );
                                view.icons.insert(index, decoded);
                            }
                            cx.notify();
                        }
                        Ok(Err(error)) => {
                            view.error = format_error(&error);
                            cx.notify();
                        }
                        Err(error) => {
                            view.error = error.to_string();
                            cx.notify();
                        }
                    }
                })
                .ok();
            });
            self.icon_task = Some(task);
        }
    }

    fn show_modal(&mut self, action: ModalAction, cx: &mut Context<Self>) {
        if self.disabled()
            || self.running
            || (action != ModalAction::Add && self.selected().is_none())
        {
            return;
        }
        let selected = self.selected().cloned();
        self.modal_action = action;
        self.draft_index = selected.as_ref().map(|server| server.index);
        self.draft_revision = self.revision.clone();
        let name = if action == ModalAction::Add {
            String::new()
        } else {
            selected
                .as_ref()
                .map(|server| server.name.clone())
                .unwrap_or_default()
        };
        let address = if action == ModalAction::Add {
            String::new()
        } else {
            selected
                .as_ref()
                .map(|server| server.address.clone())
                .unwrap_or_default()
        };
        let policy = if action == ModalAction::Add {
            ResourcePolicy::Prompt
        } else {
            selected
                .as_ref()
                .map(|server| server.resource_policy)
                .unwrap_or(ResourcePolicy::Prompt)
        };
        self.draft_name_text = name.clone();
        self.draft_address_text = address.clone();
        self.draft_policy = policy;
        self.draft_name
            .update(cx, |input, cx| input.set_value(name, cx));
        self.draft_address
            .update(cx, |input, cx| input.set_value(address, cx));
        let policy_value = policy_str(policy);
        self.draft_policy_select
            .update(cx, |select, cx| select.set_value(policy_value, cx));
        self.sync_policy_disabled(cx);
        self.error.clear();
        self.modal_open = true;
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.disabled() || self.running {
            return;
        }
        let server = ServerInput {
            name: self.draft_name_text.clone(),
            address: self.draft_address_text.clone(),
            resource_policy: self.draft_policy,
        };
        let action = match self.modal_action {
            ModalAction::Add => ServerAction::Add { server },
            ModalAction::Edit => {
                let Some(index) = self.draft_index else {
                    return;
                };
                ServerAction::Edit { index, server }
            }
            ModalAction::Delete => {
                let Some(index) = self.draft_index else {
                    return;
                };
                ServerAction::Delete { index }
            }
        };
        let revision = self.draft_revision.clone();
        self.perform(action, revision, cx);
    }

    fn perform(&mut self, action: ServerAction, revision: String, cx: &mut Context<Self>) {
        if self.disabled() || self.running {
            return;
        }
        self.working = true;
        self.error.clear();
        self.sync_policy_disabled(cx);
        let token = self.next_generation();
        let is_move = matches!(action, ServerAction::Move { .. });
        if !is_move {
            self.pause_resources();
        }
        cx.notify();

        let outcome = match &action {
            ServerAction::Add { .. } => ApplyOutcome::Added,
            ServerAction::Edit { index, .. } => ApplyOutcome::Edited(*index),
            ServerAction::Delete { index } => ApplyOutcome::Deleted(*index),
            ServerAction::Move { index, direction } => ApplyOutcome::Moved(*index, *direction),
        };
        let path = self.instance_path.clone();
        let handle =
            tasks::spawn_blocking(move || servers::apply(Path::new(&path), &revision, action));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |view, cx| {
                if token != view.generation {
                    return;
                }
                view.working = false;
                match result {
                    Ok(Ok(list)) => {
                        let len = list.servers.len();
                        let selected = match outcome {
                            ApplyOutcome::Added => len.checked_sub(1),
                            ApplyOutcome::Edited(index) | ApplyOutcome::Deleted(index) => {
                                len.checked_sub(1).map(|last| index.min(last))
                            }
                            ApplyOutcome::Moved(index, direction) => match direction {
                                MoveDirection::Up => index.checked_sub(1),
                                MoveDirection::Down => Some(index + 1).filter(|i| *i < len),
                            },
                        };
                        view.apply_list(list, Some(outcome));
                        view.selected_index = selected;
                        if let ApplyOutcome::Moved(_, direction) = outcome
                            && let Some(index) = selected
                        {
                            view.start_move_anim(index, direction, cx);
                        }
                        view.modal_open = false;
                        view.sync_policy_disabled(cx);
                        if is_move {
                            view.show_signature.clear();
                            view.show_active(cx);
                        } else {
                            cx.notify();
                            if !view.disabled() {
                                view.schedule_show(cx);
                            }
                        }
                    }
                    Ok(Err(error)) => {
                        view.sync_policy_disabled(cx);
                        if error.contains("SERVERS_CONFLICT") {
                            let message = format_error(&error);
                            view.error = message.clone();
                            cx.notify();
                            view.load_inner(false, Some(message), cx);
                        } else {
                            view.error = format_error(&error);
                            cx.notify();
                        }
                    }
                    Err(error) => {
                        view.error = error.to_string();
                        view.sync_policy_disabled(cx);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn start_move_anim(&mut self, index: usize, direction: MoveDirection, cx: &mut Context<Self>) {
        self.move_seq = self.move_seq.wrapping_add(1);
        let seq = self.move_seq;
        self.move_anim = Some(MoveAnim {
            index,
            direction,
            seq,
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(280))
                .await;
            this.update(cx, |view, cx| {
                if view.move_anim.is_some_and(|anim| anim.seq == seq) {
                    view.move_anim = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn connect(&mut self, address: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled() || self.running || self.downloading {
            return;
        }
        self.working = true;
        self.error.clear();
        self.pause_resources();
        self.sync_policy_disabled(cx);
        cx.notify();
        if let Some(handler) = self.on_connect.clone() {
            handler(address, window, cx);
        }
        self.working = false;
        self.sync_policy_disabled(cx);
        cx.notify();
        if !self.disabled() {
            self.schedule_show(cx);
        }
    }

    fn copy_address(&mut self, address: String, cx: &mut Context<Self>) {
        if self.copying {
            return;
        }
        self.copying = true;
        self.copy_feedback = None;
        self.copy_token = self.copy_token.wrapping_add(1);
        let token = self.copy_token;
        cx.write_to_clipboard(ClipboardItem::new_string(address.clone()));
        self.copy_feedback = Some((address.clone(), true));
        self.copying = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |view, cx| {
                if view.copy_token == token
                    && view
                        .copy_feedback
                        .as_ref()
                        .is_some_and(|(current, _)| current == &address)
                {
                    view.copy_feedback = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn render_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = self.tokens.clone();
        let action = self.modal_action;
        let working = self.working;
        let running = self.running;
        let disabled = self.disabled();
        let modal_busy = working || running;
        let title = match action {
            ModalAction::Add => "Añadir servidor",
            ModalAction::Edit => "Editar servidor",
            ModalAction::Delete => "Eliminar servidor",
        };
        let weak = cx.weak_entity();
        let modal = Modal::new("servers-modal")
            .title(title)
            .width(PixelsOrPercent::Pixels(px(460.0)))
            .close_disabled(working)
            .on_close(move |_window, cx| {
                weak.update(cx, |view, cx| {
                    if !view.working {
                        view.modal_open = false;
                        cx.notify();
                    }
                })
                .ok();
            });

        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .w_full()
            .min_w(px(0.0))
            .text_size(px(14.0))
            .text_color(tokens.text_primary);

        if action == ModalAction::Delete {
            form = form.child(
                div()
                    .w_full()
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .text_color(tokens.text_primary)
                    .child(format!(
                        "¿Eliminar «{}» de la lista multijugador de esta instancia?",
                        self.draft_name_text
                    )),
            );
        } else {
            let label = |text: &'static str| {
                div()
                    .text_size(px(11.9))
                    .text_color(tokens.text_primary)
                    .child(text)
            };
            let name_input = div()
                .w_full()
                .min_w(px(0.0))
                .when(modal_busy, |this| this.opacity(0.5))
                .child(self.draft_name.clone());
            let address_input = div()
                .w_full()
                .min_w(px(0.0))
                .when(modal_busy, |this| this.opacity(0.5))
                .child(self.draft_address.clone());
            form = form
                .child(label("Nombre del servidor"))
                .child(name_input)
                .child(label("Dirección"))
                .child(address_input)
                .child(
                    div()
                        .text_size(px(11.2))
                        .line_height(px(16.8))
                        .text_color(tokens.text_secondary)
                        .child(
                            "Dominio o IP, con puerto opcional. Para IPv6 con puerto, usa [dirección]:puerto.",
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .w_full()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .text_size(px(11.9))
                                .text_color(tokens.text_primary)
                                .child("Paquetes de recursos del servidor"),
                        )
                        .when(modal_busy, |this| this.opacity(0.5))
                        .child(self.draft_policy_select.clone()),
                );
        }

        if !self.error.is_empty() {
            form = form.child(
                div()
                    .w_full()
                    .line_height(px(21.0))
                    .text_color(tokens.error)
                    .child(self.error.clone()),
            );
        }

        let cancel_disabled = working;
        let cancel = button(&tokens, "servers-modal-cancel", cancel_disabled).child("Cancelar");
        let cancel = if cancel_disabled {
            cancel
        } else {
            cancel.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    if !this.working {
                        this.modal_open = false;
                        cx.notify();
                    }
                }),
            )
        };

        let submit_disabled = disabled
            || running
            || (action != ModalAction::Delete
                && (self.draft_name_text.trim().is_empty()
                    || self.draft_address_text.trim().is_empty()));
        let submit_label = if action == ModalAction::Delete {
            "Eliminar"
        } else {
            "Guardar"
        };
        let mut submit =
            button(&tokens, "servers-modal-submit", submit_disabled).child(submit_label);
        if action == ModalAction::Delete {
            submit = submit.text_color(tokens.error);
        }
        let submit = if submit_disabled {
            submit
        } else {
            submit.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.submit(cx);
                }),
            )
        };

        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.0))
            .w_full()
            .child(cancel)
            .child(submit);

        modal.render(&tokens, form, Some(footer.into_any_element()), None)
    }
}

impl Render for ServersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let narrow = f32::from(window.viewport_size().width) < 700.0;
        let disabled = self.disabled();

        let add_disabled = disabled || self.running || self.revision.is_empty();
        let add = button(&tokens, "servers-add", add_disabled)
            .child(svg_icon("icons/nav/create.svg", 16.0, tokens.text_primary))
            .child("Añadir servidor");
        let add = if add_disabled {
            add
        } else {
            add.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.show_modal(ModalAction::Add, cx);
                }),
            )
        };

        let refresh = button(&tokens, "servers-refresh", disabled)
            .child(svg_icon("icons/ui/refresh.svg", 16.0, tokens.text_primary))
            .child("Actualizar");
        let refresh = if disabled {
            refresh
        } else {
            refresh.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.load(true, cx);
                }),
            )
        };

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .flex_wrap()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(px(16.1))
                    .font(tokens.font(tokens.font_weight_bold))
                    .text_color(tokens.text_primary)
                    .child(svg_icon(
                        "icons/instance/servers.svg",
                        22.0,
                        tokens.text_primary,
                    ))
                    .child("Servidores")
                    .child(
                        div()
                            .text_size(px(11.9))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_tertiary)
                            .child(self.servers.len().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(add)
                    .child(refresh),
            );

        let mut root = div()
            .id(SharedString::from(format!(
                "servers-view-{}",
                self.instance_uuid
            )))
            .aria_label(format!("Servidores · {}", self.instance_name))
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .size_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_y_scroll()
            .text_size(px(14.0))
            .text_color(tokens.text_primary)
            .font(tokens.font(tokens.font_weight_normal))
            .child(toolbar);

        if !self.error.is_empty() {
            root = root.child(
                div()
                    .w_full()
                    .line_height(px(21.0))
                    .text_color(tokens.error)
                    .child(self.error.clone()),
            );
        }

        let search_field = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .w_full()
            .px(px(12.0))
            .py(px(9.0))
            .bg(tokens.bg_input)
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .text_color(tokens.text_tertiary)
            .child(svg_icon("icons/ui/search.svg", 16.0, tokens.text_tertiary))
            .child(div().flex_1().min_w(px(0.0)).child(self.search.clone()));
        root = root.child(search_field);

        let total_servers = self.servers.len();
        let filtered = self.filtered_rows();
        let pages = filtered.len().div_ceil(PAGE_SIZE).max(1);
        let page = self.page.min(pages.saturating_sub(1));
        let visible: Vec<ServerRow> = filtered
            .into_iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .collect();
        let filtered_empty = visible.is_empty();

        let body: AnyElement = if self.loading && total_servers == 0 {
            skeleton(&tokens, narrow)
        } else if filtered_empty {
            div()
                .w_full()
                .py(px(56.0))
                .px(px(20.0))
                .text_center()
                .text_size(px(14.0))
                .text_color(tokens.text_secondary)
                .child(if total_servers > 0 {
                    "Ningún servidor coincide con la búsqueda."
                } else {
                    "Esta instancia no tiene servidores guardados. Añade tu primer servidor."
                })
                .into_any_element()
        } else {
            let rows: Vec<AnyElement> = visible
                .into_iter()
                .map(|server| {
                    let selected = self.selected_index == Some(server.index);
                    let status = self.statuses.get(&server.index).cloned();
                    let icon = self.icons.get(&server.index).and_then(|icon| icon.clone());
                    let online = status.as_ref().is_some_and(|status| status.online);
                    let label = status_label(status.as_ref(), self.querying);
                    let small_text = match status.as_ref() {
                        Some(status) if status.online => format!(
                            "{label} · {} · {} ms",
                            player_count(status),
                            status
                                .ping
                                .map(|ping| ping.to_string())
                                .unwrap_or_else(|| "?".to_string())
                        ),
                        _ => label.to_string(),
                    };
                    let icon_element: AnyElement = match icon {
                        Some(icon) => img(icon)
                            .object_fit(ObjectFit::Contain)
                            .size_full()
                            .into_any_element(),
                        None => svg_icon("icons/instance/servers.svg", 30.0, tokens.text_tertiary),
                    };
                    let row_id = SharedString::from(format!(
                        "server-row-{}-{}",
                        self.instance_uuid, server.key
                    ));
                    let address_for_click = server.address.clone();
                    let index = server.index;
                    let (offset, anim_seq) = match self.move_anim {
                        Some(anim) => {
                            let moved_delta = match anim.direction {
                                MoveDirection::Up => 92.0,
                                MoveDirection::Down => -92.0,
                            };
                            let other = match anim.direction {
                                MoveDirection::Up => Some(anim.index + 1),
                                MoveDirection::Down => anim.index.checked_sub(1),
                            };
                            if anim.index == server.index {
                                (moved_delta, anim.seq)
                            } else if other == Some(server.index) {
                                (-moved_delta, anim.seq)
                            } else {
                                (0.0, 0)
                            }
                        }
                        None => (0.0, 0),
                    };
                    let row = div()
                        .id(row_id)
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .w_full()
                        .min_w(px(0.0))
                        .p(px(12.0))
                        .min_h(px(84.0))
                        .border_1()
                        .border_color(if selected {
                            tokens.accent
                        } else {
                            tokens.border
                        })
                        .rounded(tokens.radius_sm)
                        .bg(if selected {
                            tokens.bg_item_active
                        } else {
                            tokens.bg_card
                        })
                        .cursor_pointer()
                        .hover(|style| style.bg(tokens.bg_item_active).border_color(tokens.accent))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _event: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                let now = Instant::now();
                                let double = this.last_click.take().is_some_and(|(last, at)| {
                                    last == index
                                        && now.duration_since(at) < Duration::from_millis(400)
                                });
                                this.selected_index = Some(index);
                                cx.notify();
                                if double {
                                    this.connect(address_for_click.clone(), window, cx);
                                } else {
                                    this.last_click = Some((index, now));
                                    this.schedule_show(cx);
                                }
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(54.0))
                                .flex_shrink_0()
                                .bg(tokens.bg_sidebar)
                                .rounded(tokens.radius_sm)
                                .overflow_hidden()
                                .text_color(tokens.text_tertiary)
                                .child(icon_element),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    div()
                                        .text_size(px(11.48))
                                        .font(tokens.font(tokens.font_weight_bold))
                                        .text_color(tokens.text_primary)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(server.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.2))
                                        .text_color(tokens.text_secondary)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .opacity(0.45)
                                        .hover(|style| style.opacity(1.0))
                                        .child(server.address.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.2))
                                        .text_color(if online {
                                            tokens.accent
                                        } else {
                                            tokens.text_secondary
                                        })
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(fade_in(
                                            SharedString::from(format!(
                                                "server-row-status-{}-{}",
                                                server.key, small_text
                                            )),
                                            small_text.into_any_element(),
                                        )),
                                ),
                        );
                    if offset != 0.0 {
                        row.with_spring(
                            ElementId::Name(SharedString::from(format!(
                                "server-move-{}-{}",
                                server.index, anim_seq
                            ))),
                            SpringAnimation::new(SpringConfig::new(325.0, 36.0, 1.0))
                                .to(0.0)
                                .from(offset),
                            move |this, value| this.relative().top(px(value)),
                        )
                        .into_any_element()
                    } else {
                        row.into_any_element()
                    }
                })
                .collect();

            let mut list_column = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .min_w(px(0.0))
                .when(narrow, |this| this.w_full())
                .when(!narrow, |this| this.flex_1())
                .children(rows);

            if pages > 1 {
                let prev_disabled = page == 0;
                let next_disabled = page + 1 >= pages;
                let prev = button(&tokens, "servers-page-prev", prev_disabled).child("Anterior");
                let prev = if prev_disabled {
                    prev
                } else {
                    prev.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.page = page.saturating_sub(1);
                            this.schedule_show(cx);
                            cx.notify();
                        }),
                    )
                };
                let next = button(&tokens, "servers-page-next", next_disabled).child("Siguiente");
                let next = if next_disabled {
                    next
                } else {
                    next.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.page = page + 1;
                            this.schedule_show(cx);
                            cx.notify();
                        }),
                    )
                };
                list_column = list_column.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(10.0))
                        .mt(px(8.0))
                        .text_size(px(11.2))
                        .child(prev)
                        .child(format!("{} / {}", page + 1, pages))
                        .child(next),
                );
            }

            let selected = self.selected().cloned();
            let selected_status = selected
                .as_ref()
                .and_then(|server| self.statuses.get(&server.index).cloned());
            let copy_feedback = self.copy_feedback.clone();

            let details: Option<AnyElement> = selected.as_ref().map(|server| {
                let mut panel = div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_w(px(0.0))
                    .when(narrow, |this| this.w_full())
                    .when(!narrow, |this| {
                        this.w(px(320.0)).min_w(px(240.0)).flex_shrink_0()
                    })
                    .h(px(460.0))
                    .p(px(18.0))
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius)
                    .bg(tokens.bg_card)
                    .text_color(tokens.text_primary);
                let edit_disabled = disabled || self.running;
                let edit_button = button(&tokens, "server-edit", edit_disabled)
                    .flex_shrink_0()
                    .px(px(8.0))
                    .py(px(8.0))
                    .child(svg_icon("icons/nav/edit.svg", 14.0, tokens.text_primary));
                let edit_button = if edit_disabled {
                    edit_button
                } else {
                    edit_button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.show_modal(ModalAction::Edit, cx);
                        }),
                    )
                };
                let mut info = div()
                    .id(SharedString::from(format!(
                        "server-details-scroll-{}-{}",
                        self.instance_uuid, server.key
                    )))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .w_full()
                            .min_w(px(0.0))
                            .mb(px(16.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(14.0))
                                    .font(tokens.font(tokens.font_weight_bold))
                                    .text_color(tokens.text_primary)
                                    .child(server.name.clone()),
                            )
                            .child(edit_button),
                    );

                if let Some(status) = selected_status.as_ref()
                    && !status.motd.is_empty()
                {
                    info = info.child(
                        div()
                            .text_size(px(11.9))
                            .line_height(px(17.85))
                            .text_color(tokens.text_primary)
                            .child(status.motd.clone()),
                    );
                }

                let dt = |text: &'static str| {
                    div()
                        .mt(px(12.0))
                        .text_size(px(11.2))
                        .text_color(tokens.text_secondary)
                        .child(text)
                };

                let mut dl = div().flex().flex_col().w_full().min_w(px(0.0));

                let copy_disabled = self.copying;
                let address_for_copy = server.address.clone();
                let copy_button = button(&tokens, "server-copy-ip", copy_disabled)
                    .flex_shrink_0()
                    .child(svg_icon("icons/ui/copy.svg", 15.0, tokens.text_primary))
                    .child("Copiar IP");
                let copy_button = if copy_disabled {
                    copy_button
                } else {
                    copy_button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.copy_address(address_for_copy.clone(), cx);
                        }),
                    )
                };

                let mut address_dd = div()
                    .mt(px(4.0))
                    .text_size(px(11.9))
                    .text_color(tokens.text_primary)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .opacity(0.45)
                                    .hover(|style| style.opacity(1.0))
                                    .child(server.address.clone()),
                            )
                            .child(copy_button),
                    );
                if let Some((address, success)) = copy_feedback.as_ref()
                    && address == &server.address
                {
                    address_dd = address_dd.child(
                        div()
                            .text_size(px(11.2))
                            .line_height(px(16.8))
                            .text_color(if *success {
                                tokens.text_secondary
                            } else {
                                tokens.error
                            })
                            .child(if *success {
                                "IP copiada"
                            } else {
                                "No se pudo copiar la IP al portapapeles."
                            }),
                    );
                }
                dl = dl.child(dt("Dirección")).child(address_dd);
                dl = dl.child(dt("Estado")).child(detail_value(
                    &tokens,
                    status_label(selected_status.as_ref(), self.querying),
                ));
                if let Some(status) = selected_status.as_ref()
                    && status.online
                {
                    dl = dl
                        .child(dt("Jugadores"))
                        .child(detail_value(&tokens, player_count(status)))
                        .child(dt("Ping"))
                        .child(detail_value(
                            &tokens,
                            format!(
                                "{} ms",
                                status
                                    .ping
                                    .map(|ping| ping.to_string())
                                    .unwrap_or_else(|| "?".to_string())
                            ),
                        ));
                    if let Some(version) = status.version.as_ref() {
                        dl = dl
                            .child(dt("Versión del servidor"))
                            .child(detail_value(&tokens, version.clone()));
                    }
                }
                dl = dl
                    .child(dt("Paquetes de recursos del servidor"))
                    .child(detail_value(&tokens, policy_label(server.resource_policy)));
                info = info.child(dl);

                let connect_disabled = disabled || self.running || self.downloading;
                let address_for_connect = server.address.clone();
                let connect_button = button(&tokens, "server-connect", connect_disabled)
                    .flex_1()
                    .w_full()
                    .rounded(px(0.0))
                    .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                    .child(svg_icon("icons/ui/play.svg", 16.0, tokens.text_primary))
                    .child("Conectar");
                let connect_button = if connect_disabled {
                    connect_button
                } else {
                    connect_button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.connect(address_for_connect.clone(), window, cx);
                        }),
                    )
                };

                let up_disabled = disabled || self.running || server.index == 0;
                let up_button = button(&tokens, "server-move-up", up_disabled)
                    .flex_1()
                    .w_full()
                    .px(px(0.0))
                    .rounded(px(0.0))
                    .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                    .child(svg_icon("icons/ui/upload.svg", 14.0, tokens.text_primary));
                let up_index = server.index;
                let up_revision = self.revision.clone();
                let up_button = if up_disabled {
                    up_button
                } else {
                    up_button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.perform(
                                ServerAction::Move {
                                    index: up_index,
                                    direction: MoveDirection::Up,
                                },
                                up_revision.clone(),
                                cx,
                            );
                        }),
                    )
                };

                let down_disabled = disabled
                    || self.running
                    || server.index == self.servers.len().saturating_sub(1);
                let down_button = button(&tokens, "server-move-down", down_disabled)
                    .flex_1()
                    .w_full()
                    .px(px(0.0))
                    .rounded(px(0.0))
                    .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                    .child(svg_icon("icons/ui/download.svg", 14.0, tokens.text_primary));
                let down_index = server.index;
                let down_revision = self.revision.clone();
                let down_button = if down_disabled {
                    down_button
                } else {
                    down_button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.perform(
                                ServerAction::Move {
                                    index: down_index,
                                    direction: MoveDirection::Down,
                                },
                                down_revision.clone(),
                                cx,
                            );
                        }),
                    )
                };

                let delete_disabled = disabled || self.running;
                let delete_button = button(&tokens, "server-delete", delete_disabled)
                    .flex_1()
                    .w_full()
                    .rounded(px(0.0))
                    .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                    .text_color(tokens.error)
                    .child(svg_icon("icons/ui/trash.svg", 14.0, tokens.error))
                    .child("Eliminar");
                let delete_button = if delete_disabled {
                    delete_button
                } else {
                    delete_button.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.show_modal(ModalAction::Delete, cx);
                        }),
                    )
                };

                panel = panel.child(info).child(
                    div()
                        .mt(px(16.0))
                        .flex()
                        .items_stretch()
                        .w_full()
                        .flex_shrink_0()
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .overflow_hidden()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .w(px(40.0))
                                .flex_shrink_0()
                                .child(up_button)
                                .child(div().h(px(1.0)).w_full().bg(tokens.border))
                                .child(down_button),
                        )
                        .child(div().w(px(1.0)).flex_shrink_0().bg(tokens.border))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(connect_button)
                                .child(div().h(px(1.0)).w_full().bg(tokens.border))
                                .child(delete_button),
                        ),
                );
                panel.into_any_element()
            });

            if narrow {
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(20.0))
                    .w_full()
                    .when_some(details, |this, details| this.child(details))
                    .child(list_column)
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_start()
                    .gap(px(20.0))
                    .w_full()
                    .child(list_column)
                    .when_some(details, |this, details| this.child(details))
                    .into_any_element()
            }
        };
        root = root.child(body);

        let modal = if self.modal_open {
            Some(self.render_modal(cx))
        } else {
            None
        };
        div()
            .id("servers-shell")
            .relative()
            .size_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if !this.modal_open
                    || this.working
                    || this.running
                    || event.keystroke.key != "enter"
                    || this.draft_policy_select.read(cx).is_open()
                {
                    return;
                }
                cx.stop_propagation();
                this.submit(cx);
            }))
            .child(root)
            .when_some(modal, |this, modal| this.child(modal))
    }
}

fn fade_in(id: SharedString, content: AnyElement) -> AnyElement {
    div()
        .child(content)
        .with_animation(
            ElementId::Name(id),
            Animation::new(Duration::from_millis(180)),
            |this, delta| {
                let t = delta.clamp(0.0, 1.0);
                this.opacity(1.0 - (1.0 - t) * (1.0 - t))
            },
        )
        .into_any_element()
}

fn button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(9.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_card)
        .text_size(px(11.48))
        .font(tokens.font(tokens.font_weight_normal))
        .text_color(tokens.text_primary)
        .when(disabled, |this| this.opacity(0.45).cursor_not_allowed())
        .when(!disabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(tokens.bg_item_active).border_color(tokens.accent))
        })
}

fn svg_icon(path: &'static str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .path(path)
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

fn detail_value(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    div()
        .mt(px(4.0))
        .text_size(px(11.9))
        .text_color(tokens.text_primary)
        .child(text.into())
}

fn skeleton(tokens: &Tokens, narrow: bool) -> AnyElement {
    let block = tokens.text_secondary.opacity(0.16);
    let rows = (0..6).map(|_| {
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(12.0))
            .min_h(px(84.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .bg(tokens.bg_card)
            .child(
                div()
                    .size(px(54.0))
                    .flex_shrink_0()
                    .rounded(tokens.radius_sm)
                    .bg(block),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(8.0))
                    .min_w(px(0.0))
                    .child(
                        div()
                            .h(px(10.0))
                            .w(relative(0.55))
                            .rounded(tokens.radius_sm)
                            .bg(block),
                    )
                    .child(
                        div()
                            .h(px(8.0))
                            .w(relative(0.34))
                            .rounded(tokens.radius_sm)
                            .bg(block),
                    )
                    .child(
                        div()
                            .h(px(8.0))
                            .w(relative(0.44))
                            .rounded(tokens.radius_sm)
                            .bg(block),
                    ),
            )
            .into_any_element()
    });
    let list = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .min_w(px(0.0))
        .when(narrow, |this| this.w_full())
        .when(!narrow, |this| this.flex_1())
        .children(rows)
        .into_any_element();
    let details = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(18.0))
        .when(narrow, |this| this.w_full())
        .when(!narrow, |this| {
            this.w(px(320.0)).min_w(px(240.0)).flex_shrink_0()
        })
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .bg(tokens.bg_card)
        .child(
            div()
                .h(px(14.0))
                .w(relative(0.5))
                .rounded(tokens.radius_sm)
                .bg(block),
        )
        .children((0..5).map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .h(px(8.0))
                        .w(relative(0.3))
                        .rounded(tokens.radius_sm)
                        .bg(block),
                )
                .child(
                    div()
                        .h(px(10.0))
                        .w(relative(0.72))
                        .rounded(tokens.radius_sm)
                        .bg(block),
                )
        }))
        .into_any_element();
    if narrow {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(20.0))
            .w_full()
            .child(details)
            .child(list)
            .into_any_element()
    } else {
        div()
            .flex()
            .items_start()
            .gap(px(20.0))
            .w_full()
            .child(list)
            .child(details)
            .into_any_element()
    }
}

fn status_label(status: Option<&ServerStatus>, querying: bool) -> &'static str {
    match status {
        Some(status) if status.online => "En línea",
        Some(_) => "Sin respuesta",
        None if querying => "Consultando…",
        None => "Sin consultar",
    }
}

fn player_count(status: &ServerStatus) -> String {
    format!(
        "{} / {}",
        format_count(status.players),
        format_count(status.max_players)
    )
}

fn format_count(value: Option<u32>) -> String {
    let Some(value) = value else {
        return "?".to_string();
    };
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

fn policy_label(policy: ResourcePolicy) -> &'static str {
    match policy {
        ResourcePolicy::Prompt => "Preguntar",
        ResourcePolicy::Enabled => "Aceptar",
        ResourcePolicy::Disabled => "Rechazar",
    }
}

fn policy_str(policy: ResourcePolicy) -> &'static str {
    match policy {
        ResourcePolicy::Prompt => "prompt",
        ResourcePolicy::Enabled => "enabled",
        ResourcePolicy::Disabled => "disabled",
    }
}

fn policy_from_str(value: &str) -> ResourcePolicy {
    match value {
        "enabled" => ResourcePolicy::Enabled,
        "disabled" => ResourcePolicy::Disabled,
        _ => ResourcePolicy::Prompt,
    }
}

fn address_key(address: &str) -> String {
    let mut key = address.trim().to_lowercase();
    if key.ends_with(":25565") && (key.starts_with('[') || key.matches(':').count() == 1) {
        key.truncate(key.len() - 6);
    }
    if key.starts_with('[') && key.ends_with(']') && key.len() >= 2 {
        key = key[1..key.len() - 1].to_string();
    }
    key
}

fn format_error(error: &str) -> String {
    let code = if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(error) {
        parsed
            .get("code")
            .and_then(|value| value.as_str())
            .map(str::to_string)
    } else {
        Some(
            error
                .split_once(':')
                .map(|(code, _)| code)
                .unwrap_or(error)
                .to_string(),
        )
    };
    let detail = error
        .split_once(": ")
        .map(|(_, detail)| detail)
        .unwrap_or("");
    match code.as_deref() {
        Some("SERVERS_READ") => {
            if detail.is_empty() {
                "No se pudo leer servers.dat. El archivo no se ha modificado.".to_string()
            } else {
                format!("No se pudo leer servers.dat. El archivo no se ha modificado. {detail}")
            }
        }
        Some("SERVERS_WRITE") => {
            if detail.is_empty() {
                "No se pudo guardar la lista de servidores.".to_string()
            } else {
                format!("No se pudo guardar la lista de servidores. {detail}")
            }
        }
        Some("SERVERS_INVALID") => {
            "Introduce un nombre y una dirección válidos, con un puerto entre 1 y 65535."
                .to_string()
        }
        Some("SERVERS_CONFLICT") => {
            "La lista de servidores cambió. Cierra el editor y actualiza antes de volver a intentarlo."
                .to_string()
        }
        Some("SERVERS_BUSY") => {
            "Cierra Minecraft y espera a que terminen las operaciones de archivos de la instancia."
                .to_string()
        }
        Some("SERVERS_NOT_FOUND") => "No se encontró la instancia.".to_string(),
        _ => error.to_string(),
    }
}

fn decode_icon(icon: &str) -> Option<Arc<Image>> {
    let encoded = icon.strip_prefix("data:image/png;base64,").unwrap_or(icon);
    let bytes = decode_base64(encoded)?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
