//! 设计令牌：逐项对齐 Python 版 `ui/base.py` 的 `C` 色板、字体映射与尺寸常量。

pub const FONT: &str = "Microsoft YaHei UI";

pub const WHITE: u32 = 0xFFFFFF;
pub const S1: u32 = 0xFAFAFA;
pub const S2: u32 = 0xF5F5F5;
pub const SEL: u32 = 0xF0F0F0;
pub const T1: u32 = 0x171717;
pub const T2: u32 = 0x737373;
pub const T3: u32 = 0xA3A3A3;
pub const T4: u32 = 0xD4D4D4;
pub const LINE: u32 = 0xE5E5E5;
pub const LINE2: u32 = 0xD4D4D4;

pub const OK: u32 = 0x15803D;
pub const OK_BG: u32 = 0xF0FDF4;
pub const WARN: u32 = 0xB45309;
pub const WARN_BG: u32 = 0xFFFBEB;
pub const ERR: u32 = 0xDC2626;
pub const ERR_BG: u32 = 0xFEF2F2;
pub const INFO: u32 = 0x2563EB;
pub const INFO_BG: u32 = 0xEFF6FF;
pub const OK_DOT: u32 = 0x22C55E;
pub const OFF_DOT: u32 = 0xD4D4D4;

pub const BRAND: u32 = 0x3660F4;
pub const BRAND_HI: u32 = 0x2851E3;
pub const BRAND_OFF: u32 = 0xA9B8F8;
pub const BRAND_SOFT: u32 = 0xEBF0FE;
pub const BRAND_SOFT_HI: u32 = 0xE0E9FE;

pub const R_CARD: f32 = 6.0;
pub const R_SM: f32 = 5.0;
pub const R_XS: f32 = 4.0;

pub const WIN_W: f32 = 1440.0;
pub const WIN_H: f32 = 900.0;
pub const MIN_W: f32 = 1240.0;
pub const MIN_H: f32 = 720.0;
pub const HEADER_H: f32 = 56.0;
pub const SIDEBAR_W: f32 = 204.0;
pub const STATUS_H: f32 = 28.0;
pub const MARGIN_X: f32 = 20.0;
pub const MARGIN_T: f32 = 18.0;
pub const MARGIN_B: f32 = 12.0;
pub const GAP: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Muted,
    Ok,
    Warn,
    Err,
    Info,
}

impl Tone {
    pub fn colors(self) -> (u32, u32) {
        match self {
            Self::Muted => (S2, T2),
            Self::Ok => (OK_BG, OK),
            Self::Warn => (WARN_BG, WARN),
            Self::Err => (ERR_BG, ERR),
            Self::Info => (INFO_BG, INFO),
        }
    }
}
