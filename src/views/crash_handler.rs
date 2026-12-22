use std::path::PathBuf;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, ClipboardItem, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};

use crate::components::textarea::TextArea;
use crate::components::{Button, ButtonVariant, Collapsible};
use crate::services::crash_report::{self, CrashKind, Incident};
use crate::services::i18n;
use crate::theme::Tokens;

pub struct CrashHandlerView {
    tokens: Tokens,
    report: Incident,
    report_path: Option<PathBuf>,
    loop_count: usize,
    details_open: bool,
    details_height: f32,
    details_area: Entity<TextArea>,
    show_github_preview: bool,
    github_title: String,
    github_body: String,
    github_url: String,
    github_truncated: bool,
    feedback: Option<String>,
    feedback_gen: u64,
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        text.chars().take(max).collect()
    }
}

fn first_line(text: &str) -> String {
    truncate_chars(text.lines().next().unwrap_or(text), 180)
}

fn format_uptime(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m {:02}s", secs / 60, secs % 60)
    }
}

fn stage_label(stage: &str) -> String {
    let key = match stage {
        "startup" => "crashHandler.stageStartup",
        "settings" => "crashHandler.stageSettings",
        "theme" => "crashHandler.stageTheme",
        "gpui" => "crashHandler.stageGpu",
        "main-window" => "crashHandler.stageWindow",
        "running" => "crashHandler.stageRunning",
        _ => "crashHandler.stageUnknown",
    };
    i18n::t(key)
}

fn github_title_for(report: &Incident) -> String {
    let phrase = match report.kind {
        CrashKind::Native => i18n::t("crashHandler.ghTitleNative"),
        CrashKind::Gpu => i18n::t("crashHandler.ghTitleGpu"),
        CrashKind::Panic
            if matches!(
                report.stage.as_str(),
                "startup" | "settings" | "theme" | "gpui" | "main-window"
            ) =>
        {
            i18n::t("crashHandler.ghTitleInit")
        }
        CrashKind::Panic => i18n::t("crashHandler.ghTitleRuntime"),
    };
    crash_report::github_title(&phrase, "")
}

fn github_body_for(report: &Incident, truncated: bool) -> String {
    let message = truncate_chars(&report.message, 2_000);
    format!(
        "## {}\n\n{}\n\n## {}\n\n- {}: {}\n- {}: {}\n- {}: {} ({})\n- {}: {}\n- {}: {}\n\n## {}\n\n1.\n2.\n3.\n\n## {}\n\n{}\n{}\n\n## {}\n\n{}\n",
        i18n::t("crashHandler.ghDescriptionHeading"),
        i18n::t("crashHandler.ghIntro"),
        i18n::t("crashHandler.ghSystemHeading"),
        i18n::t("crashHandler.versionLabel"),
        report.version,
        i18n::t("crashHandler.commitLabel"),
        report.commit,
        i18n::t("crashHandler.osLabel"),
        report.os,
        report.arch,
        i18n::t("crashHandler.timeLabel"),
        report.occurred_at,
        i18n::t("crashHandler.uptimeLabel"),
        format_uptime(report.uptime_secs),
        i18n::t("crashHandler.ghStepsHeading"),
        i18n::t("crashHandler.ghErrorHeading"),
        message,
        if truncated {
            format!("\n{}\n", i18n::t("crashHandler.ghTruncatedNote"))
        } else {
            String::new()
        },
        i18n::t("crashHandler.ghAdditionalHeading"),
        i18n::t("crashHandler.ghAttachNote"),
    )
}

impl CrashHandlerView {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        report: Incident,
        report_path: Option<PathBuf>,
        loop_count: usize,
    ) -> Self {
        let txt = crash_report::render_txt(&report);
        let details_area = cx.new(|cx| {
            TextArea::new(cx, tokens, "crash-details", "", txt)
                .height(150.0)
                .read_only(true)
        });
        let mut title = github_title_for(&report);
        let mut body = github_body_for(&report, false);
        let note = i18n::t("crashHandler.ghTruncatedNote");
        let (url, truncated) = crash_report::build_github_url(&title, &body, &note);
        if truncated {
            body = github_body_for(&report, true);
            let (url2, _) = crash_report::build_github_url(&title, &body, &note);
            title = truncate_chars(&title, crash_report::GITHUB_TITLE_MAX);
            return Self {
                tokens,
                report,
                report_path,
                loop_count,
                details_open: false,
                details_height: 220.0,
                details_area,
                show_github_preview: false,
                github_title: title,
                github_body: body,
                github_url: url2,
                github_truncated: true,
                feedback: None,
                feedback_gen: 0,
            };
        }
        Self {
            tokens,
            report,
            report_path,
            loop_count,
            details_open: false,
            details_height: 220.0,
            details_area,
            show_github_preview: false,
            github_title: title,
            github_body: body,
            github_url: url,
            github_truncated: truncated,
            feedback: None,
            feedback_gen: 0,
        }
    }

    fn reason_text(&self) -> String {
        match self.report.kind {
            CrashKind::Native => i18n::t_params(
                "crashHandler.reasonNative",
                &[(
                    "detail",
                    self.report.exit_detail.as_deref().unwrap_or("unknown"),
                )],
            ),
            CrashKind::Gpu => i18n::t("crashHandler.reasonGpu"),
            CrashKind::Panic if self.report.stage == "theme" => i18n::t_params(
                "crashHandler.reasonTheme",
                &[("message", &first_line(&self.report.message))],
            ),
            CrashKind::Panic => i18n::t_params(
                "crashHandler.reasonPanic",
                &[("message", &first_line(&self.report.message))],
            ),
        }
    }

    fn set_feedback(&mut self, message: String, cx: &mut Context<Self>) {
        self.feedback_gen = self.feedback_gen.wrapping_add(1);
        let token = self.feedback_gen;
        self.feedback = Some(message);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2_500))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.feedback_gen == token {
                    view.feedback = None;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn copy_report(&mut self, cx: &mut Context<Self>) {
        let txt = crash_report::render_txt(&self.report);
        cx.write_to_clipboard(ClipboardItem::new_string(txt));
        self.set_feedback(i18n::t("crashHandler.copyDone"), cx);
    }

    fn open_folder(&mut self, cx: &mut Context<Self>) {
        let dir = self
            .report_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(crash_report::crash_dir);
        let _ = std::fs::create_dir_all(&dir);
        match open::that_detached(&dir) {
            Ok(()) => self.set_feedback(i18n::t("crashHandler.folderOpened"), cx),
            Err(_) => self.set_feedback(i18n::t("crashHandler.openFailed"), cx),
        }
    }

    fn open_report(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self
            .report_path
            .as_ref()
            .map(|p| p.with_extension("txt"))
            .filter(|p| p.is_file())
        else {
            self.set_feedback(i18n::t("crashHandler.openFailed"), cx);
            return;
        };
        match open::that_detached(&path) {
            Ok(()) => self.set_feedback(i18n::t("crashHandler.reportOpened"), cx),
            Err(_) => self.set_feedback(i18n::t("crashHandler.openFailed"), cx),
        }
    }

    fn save_txt(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.save_dialog("txt") else {
            return;
        };
        let txt = crash_report::render_txt(&self.report);
        match std::fs::write(&path, txt) {
            Ok(()) => self.set_feedback(i18n::t("crashHandler.saved"), cx),
            Err(_) => self.set_feedback(i18n::t("crashHandler.saveFailed"), cx),
        }
    }

    fn save_zip(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.save_dialog("zip") else {
            return;
        };
        let incident = self.report.clone();
        let txt = crash_report::render_txt(&incident);
        let handle = crate::services::tasks::spawn_blocking(move || {
            crash_report::write_zip_to(&path, &incident, &txt)
        });
        cx.spawn(async move |this, cx| {
            let result = handle
                .await
                .unwrap_or_else(|_| Err("join error".to_string()));
            let _ = this.update(cx, |view, cx| {
                let message = if result.is_ok() {
                    i18n::t("crashHandler.saved")
                } else {
                    i18n::t("crashHandler.saveFailed")
                };
                view.set_feedback(message, cx);
            });
        })
        .detach();
    }

    fn save_dialog(&self, ext: &str) -> Option<PathBuf> {
        let stem = self
            .report_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "crash-report".to_string());
        rfd::FileDialog::new()
            .set_title(i18n::t(if ext == "zip" {
                "crashHandler.saveZip"
            } else {
                "crashHandler.saveTxt"
            }))
            .set_file_name(format!("{stem}.{ext}"))
            .add_filter(if ext == "zip" { "ZIP" } else { "TXT" }, &[ext])
            .save_file()
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        match crash_report::spawn_launcher() {
            Ok(()) => std::process::exit(0),
            Err(_) => self.set_feedback(i18n::t("crashHandler.openFailed"), cx),
        }
    }

    fn open_github(&mut self, cx: &mut Context<Self>) {
        if self.github_truncated {
            cx.write_to_clipboard(ClipboardItem::new_string(self.github_body.clone()));
        }
        match open::that_detached(&self.github_url) {
            Ok(()) => self.set_feedback(i18n::t("crashHandler.githubOpened"), cx),
            Err(_) => {
                let text = format!("{}\n\n{}", self.github_url, self.github_body);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.set_feedback(i18n::t("crashHandler.copyLinkDone"), cx);
            }
        }
    }

    fn copy_github(&mut self, cx: &mut Context<Self>) {
        let text = format!("{}\n\n{}", self.github_url, self.github_body);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.set_feedback(i18n::t("crashHandler.copyLinkDone"), cx);
    }
}

impl Render for CrashHandlerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens;
        let weak = cx.weak_entity();

        let meta_item = |label: String, value: String, mono: bool| {
            div()
                .flex()
                .items_baseline()
                .gap(px(6.0))
                .child(div().child(label))
                .child(
                    div()
                        .font(if mono {
                            tokens.mono_font()
                        } else {
                            tokens.font(tokens.font_weight_medium)
                        })
                        .text_color(tokens.text_secondary)
                        .child(value),
                )
                .into_any_element()
        };

        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(14.0))
            .gap_y(px(4.0))
            .text_size(px(11.2))
            .text_color(tokens.text_tertiary)
            .child(meta_item(
                i18n::t("crashHandler.versionLabel"),
                self.report.version.clone(),
                true,
            ))
            .child(meta_item(
                i18n::t("crashHandler.osLabel"),
                format!("{} ({})", self.report.os, self.report.arch),
                false,
            ))
            .child(meta_item(
                i18n::t("crashHandler.stageLabel"),
                stage_label(&self.report.stage),
                false,
            ))
            .child(meta_item(
                i18n::t("crashHandler.timeLabel"),
                self.report.occurred_at.clone(),
                true,
            ))
            .child(meta_item(
                i18n::t("crashHandler.uptimeLabel"),
                format_uptime(self.report.uptime_secs),
                true,
            ))
            .child(meta_item(
                i18n::t("crashHandler.incidentLabel"),
                truncate_chars(&self.report.id, 8),
                true,
            ));
        if let Some(detail) = &self.report.exit_detail {
            meta = meta.child(meta_item(
                i18n::t("crashHandler.exitCodeLabel"),
                detail.clone(),
                true,
            ));
        }

        let copy_weak = weak.clone();
        let save_txt_weak = weak.clone();
        let save_zip_weak = weak.clone();
        let folder_weak = weak.clone();
        let report_weak = weak.clone();
        let details_toggle_weak = weak.clone();
        let details_measure_weak = weak.clone();
        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(tokens.space_sm)
            .child(
                Button::new("crash-copy", i18n::t("crashHandler.copy"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, cx| {
                        let _ = copy_weak.update(cx, |view, cx| view.copy_report(cx));
                    })
                    .render(&tokens),
            )
            .child(
                Button::new("crash-save-txt", i18n::t("crashHandler.saveTxt"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, cx| {
                        let _ = save_txt_weak.update(cx, |view, cx| view.save_txt(cx));
                    })
                    .render(&tokens),
            )
            .child(
                Button::new("crash-save-zip", i18n::t("crashHandler.saveZip"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, cx| {
                        let _ = save_zip_weak.update(cx, |view, cx| view.save_zip(cx));
                    })
                    .render(&tokens),
            )
            .child(
                Button::new("crash-open-report", i18n::t("crashHandler.openReport"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, cx| {
                        let _ = report_weak.update(cx, |view, cx| view.open_report(cx));
                    })
                    .render(&tokens),
            )
            .child(
                Button::new("crash-open-folder", i18n::t("crashHandler.openFolder"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, cx| {
                        let _ = folder_weak.update(cx, |view, cx| view.open_folder(cx));
                    })
                    .render(&tokens),
            );

        let details = Collapsible::new(
            "crash-details-section",
            SharedString::from(i18n::t("crashHandler.technicalSummary")),
        )
        .open(self.details_open)
        .content_visible(true)
        .content_height(self.details_height)
        .on_measure(move |height, _window, cx| {
            let _ = details_measure_weak.update(cx, |view, cx| {
                if (view.details_height - height).abs() > 0.5 {
                    view.details_height = height;
                    cx.notify();
                }
            });
        })
        .on_toggle(move |next, _event, _window, cx| {
            let _ = details_toggle_weak.update(cx, |view, cx| {
                view.details_open = next;
                cx.notify();
            });
        })
        .render(&tokens, || {
            div()
                .flex()
                .flex_col()
                .gap(tokens.space_sm)
                .child(
                    div()
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .p(tokens.space_xs)
                        .child(self.details_area.clone()),
                )
                .child(actions)
                .into_any_element()
        });

        let mut root = div()
            .id("crash-handler")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .gap(tokens.modal_gap)
            .p(tokens.modal_padding)
            .bg(tokens.bg_main)
            .text_color(tokens.text_primary)
            .text_size(tokens.font_size_base)
            .font(tokens.font(tokens.font_weight_normal))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens.space_sm)
                    .child(
                        svg()
                            .path("icons/brand/cubic.svg")
                            .size(px(18.0))
                            .flex_shrink_0()
                            .text_color(tokens.text_primary),
                    )
                    .child(
                        div()
                            .text_size(tokens.font_size_base)
                            .font(tokens.font(tokens.font_weight_medium))
                            .child("CubicLauncher"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(tokens.space_md)
                    .child(
                        div()
                            .size(px(36.0))
                            .flex_shrink_0()
                            .rounded(tokens.radius_sm)
                            .bg(tokens.error_rgb.with_alpha(0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path("icons/ui/status-warning.svg")
                                    .size(px(20.0))
                                    .text_color(tokens.error),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens.space_xs)
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(tokens.font_size_lg)
                                    .font(tokens.font(tokens.font_weight_bold))
                                    .text_color(tokens.text_primary)
                                    .child(i18n::t("crashHandler.title")),
                            )
                            .child(
                                div()
                                    .text_size(tokens.font_size_base)
                                    .text_color(tokens.text_secondary)
                                    .child(i18n::t("crashHandler.description")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(tokens.space_sm)
                    .rounded(tokens.radius)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.bg_card)
                    .p(tokens.space_md)
                    .child(
                        div()
                            .text_size(tokens.font_size_xs)
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_tertiary)
                            .child(i18n::t("crashHandler.reasonLabel").to_uppercase()),
                    )
                    .child(
                        div()
                            .text_color(tokens.text_primary)
                            .child(self.reason_text()),
                    )
                    .child(meta)
                    .when_some(
                        self.report_path
                            .as_ref()
                            .and_then(|p| p.parent().map(|d| d.to_path_buf())),
                        |this, dir| {
                            this.child(
                                div()
                                    .text_size(tokens.font_size_xs)
                                    .text_color(tokens.text_muted)
                                    .child(format!(
                                        "{}: {}",
                                        i18n::t("crashHandler.reportLocation"),
                                        dir.display()
                                    )),
                            )
                        },
                    ),
            )
            .child(details);

        if self.report_path.is_none() {
            root = root.child(
                div()
                    .text_size(tokens.font_size_sm)
                    .text_color(tokens.error)
                    .child(i18n::t("crashHandler.reportUnavailable")),
            );
        }

        if crash_report::is_loop(self.loop_count) {
            root = root.child(
                div()
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.error_rgb.with_alpha(0.25))
                    .bg(tokens.error_rgb.with_alpha(0.1))
                    .p(tokens.space_sm)
                    .text_size(tokens.font_size_sm)
                    .text_color(tokens.error)
                    .child(i18n::t_params(
                        "crashHandler.loopWarning",
                        &[("count", &self.loop_count.to_string())],
                    )),
            );
        }

        if self.show_github_preview {
            let gh_weak = weak.clone();
            let gh_copy_weak = weak.clone();
            root = root.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(tokens.space_sm)
                    .rounded(tokens.radius)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.bg_card)
                    .p(tokens.space_md)
                    .child(
                        div()
                            .text_size(tokens.font_size_xs)
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_tertiary)
                            .child(i18n::t("crashHandler.githubPreviewTitle").to_uppercase()),
                    )
                    .child(
                        div()
                            .font(tokens.font(tokens.font_weight_medium))
                            .text_color(tokens.text_primary)
                            .child(self.github_title.clone()),
                    )
                    .child(
                        div()
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(tokens.border)
                            .bg(tokens.bg_input)
                            .p(tokens.space_xs)
                            .child(
                                div()
                                    .id("crash-gh-body")
                                    .max_h(px(120.0))
                                    .overflow_y_scroll()
                                    .text_size(tokens.font_size_sm)
                                    .font(tokens.mono_font())
                                    .text_color(tokens.text_secondary)
                                    .child(self.github_body.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(tokens.font_size_xs)
                            .text_color(tokens.text_muted)
                            .child(i18n::t("crashHandler.ghAttachNote")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(tokens.space_sm)
                            .child(
                                Button::new("crash-gh-open", i18n::t("crashHandler.openGithub"))
                                    .icon("icons/brand/github.svg")
                                    .variant(ButtonVariant::Secondary)
                                    .on_click(move |_, _, cx| {
                                        let _ = gh_weak.update(cx, |view, cx| view.open_github(cx));
                                    })
                                    .render(&tokens),
                            )
                            .child(
                                Button::new("crash-gh-copy", i18n::t("crashHandler.copyLink"))
                                    .variant(ButtonVariant::Secondary)
                                    .on_click(move |_, _, cx| {
                                        let _ = gh_copy_weak
                                            .update(cx, |view, cx| view.copy_github(cx));
                                    })
                                    .render(&tokens),
                            ),
                    ),
            );
        }

        let restart_weak = weak.clone();
        let github_weak = weak.clone();
        let mut footer = div()
            .flex()
            .items_center()
            .gap(tokens.modal_footer_gap)
            .flex_shrink_0();
        if let Some(feedback) = &self.feedback {
            footer = footer.child(
                div()
                    .text_size(tokens.font_size_sm)
                    .text_color(tokens.text_secondary)
                    .child(feedback.clone()),
            );
        }
        footer = footer
            .child(div().flex_1())
            .child(
                Button::new("crash-close", i18n::t("crashHandler.close"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, _cx| std::process::exit(0))
                    .render(&tokens),
            )
            .child(
                Button::new("crash-github", i18n::t("crashHandler.reportIssue"))
                    .icon("icons/brand/github.svg")
                    .variant(ButtonVariant::Secondary)
                    .on_click(move |_, _, cx| {
                        let _ = github_weak.update(cx, |view, cx| {
                            view.show_github_preview = true;
                            cx.notify();
                        });
                    })
                    .render(&tokens),
            )
            .child(
                Button::new("crash-restart", i18n::t("crashHandler.restart"))
                    .variant(ButtonVariant::Primary)
                    .on_click(move |_, _, cx| {
                        let _ = restart_weak.update(cx, |view, cx| view.restart(cx));
                    })
                    .render(&tokens),
            );

        root.child(footer)
    }
}
