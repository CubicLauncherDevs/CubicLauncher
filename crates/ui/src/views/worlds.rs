use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, AppContext, Context, ElementId, Entity, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ObjectFit,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Transformation, Window, div, img, percentage, px, relative, svg,
};
use tokio::sync::mpsc;

use crate::components::Modal;
use crate::components::input::TextInput;
use crate::components::modal::PixelsOrPercent;
use crate::components::select::{Select, SelectOption};
use crate::services::tasks;
use crate::services::worlds::{self, WorldAction, WorldDto, WorldProgress};
use crate::theme::Tokens;

const PAGE_SIZE: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalAction {
    Rename,
    Delete,
}

#[derive(Clone)]
struct WorldInfo {
    folder: String,
    name: String,
    version: Option<String>,
    game_mode: Option<i32>,
    hardcore: bool,
    last_played: Option<i64>,
    icon: Option<String>,
    metadata_error: bool,
}

impl WorldInfo {
    fn from_dto(world: &WorldDto) -> Self {
        Self {
            folder: world.folder.clone(),
            name: world.name.clone(),
            version: world.version.clone(),
            game_mode: world.game_mode,
            hardcore: world.hardcore,
            last_played: world.last_played,
            icon: world.icon.clone(),
            metadata_error: world.metadata_error,
        }
    }
}

#[derive(Clone)]
struct WorldRef {
    folder: String,
    name: String,
}

enum OpKind {
    Open,
    OpenDatapacks,
    Import,
    Export,
    Duplicate,
    Rename,
    Delete,
    Size(String),
    ResetIcon,
}

enum DialogKind {
    ImportZip,
    ImportFolder,
    Export(String),
}

enum Work {
    Action(WorldAction),
    Dialog(DialogKind),
}

pub struct WorldsView {
    tokens: Tokens,
    instance_uuid: String,
    instance_name: String,
    instance_path: String,
    running: bool,
    worlds: Vec<WorldDto>,
    loading: bool,
    operation: Option<String>,
    progress: WorldProgress,
    error: String,
    notice: String,
    search: Entity<TextInput>,
    search_text: String,
    sort: String,
    sort_select: Entity<Select>,
    filters_open: bool,
    page: usize,
    selected_folder: Option<String>,
    sizes: HashMap<String, u64>,
    modal_open: bool,
    modal_action: ModalAction,
    modal_world: Option<WorldRef>,
    new_name: String,
    rename_input: Entity<TextInput>,
    generation: u64,
}

impl WorldsView {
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
                TextInput::new(cx, tokens, "worlds-search", "Buscar mundos…", "")
                    .bare()
                    .small()
                    .on_change(move |value, _window, cx| {
                        let value = value.to_string();
                        weak.update(cx, |view, cx| {
                            view.search_text = value;
                            view.page = 0;
                            cx.notify();
                        })
                        .ok();
                    })
            })
        };
        let rename_input = {
            let weak = weak.clone();
            let tokens = tokens.clone();
            cx.new(|cx| {
                TextInput::new(cx, tokens, "world-name", "Nombre del mundo", "").on_change(
                    move |value, _window, cx| {
                        let value = truncate_chars(value, 256);
                        weak.update(cx, |view, cx| {
                            view.new_name = value;
                            cx.notify();
                        })
                        .ok();
                    },
                )
            })
        };
        let sort_select = {
            let weak = weak.clone();
            let tokens = tokens.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "worlds-sort",
                    "lastPlayed",
                    vec![
                        SelectOption::new("lastPlayed", "Última partida"),
                        SelectOption::new("name", "Nombre del mundo"),
                    ],
                )
                .trigger_height(px(40.0))
                .trigger_font_size(px(11.48))
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| {
                        view.sort = value;
                        view.page = 0;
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
            worlds: Vec::new(),
            loading: true,
            operation: None,
            progress: WorldProgress { bytes: 0, files: 0 },
            error: String::new(),
            notice: String::new(),
            search,
            search_text: String::new(),
            sort: "lastPlayed".to_string(),
            sort_select,
            filters_open: true,
            page: 0,
            selected_folder: None,
            sizes: HashMap::new(),
            modal_open: false,
            modal_action: ModalAction::Rename,
            modal_world: None,
            new_name: String::new(),
            rename_input,
            generation: 0,
        };
        view.load(cx);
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
        self.worlds.clear();
        self.loading = true;
        self.operation = None;
        self.progress = WorldProgress { bytes: 0, files: 0 };
        self.error.clear();
        self.notice.clear();
        self.search_text.clear();
        self.page = 0;
        self.selected_folder = None;
        self.sizes.clear();
        self.modal_open = false;
        self.modal_action = ModalAction::Rename;
        self.modal_world = None;
        self.new_name.clear();
        self.search.update(cx, |input, cx| input.set_value("", cx));
        self.rename_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.sync_rename_disabled(cx);
        cx.notify();
        self.load(cx);
    }

    pub fn set_running(&mut self, running: bool, cx: &mut Context<Self>) {
        if self.running == running {
            return;
        }
        let was_running = self.running;
        self.running = running;
        cx.notify();
        if (was_running && !running) || (!was_running && running && self.worlds.is_empty()) {
            self.load(cx);
        }
    }

    fn disabled(&self) -> bool {
        self.loading || self.operation.is_some()
    }

    fn sync_rename_disabled(&mut self, cx: &mut Context<Self>) {
        let disabled = self.operation.is_some();
        self.rename_input
            .update(cx, |input, cx| input.set_disabled(disabled, cx));
    }

    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.load_inner(false, cx);
    }

    fn load_inner(&mut self, finish_operation: bool, cx: &mut Context<Self>) {
        let token = self.next_generation();
        self.loading = true;
        self.error.clear();
        cx.notify();
        let path = self.instance_path.clone();
        let handle = tasks::spawn_blocking(move || worlds::list_worlds(Path::new(&path)));
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |view, cx| {
                if token != view.generation {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(list)) => {
                        if finish_operation {
                            view.operation = None;
                            view.sync_rename_disabled(cx);
                        }
                        view.worlds = list;
                        let selected_valid =
                            view.selected_folder.as_ref().is_some_and(|selected| {
                                view.worlds.iter().any(|w| &w.folder == selected)
                            });
                        if !selected_valid {
                            view.selected_folder = view.worlds.first().map(|w| w.folder.clone());
                        }
                        let max_page = view.worlds.len().div_ceil(PAGE_SIZE).saturating_sub(1);
                        view.page = view.page.min(max_page);
                        if finish_operation {
                            view.notice = "Operación completada.".to_string();
                        }
                    }
                    Ok(Err(error)) => {
                        view.error = error;
                        if finish_operation {
                            view.operation = None;
                            view.sync_rename_disabled(cx);
                        }
                    }
                    Err(error) => {
                        view.error = error.to_string();
                        if finish_operation {
                            view.operation = None;
                            view.sync_rename_disabled(cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn filtered_worlds(&self) -> Vec<&WorldDto> {
        let query = self.search_text.trim().to_lowercase();
        let mut filtered: Vec<&WorldDto> = self
            .worlds
            .iter()
            .filter(|world| {
                format!("{} {}", world.name, world.folder)
                    .to_lowercase()
                    .contains(query.as_str())
            })
            .collect();
        if self.sort == "name" {
            filtered.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.folder.to_lowercase().cmp(&b.folder.to_lowercase()))
            });
        } else {
            filtered.sort_by(|a, b| {
                b.last_played
                    .unwrap_or(0)
                    .cmp(&a.last_played.unwrap_or(0))
                    .then_with(|| a.folder.to_lowercase().cmp(&b.folder.to_lowercase()))
            });
        }
        filtered
    }

    fn begin_operation(&mut self, label: &str, cx: &mut Context<Self>) {
        self.operation = Some(label.to_string());
        self.error.clear();
        self.notice.clear();
        self.progress = WorldProgress { bytes: 0, files: 0 };
        self.sync_rename_disabled(cx);
        cx.notify();
    }

    fn run_operation(&mut self, label: &str, kind: OpKind, work: Work, cx: &mut Context<Self>) {
        if self.disabled() {
            return;
        }
        let token = self.next_generation();
        self.begin_operation(label, cx);
        let path = self.instance_path.clone();
        let (tx, mut rx) = mpsc::unbounded_channel::<WorldProgress>();
        let handle = tasks::spawn_blocking(move || {
            let mut on_progress = |event: WorldProgress| {
                let _ = tx.send(event);
            };
            let action = match work {
                Work::Action(action) => action,
                Work::Dialog(dialog) => match dialog {
                    DialogKind::ImportZip => {
                        let Some(picked) = rfd::FileDialog::new()
                            .set_title("Importar ZIP")
                            .add_filter("ZIP", &["zip"])
                            .pick_file()
                        else {
                            return None;
                        };
                        WorldAction::Import {
                            path: picked.to_string_lossy().into_owned(),
                        }
                    }
                    DialogKind::ImportFolder => {
                        let Some(picked) = rfd::FileDialog::new()
                            .set_title("Importar carpeta")
                            .pick_folder()
                        else {
                            return None;
                        };
                        WorldAction::Import {
                            path: picked.to_string_lossy().into_owned(),
                        }
                    }
                    DialogKind::Export(folder) => {
                        let Some(picked) = rfd::FileDialog::new()
                            .set_title("Exportar ZIP")
                            .set_file_name(format!("{folder}.zip"))
                            .add_filter("ZIP", &["zip"])
                            .save_file()
                        else {
                            return None;
                        };
                        WorldAction::Export {
                            folder,
                            path: picked.to_string_lossy().into_owned(),
                        }
                    }
                },
            };
            Some(worlds::execute_action(
                Path::new(&path),
                action,
                &mut on_progress,
            ))
        });
        cx.spawn(async move |this, cx| {
            while let Some(event) = rx.recv().await {
                this.update(cx, |view, cx| {
                    if view.generation == token && view.operation.is_some() {
                        view.progress = event;
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = handle.await;
            this.update(cx, |view, cx| {
                if view.generation != token {
                    return;
                }
                match result {
                    Ok(Some(Ok(world_result))) => match kind {
                        OpKind::Open | OpKind::OpenDatapacks => {
                            view.operation = None;
                            view.sync_rename_disabled(cx);
                            cx.notify();
                        }
                        OpKind::Export => {
                            view.operation = None;
                            view.sync_rename_disabled(cx);
                            view.notice = "Operación completada.".to_string();
                            cx.notify();
                        }
                        OpKind::Size(folder) => {
                            if let Some(size) = world_result.size {
                                view.sizes.insert(folder, size);
                            }
                            view.operation = None;
                            view.sync_rename_disabled(cx);
                            view.notice = "Operación completada.".to_string();
                            cx.notify();
                        }
                        OpKind::Import
                        | OpKind::Duplicate
                        | OpKind::Rename
                        | OpKind::Delete
                        | OpKind::ResetIcon => {
                            if let Some(folder) = world_result.folder {
                                view.selected_folder = Some(folder);
                            }
                            view.sizes.clear();
                            view.modal_open = false;
                            view.modal_world = None;
                            view.load_inner(true, cx);
                        }
                    },
                    Ok(Some(Err(error))) => {
                        view.operation = None;
                        view.sync_rename_disabled(cx);
                        view.error = error;
                        cx.notify();
                    }
                    Ok(None) => {
                        view.operation = None;
                        view.sync_rename_disabled(cx);
                        cx.notify();
                    }
                    Err(error) => {
                        view.operation = None;
                        view.sync_rename_disabled(cx);
                        view.error = error.to_string();
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn perform(&mut self, label: &str, kind: OpKind, action: WorldAction, cx: &mut Context<Self>) {
        self.run_operation(label, kind, Work::Action(action), cx);
    }

    fn perform_dialog(
        &mut self,
        label: &str,
        kind: OpKind,
        dialog: DialogKind,
        cx: &mut Context<Self>,
    ) {
        self.run_operation(label, kind, Work::Dialog(dialog), cx);
    }

    fn import_world(&mut self, directory: bool, cx: &mut Context<Self>) {
        if self.disabled() || self.running {
            return;
        }
        if directory {
            self.perform_dialog(
                "Importando mundo…",
                OpKind::Import,
                DialogKind::ImportFolder,
                cx,
            );
        } else {
            self.perform_dialog(
                "Importando mundo…",
                OpKind::Import,
                DialogKind::ImportZip,
                cx,
            );
        }
    }

    fn export_world(&mut self, folder: String, cx: &mut Context<Self>) {
        if self.disabled() || self.running {
            return;
        }
        self.perform_dialog(
            "Exportando mundo…",
            OpKind::Export,
            DialogKind::Export(folder),
            cx,
        );
    }

    fn show_modal(&mut self, action: ModalAction, world: WorldRef, cx: &mut Context<Self>) {
        if self.disabled() || self.running {
            return;
        }
        self.modal_action = action;
        self.new_name = world.name.clone();
        self.modal_world = Some(world);
        let name = self.new_name.clone();
        self.rename_input
            .update(cx, |input, cx| input.set_value(name, cx));
        self.sync_rename_disabled(cx);
        self.modal_open = true;
        cx.notify();
    }

    fn submit_modal(&mut self, cx: &mut Context<Self>) {
        if self.disabled() || self.running {
            return;
        }
        let Some(world) = self.modal_world.clone() else {
            return;
        };
        match self.modal_action {
            ModalAction::Rename => {
                if self.new_name.trim().is_empty() {
                    return;
                }
                self.perform(
                    "Renombrar",
                    OpKind::Rename,
                    WorldAction::Rename {
                        folder: world.folder,
                        name: self.new_name.clone(),
                    },
                    cx,
                );
            }
            ModalAction::Delete => {
                self.perform(
                    "Eliminar",
                    OpKind::Delete,
                    WorldAction::Delete {
                        folder: world.folder,
                    },
                    cx,
                );
            }
        }
    }

    fn render_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let tokens = self.tokens.clone();
        let action = self.modal_action;
        let working = self.operation.is_some();
        let running = self.running;
        let disabled = self.disabled();
        let title = match action {
            ModalAction::Rename => "Renombrar",
            ModalAction::Delete => "Eliminar",
        };
        let weak = cx.weak_entity();
        let modal = Modal::new("worlds-modal")
            .title(title)
            .width(PixelsOrPercent::Pixels(px(460.0)))
            .close_disabled(working)
            .on_close(move |_window, cx| {
                weak.update(cx, |view, cx| {
                    if view.operation.is_none() {
                        view.modal_open = false;
                        view.modal_world = None;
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

        if action == ModalAction::Rename {
            let name_input = div()
                .w_full()
                .min_w(px(0.0))
                .when(working, |this| this.opacity(0.5))
                .child(self.rename_input.clone());
            form = form
                .child(
                    div()
                        .text_size(px(11.9))
                        .text_color(tokens.text_primary)
                        .child("Nombre del mundo"),
                )
                .child(name_input)
                .child(
                    div()
                        .text_size(px(11.2))
                        .line_height(px(16.8))
                        .text_color(tokens.text_secondary)
                        .child(
                            "Cambia el nombre que aparece en Minecraft. La carpeta conserva su nombre.",
                        ),
                );
        } else {
            let name = self
                .modal_world
                .as_ref()
                .map(|world| world.name.as_str())
                .unwrap_or("");
            let folder = self
                .modal_world
                .as_ref()
                .map(|world| world.folder.as_str())
                .unwrap_or("");
            form = form.child(
                div()
                    .w_full()
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .text_color(tokens.text_primary)
                    .child(format!(
                        "¿Eliminar «{name}» (carpeta: {folder}) y todos sus archivos? Esta acción no se puede deshacer."
                    )),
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
        let cancel = button(&tokens, "worlds-modal-cancel", cancel_disabled).child("Cancelar");
        let cancel = if cancel_disabled {
            cancel
        } else {
            cancel.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    if this.operation.is_none() {
                        this.modal_open = false;
                        this.modal_world = None;
                        cx.notify();
                    }
                }),
            )
        };

        let submit_disabled = disabled
            || running
            || (action == ModalAction::Rename && self.new_name.trim().is_empty());
        let submit_label = self.operation.clone().unwrap_or_else(|| title.to_string());
        let mut submit =
            button(&tokens, "worlds-modal-submit", submit_disabled).child(submit_label);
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
                    this.submit_modal(cx);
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

impl Render for WorldsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let narrow = f32::from(window.viewport_size().width) < 700.0;
        let disabled = self.disabled();
        let running = self.running;
        let uuid = self.instance_uuid.clone();

        let import_zip_disabled = disabled || running;
        let import_zip = button(
            &tokens,
            format!("worlds-import-zip-{uuid}"),
            import_zip_disabled,
        )
        .child("Importar ZIP");
        let import_zip = if import_zip_disabled {
            import_zip
        } else {
            import_zip.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.import_world(false, cx);
                }),
            )
        };

        let import_folder = button(
            &tokens,
            format!("worlds-import-folder-{uuid}"),
            import_zip_disabled,
        )
        .child("Importar carpeta");
        let import_folder = if import_zip_disabled {
            import_folder
        } else {
            import_folder.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.import_world(true, cx);
                }),
            )
        };

        let open_saves =
            button(&tokens, format!("worlds-open-saves-{uuid}"), disabled).child("Abrir saves");
        let open_saves = if disabled {
            open_saves
        } else {
            open_saves.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.perform(
                        "Abrir carpeta",
                        OpKind::Open,
                        WorldAction::Open { folder: None },
                        cx,
                    );
                }),
            )
        };

        let refresh =
            button(&tokens, format!("worlds-refresh-{uuid}"), disabled).child("Actualizar");
        let refresh = if disabled {
            refresh
        } else {
            refresh.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.sizes.clear();
                    this.load(cx);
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
                        "icons/instance/worlds.svg",
                        22.0,
                        tokens.text_primary,
                    ))
                    .child("Mundos")
                    .child(
                        div()
                            .text_size(px(11.9))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_tertiary)
                            .child(self.worlds.len().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(import_zip)
                    .child(import_folder)
                    .child(open_saves)
                    .child(refresh),
            );

        let mut root = div()
            .id(SharedString::from(format!("worlds-view-{uuid}")))
            .aria_label(format!("Mundos · {}", self.instance_name))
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

        if running {
            root = root.child(
                div()
                    .w_full()
                    .text_size(px(11.2))
                    .line_height(px(16.8))
                    .text_color(tokens.text_secondary)
                    .child("Cierra Minecraft para importar, exportar o modificar sus mundos."),
            );
        }
        if !self.error.is_empty() {
            root = root.child(
                div()
                    .w_full()
                    .line_height(px(21.0))
                    .text_color(tokens.error)
                    .child(self.error.clone()),
            );
        }
        if let Some(operation) = self.operation.clone() {
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .text_size(px(11.48))
                    .child(
                        div()
                            .relative()
                            .w(px(120.0))
                            .h(px(6.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.bg_input)
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .top(px(0.0))
                                    .left(px(0.0))
                                    .h_full()
                                    .w(relative(0.35))
                                    .rounded(tokens.radius_sm)
                                    .bg(tokens.accent),
                            ),
                    )
                    .child(format!(
                        "{} · {} · {} archivos",
                        operation,
                        format_bytes(self.progress.bytes),
                        self.progress.files
                    )),
            );
        } else if !self.notice.is_empty() {
            root = root.child(
                div()
                    .w_full()
                    .text_size(px(11.2))
                    .line_height(px(16.8))
                    .text_color(tokens.text_secondary)
                    .child(self.notice.clone()),
            );
        }

        let filter_active = !self.search_text.trim().is_empty() || self.sort != "lastPlayed";
        let toggle_color = if filter_active {
            tokens.accent
        } else {
            tokens.text_secondary
        };
        let chevron = svg()
            .path("icons/ui/chevron-down.svg")
            .size(px(16.0))
            .text_color(toggle_color);
        let filters_open = self.filters_open;
        let chevron = chevron.with_animation(
            ElementId::Name(SharedString::from(format!("worlds-filter-chevron-{uuid}"))),
            Animation::new(Duration::from_millis(150)),
            move |this, delta| {
                let (start, end) = if filters_open { (0.0, 0.5) } else { (0.5, 0.0) };
                let angle = start + (end - start) * delta.clamp(0.0, 1.0);
                this.with_transformation(Transformation::rotate(percentage(angle)))
            },
        );
        let mut filter_panel = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w(px(0.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius)
            .bg(tokens.bg_card)
            .overflow_hidden()
            .child(
                div()
                    .id(SharedString::from(format!("worlds-filters-toggle-{uuid}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .w_full()
                    .px(px(14.0))
                    .py(px(12.0))
                    .cursor_pointer()
                    .text_size(px(11.48))
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(toggle_color)
                    .when(filter_active, |this| this.bg(tokens.accent.opacity(0.08)))
                    .hover(|style| style.bg(tokens.bg_item_active))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.filters_open = !this.filters_open;
                            cx.notify();
                        }),
                    )
                    .child("Filtros")
                    .child(chevron),
            );

        if self.filters_open {
            let clear_enabled = !self.search_text.is_empty();
            let clear_button = div()
                .id(SharedString::from(format!("worlds-search-clear-{uuid}")))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .p(px(6.0))
                .rounded(tokens.radius_sm)
                .text_color(tokens.text_secondary)
                .when(clear_enabled, |this| {
                    this.cursor_pointer().hover(|style| {
                        style
                            .bg(tokens.surface_hover)
                            .text_color(tokens.text_primary)
                    })
                })
                .when(!clear_enabled, |this| this.opacity(0.45))
                .when(clear_enabled, |this| {
                    this.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.search_text.clear();
                            this.page = 0;
                            this.search.update(cx, |input, cx| input.set_value("", cx));
                            cx.notify();
                        }),
                    )
                })
                .child(svg_icon("icons/ui/close.svg", 14.0, tokens.text_secondary));

            let search_field = div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_1()
                .min_w(px(220.0))
                .min_h(px(40.0))
                .pl(px(12.0))
                .pr(px(10.0))
                .bg(tokens.bg_input)
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius_sm)
                .text_color(tokens.text_tertiary)
                .hover(|style| style.border_color(tokens.accent))
                .child(svg_icon("icons/ui/search.svg", 16.0, tokens.text_tertiary))
                .child(div().flex_1().min_w(px(0.0)).child(self.search.clone()))
                .child(clear_button);

            let sort_field = div()
                .w(px(200.0))
                .min_w(px(160.0))
                .flex_shrink_0()
                .child(self.sort_select.clone());

            filter_panel = filter_panel.child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(10.0))
                    .w_full()
                    .px(px(14.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(tokens.border)
                    .child(search_field)
                    .child(sort_field),
            );
        }
        root = root.child(filter_panel);

        let total_worlds = self.worlds.len();
        let filtered = self.filtered_worlds();
        let pages = filtered.len().div_ceil(PAGE_SIZE).max(1);
        let page = self.page.min(pages.saturating_sub(1));
        let visible: Vec<WorldInfo> = filtered
            .iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .map(|world| WorldInfo::from_dto(world))
            .collect();
        let filtered_empty = filtered.is_empty();
        let selected: Option<WorldInfo> = self.selected_folder.as_ref().and_then(|folder| {
            self.worlds
                .iter()
                .find(|world| &world.folder == folder)
                .map(WorldInfo::from_dto)
        });

        let body: AnyElement = if self.loading && total_worlds == 0 {
            skeleton(&tokens, narrow)
        } else if filtered_empty {
            div()
                .w_full()
                .py(px(56.0))
                .px(px(20.0))
                .text_center()
                .text_size(px(14.0))
                .text_color(tokens.text_secondary)
                .child(if total_worlds > 0 {
                    "No hay mundos que coincidan con la búsqueda."
                } else {
                    "Esta instancia todavía no tiene mundos. Juega una partida o importa un mundo desde una carpeta o un ZIP."
                })
                .into_any_element()
        } else {
            let rows: Vec<AnyElement> = visible
                .into_iter()
                .map(|world| {
                    let is_selected = self.selected_folder.as_ref() == Some(&world.folder);
                    let icon: AnyElement = match world.icon.as_ref() {
                        Some(path) => img(PathBuf::from(path))
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0))
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        None => svg_icon("icons/instance/worlds.svg", 28.0, tokens.text_tertiary),
                    };
                    let folder_for_click = world.folder.clone();
                    let row = div()
                        .id(SharedString::from(format!(
                            "world-row-{}-{}",
                            self.instance_uuid, world.folder
                        )))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .w_full()
                        .min_w(px(0.0))
                        .p(px(12.0))
                        .min_h(px(84.0))
                        .border_1()
                        .border_color(if is_selected {
                            tokens.accent
                        } else {
                            tokens.border
                        })
                        .rounded(tokens.radius_sm)
                        .bg(if is_selected {
                            tokens.bg_item_active
                        } else {
                            tokens.bg_card
                        })
                        .cursor_pointer()
                        .hover(|style| style.bg(tokens.bg_item_active).border_color(tokens.accent))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                                cx.stop_propagation();
                                this.selected_folder = Some(folder_for_click.clone());
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .relative()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(54.0))
                                .flex_shrink_0()
                                .bg(tokens.bg_sidebar)
                                .rounded(tokens.radius_sm)
                                .overflow_hidden()
                                .text_color(tokens.text_tertiary)
                                .child(svg_icon(
                                    "icons/instance/worlds.svg",
                                    28.0,
                                    tokens.text_tertiary,
                                ))
                                .when(world.icon.is_some(), |this| this.child(icon)),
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
                                        .child(world.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.2))
                                        .text_color(tokens.text_secondary)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(world.folder.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.2))
                                        .text_color(tokens.text_secondary)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(format!(
                                            "{} · {}",
                                            world.version.as_deref().unwrap_or("Desconocido"),
                                            game_mode_label(world.game_mode, world.hardcore)
                                        )),
                                ),
                        )
                        .when(world.metadata_error, |this| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(tokens.border)
                                    .rounded(tokens.radius_pill)
                                    .text_size(px(11.48))
                                    .text_color(tokens.text_secondary)
                                    .child("!"),
                            )
                        });
                    row.into_any_element()
                })
                .collect();

            let mut list_column = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .min_w(px(0.0))
                .when(narrow, |this| this.w_full())
                .when(!narrow, |this| this.flex_1().min_w(px(240.0)))
                .children(rows);

            if pages > 1 {
                let prev_disabled = page == 0;
                let next_disabled = page + 1 >= pages;
                let prev = button(&tokens, format!("worlds-page-prev-{uuid}"), prev_disabled)
                    .child("Anterior");
                let prev = if prev_disabled {
                    prev
                } else {
                    prev.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.page = page.saturating_sub(1);
                            cx.notify();
                        }),
                    )
                };
                let next = button(&tokens, format!("worlds-page-next-{uuid}"), next_disabled)
                    .child("Siguiente");
                let next = if next_disabled {
                    next
                } else {
                    next.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.page = page + 1;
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

            let details: Option<AnyElement> = selected.map(|world| {
                let mut panel = div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_w(px(0.0))
                    .when(narrow, |this| this.w_full())
                    .when(!narrow, |this| {
                        this.w(px(320.0)).min_w(px(240.0)).flex_shrink_0()
                    })
                    .p(px(18.0))
                    .border_1()
                    .border_color(tokens.border)
                    .rounded(tokens.radius)
                    .bg(tokens.bg_card)
                    .text_color(tokens.text_primary)
                    .child(
                        div()
                            .mb(px(16.0))
                            .min_w(px(0.0))
                            .whitespace_normal()
                            .text_size(px(14.0))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_primary)
                            .child(world.name.clone()),
                    );

                let dt = |text: &'static str| {
                    div()
                        .mt(px(12.0))
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(11.2))
                        .text_color(tokens.text_secondary)
                        .child(text)
                };
                let size_label = match self.sizes.get(&world.folder) {
                    Some(size) => format_bytes(*size),
                    None => "Sin calcular".to_string(),
                };
                let dl = div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_w(px(0.0))
                    .child(dt("Carpeta"))
                    .child(detail_value(&tokens, world.folder.clone()))
                    .child(dt("Versión de Minecraft"))
                    .child(detail_value(
                        &tokens,
                        world.version.clone().unwrap_or_else(|| "Desconocido".to_string()),
                    ))
                    .child(dt("Modo de juego"))
                    .child(detail_value(
                        &tokens,
                        game_mode_label(world.game_mode, world.hardcore),
                    ))
                    .child(dt("Última partida"))
                    .child(detail_value(&tokens, last_played_label(world.last_played)))
                    .child(dt("Tamaño"))
                    .child(detail_value(&tokens, size_label));
                panel = panel.child(dl);

                if world.metadata_error {
                    panel = panel.child(
                        div()
                            .mt(px(14.0))
                            .text_size(px(11.2))
                            .line_height(px(16.8))
                            .text_color(tokens.text_secondary)
                            .child("No se pudo leer level.dat. Se muestran los datos de level.dat_old si están disponibles. Puedes abrir la carpeta o exportar el mundo para revisarlo."),
                    );
                }

                let folder = world.folder.clone();

                let open_disabled = disabled;
                let open_btn = button(&tokens, format!("worlds-action-open-{uuid}"), open_disabled)
                    .w_full()
                    .child("Abrir carpeta");
                let open_btn = if open_disabled {
                    open_btn
                } else {
                    let folder = folder.clone();
                    open_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.perform(
                                "Abrir carpeta",
                                OpKind::Open,
                                WorldAction::Open {
                                    folder: Some(folder.clone()),
                                },
                                cx,
                            );
                        }),
                    )
                };

                let size_disabled = disabled || running;
                let size_btn =
                    button(&tokens, format!("worlds-action-size-{uuid}"), size_disabled)
                        .w_full()
                        .child("Calcular tamaño");
                let size_btn = if size_disabled {
                    size_btn
                } else {
                    let folder = folder.clone();
                    size_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            let folder = folder.clone();
                            this.perform(
                                "Calculando tamaño…",
                                OpKind::Size(folder.clone()),
                                WorldAction::Size { folder },
                                cx,
                            );
                        }),
                    )
                };

                let export_disabled = disabled || running;
                let export_btn =
                    button(&tokens, format!("worlds-action-export-{uuid}"), export_disabled)
                        .w_full()
                        .child("Exportar ZIP");
                let export_btn = if export_disabled {
                    export_btn
                } else {
                    let folder = folder.clone();
                    export_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.export_world(folder.clone(), cx);
                        }),
                    )
                };

                let duplicate_disabled = disabled || running;
                let duplicate_btn = button(
                    &tokens,
                    format!("worlds-action-duplicate-{uuid}"),
                    duplicate_disabled,
                )
                .w_full()
                .child("Duplicar");
                let duplicate_btn = if duplicate_disabled {
                    duplicate_btn
                } else {
                    let folder = folder.clone();
                    duplicate_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.perform(
                                "Duplicando mundo…",
                                OpKind::Duplicate,
                                WorldAction::Duplicate {
                                    folder: folder.clone(),
                                },
                                cx,
                            );
                        }),
                    )
                };

                let rename_disabled = disabled || running || world.metadata_error;
                let rename_btn =
                    button(&tokens, format!("worlds-action-rename-{uuid}"), rename_disabled)
                        .w_full()
                        .child("Renombrar");
                let rename_btn = if rename_disabled {
                    rename_btn
                } else {
                    let world_ref = WorldRef {
                        folder: folder.clone(),
                        name: world.name.clone(),
                    };
                    rename_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.show_modal(ModalAction::Rename, world_ref.clone(), cx);
                        }),
                    )
                };

                let datapacks_disabled = disabled || running;
                let datapacks_btn = button(
                    &tokens,
                    format!("worlds-action-datapacks-{uuid}"),
                    datapacks_disabled,
                )
                .w_full()
                .child("Abrir datapacks");
                let datapacks_btn = if datapacks_disabled {
                    datapacks_btn
                } else {
                    let folder = folder.clone();
                    datapacks_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.perform(
                                "Abriendo datapacks…",
                                OpKind::OpenDatapacks,
                                WorldAction::OpenDatapacks {
                                    folder: folder.clone(),
                                },
                                cx,
                            );
                        }),
                    )
                };

                let reset_disabled = disabled || running;
                let reset_btn = button(
                    &tokens,
                    format!("worlds-action-reset-icon-{uuid}"),
                    reset_disabled,
                )
                .w_full()
                .child("Restablecer icono");
                let reset_btn = if reset_disabled {
                    reset_btn
                } else {
                    let folder = folder.clone();
                    reset_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.perform(
                                "Restableciendo icono…",
                                OpKind::ResetIcon,
                                WorldAction::ResetIcon {
                                    folder: folder.clone(),
                                },
                                cx,
                            );
                        }),
                    )
                };

                let delete_disabled = disabled || running;
                let delete_btn =
                    button(&tokens, format!("worlds-action-delete-{uuid}"), delete_disabled)
                        .w_full()
                        .text_color(tokens.error)
                        .child("Eliminar");
                let delete_btn = if delete_disabled {
                    delete_btn
                } else {
                    let world_ref = WorldRef {
                        folder: folder.clone(),
                        name: world.name.clone(),
                    };
                    delete_btn.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.show_modal(ModalAction::Delete, world_ref.clone(), cx);
                        }),
                    )
                };

                panel = panel.child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap(px(8.0))
                        .mt(px(20.0))
                        .w_full()
                        .child(open_btn)
                        .child(size_btn)
                        .child(export_btn)
                        .child(duplicate_btn)
                        .child(rename_btn)
                        .child(datapacks_btn)
                        .child(reset_btn)
                        .child(delete_btn),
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
            .id("worlds-shell")
            .relative()
            .size_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if !this.modal_open
                    || this.operation.is_some()
                    || this.running
                    || event.keystroke.key != "enter"
                    || this.sort_select.read(cx).is_open()
                {
                    return;
                }
                cx.stop_propagation();
                this.submit_modal(cx);
            }))
            .child(root)
            .when_some(modal, |this, modal| this.child(modal))
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn format_bytes(bytes: u64) -> String {
    let value = bytes as f64;
    let unit = ((value.max(1.0).log2() / 10.0).floor() as usize).min(4);
    let scaled = value / 1024f64.powi(unit as i32);
    let rounded = (scaled * 10.0).round() / 10.0;
    let number = if (rounded - rounded.round()).abs() < f64::EPSILON {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    };
    format!("{number} {}", ["B", "KiB", "MiB", "GiB", "TiB"][unit])
}

fn last_played_label(last_played: Option<i64>) -> String {
    match last_played {
        Some(ms) if ms > 0 => chrono::DateTime::from_timestamp_millis(ms)
            .map(|dt| {
                dt.with_timezone(&chrono::Local)
                    .format("%d/%m/%Y %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "Desconocido".to_string()),
        _ => "Desconocido".to_string(),
    }
}

fn game_mode_label(game_mode: Option<i32>, hardcore: bool) -> &'static str {
    if hardcore {
        return "Extremo";
    }
    match game_mode {
        Some(0) => "Supervivencia",
        Some(1) => "Creativo",
        Some(2) => "Aventura",
        Some(3) => "Espectador",
        _ => "Desconocido",
    }
}

fn detail_value(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    div()
        .mt(px(4.0))
        .min_w(px(0.0))
        .whitespace_normal()
        .text_size(px(11.9))
        .text_color(tokens.text_primary)
        .child(text.into())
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
        .gap(px(14.0))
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
                .gap(px(6.0))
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
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(8.0))
                .mt(px(4.0))
                .w_full()
                .children((0..2).map(|_| div().h(px(32.0)).rounded(tokens.radius_sm).bg(block))),
        )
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
