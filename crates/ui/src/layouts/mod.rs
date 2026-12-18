pub mod main_layout;
pub mod sidebar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    CreateInstance,
    Versions,
    Settings,
}
