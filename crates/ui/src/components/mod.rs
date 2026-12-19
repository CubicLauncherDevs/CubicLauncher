pub mod button;
pub mod collapsible;
pub mod drawer;
pub mod input;
pub mod markdown;
pub mod modal;
pub mod scrollbar;
pub mod segmented;
pub mod select;
pub mod textarea;
pub mod tooltip;

pub use button::{Button, ButtonVariant};
pub use collapsible::Collapsible;
pub use input::{Checkbox, Slider, Switch, TextInput};
pub use modal::{Modal, PixelsOrPercent};
pub use scrollbar::{Scrollbar, ScrollbarOrientation};
pub use segmented::{SegmentedControl, SegmentedOption};
pub use select::{Dropdown, Select, SelectOption, SelectStatus};
pub use tooltip::{Tooltip, TooltipPlacement};

pub fn image_source_for_path(path: &str) -> gpui::ImageSource {
    let path = std::path::Path::new(path);
    if path.is_absolute() {
        path.to_path_buf().into()
    } else {
        path.to_string_lossy().into_owned().into()
    }
}

pub(crate) fn cubic_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bezier = |a: f32, b: f32, u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * a + 3.0 * inv * u * u * b + u * u * u
    };
    let mut u = t;
    for _ in 0..8 {
        let x = bezier(x1, x2, u) - t;
        let derivative = {
            let inv = 1.0 - u;
            3.0 * inv * inv * x1 + 6.0 * inv * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
        };
        if derivative.abs() < 1e-6 {
            break;
        }
        u = (u - x / derivative).clamp(0.0, 1.0);
    }
    bezier(y1, y2, u)
}
