pub mod header;
pub mod main_layout;
pub mod sidebar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    CreateInstance,
    Versions,
    Settings,
}

pub const BG_MAIN: u32 = 0x0c0c0c;
pub const BG_SIDEBAR: u32 = 0x0f1010;
pub const BG_CARD: u32 = 0x16161a;
pub const BG_INPUT: u32 = 0x1c1c1c;
pub const BG_ITEM_ACTIVE: u32 = 0x1c1d1d;
pub const TEXT_PRIMARY: u32 = 0xf0f0f2;
pub const TEXT_SECONDARY: u32 = 0xb8b8c0;
pub const TEXT_MUTED: u32 = 0xa0a0aa;
pub const BORDER: u32 = 0x414148;
pub const BORDER_HOVER: u32 = 0x686872;
pub const ACCENT: u32 = 0xffffff;
pub const SUCCESS: u32 = 0x3fb950;
pub const FONT_FAMILY: &str = "Cantarell";
