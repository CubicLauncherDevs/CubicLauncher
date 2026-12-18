use std::path::PathBuf;

use gpui::{
    App, Bounds, ClickEvent, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_platform::application;

use crate::assets::Assets;
use crate::layouts::View;
use crate::layouts::main_layout;

pub struct CubicApp {
    view: View,
}

impl CubicApp {
    fn select(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }
}

impl Render for CubicApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_create = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.select(View::CreateInstance, cx);
        });
        let on_versions = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.select(View::Versions, cx);
        });
        let on_settings = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.select(View::Settings, cx);
        });
        let on_home = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.select(View::Home, cx);
        });

        div()
            .size_full()
            .bg(rgb(0x0c0c0c))
            .text_color(rgb(0xf0f0f2))
            .child(main_layout::render(
                self.view,
                on_create,
                on_versions,
                on_settings,
                on_home,
            ))
    }
}

pub fn run(static_dir: PathBuf, load_fonts: fn(&App) -> bool) {
    application()
        .with_assets(Assets::new(static_dir))
        .run(move |cx: &mut App| {
            if !load_fonts(cx) {
                tracing::warn!("Continuando sin las fuentes empaquetadas");
            }

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("CubicLauncher".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| CubicApp { view: View::Home }),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
