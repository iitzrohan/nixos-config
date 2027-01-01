use std::rc::Rc;

use cosmic::{
    Element, Renderer, Theme,
    iced::{
        Background, Border, Color, Font, Length, Pixels, Point, Rectangle, Size, alignment,
        font::Weight, mouse,
    },
    theme,
    widget::{self, canvas, svg},
};

// Shared macOS Sequoia / Vorssaint accent palette across all Aurora applets
pub const COL_SAPPHIRE: Color = Color::from_rgb(0.541, 0.706, 0.973); // #8AB4F8
pub const COL_SKY: Color = Color::from_rgb(0.490, 0.827, 0.988); // #7DD3FC
pub const COL_EMERALD: Color = Color::from_rgb(0.431, 0.906, 0.718); // #6EE7B7
pub const COL_VIOLET: Color = Color::from_rgb(0.769, 0.710, 0.992); // #C4B5FD
pub const COL_AMBER: Color = Color::from_rgb(0.988, 0.827, 0.302); // #FCD34D
pub const COL_ORANGE: Color = Color::from_rgb(0.984, 0.573, 0.235); // #FB923C
pub const COL_CORAL: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
pub const COL_MUTED: Color = Color::from_rgb(0.631, 0.631, 0.667); // #A1A1AA

// Standard Lucide (ISC) hardware glyphs on 24x24 grid (stroke 2.0, matching COSMIC & Temp/Power optical weight)
pub const ICON_CPU: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20v2M12 2v2M17 20v2M17 2v2M2 12h2M2 17h2M2 7h2M20 12h2M20 17h2M20 7h2M7 20v2M7 2v2"/><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6" rx="0.5"/></svg>"##;

pub const ICON_TEMP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M8 1a2.4 2.4 0 0 0-2.4 2.4v4.97a3.75 3.75 0 1 0 4.8 0V3.4A2.4 2.4 0 0 0 8 1ZM7 3.4a1 1 0 1 1 2 0v5.72l.34.23a2.35 2.35 0 1 1-2.68 0L7 9.12V3.4Zm1 6.5a1.35 1.35 0 1 0 0 2.7 1.35 1.35 0 0 0 0-2.7Z"/></svg>"##;

pub const ICON_POWER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M9.35 1.15a.6.6 0 0 1 .53.68L9 6.5h3.4a.6.6 0 0 1 .48.96l-5.6 7.4a.6.6 0 0 1-1.07-.46L7.05 9.5H3.6a.6.6 0 0 1-.48-.96l5.6-7.4a.6.6 0 0 1 .63-.24Z"/></svg>"##;

pub const ICON_RAM: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 19v-3M10 19v-3M14 19v-3M18 19v-3M8 11V9M12 11V9M16 11V9M2 15h20"/><path d="M2 7a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v1.1a2 2 0 0 0 0 3.837V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5.1a2 2 0 0 0 0-3.837Z"/></svg>"##;

pub const ICON_FAN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 6.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Zm-.6-5.3C5.3 1.5 4.2 3.4 5.2 5.2c.4.7 1.1 1 1.7 1.1.3-.3.7-.5 1.1-.5 1.8-.3 3-2 2.4-3.6C9.9 1.2 8.7.9 7.4 1.2Zm7.4 6.2c-.3-2.1-2.2-3.2-4-2.2-.7.4-1 1.1-1.1 1.7.3.3.5.7.5 1.1.3 1.8 2 3 3.6 2.4 1-.5 1.3-1.7 1-3Zm-6.2 7.4c2.1-.3 3.2-2.2 2.2-4-.4-.7-1.1-1-1.7-1.1-.3.3-.7.5-1.1.5-1.8.3-3 2-2.4 3.6.5 1 1.7 1.3 3 1Zm-7.4-6.2c.3 2.1 2.2 3.2 4 2.2.7-.4 1-1.1 1.1-1.7-.3-.3-.5-.7-.5-1.1-.3-1.8-2-3-3.6-2.4-1 .5-1.3 1.7-1 3Z"/></svg>"##;

pub const ICON_DISK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.946 12.013H2.054"/><path d="M2.212 11.577a2 2 0 0 0-.212.896V18a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5.527a2 2 0 0 0-.212-.896L18.55 5.11A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/><circle cx="6.5" cy="16" r="1" fill="#fff" stroke="none"/><circle cx="10.5" cy="16" r="1" fill="#fff" stroke="none"/></svg>"##;

pub const ICON_NET: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M5.25 2.25a.75.75 0 0 1 1.06 0l2.75 2.75a.75.75 0 1 1-1.06 1.06L6.5 4.56v6.69a.75.75 0 0 1-1.5 0V4.56L3.5 6.06A.75.75 0 0 1 2.44 5l2.81-2.75Zm5.5 11.5a.75.75 0 0 1-1.06 0L6.94 11a.75.75 0 1 1 1.06-1.06l1.5 1.5V4.75a.75.75 0 0 1 1.5 0v6.69l1.5-1.5A.75.75 0 1 1 13.56 11l-2.81 2.75Z"/></svg>"##;

pub const ICON_SETTINGS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M6.86 1.25a1.15 1.15 0 0 1 2.28 0l.23 1.13a5.5 5.5 0 0 1 1.22.5l.96-.64a1.15 1.15 0 0 1 1.61 1.61l-.64.96c.22.38.39.79.5 1.22l1.13.23a1.15 1.15 0 0 1 0 2.28l-1.13.23c-.11.43-.28.84-.5 1.22l.64.96a1.15 1.15 0 0 1-1.61 1.61l-.96-.64c-.38.22-.79.39-1.22.5l-.23 1.13a1.15 1.15 0 0 1-2.28 0l-.23-1.13a5.5 5.5 0 0 1-1.22-.5l-.96.64a1.15 1.15 0 0 1-1.61-1.61l.64-.96a5.5 5.5 0 0 1-.5-1.22l-1.13-.23a1.15 1.15 0 0 1 0-2.28l1.13-.23c.11-.43.28-.84.5-1.22l-.64-.96a1.15 1.15 0 0 1 1.61-1.61l.96.64c.38-.22.79-.39 1.22-.5l.23-1.13ZM8 5.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5Z"/></svg>"##;

pub const ICON_SUN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 1a.75.75 0 0 1 .75.75v1.5a.75.75 0 0 1-1.5 0v-1.5A.75.75 0 0 1 8 1Zm0 11a.75.75 0 0 1 .75.75v1.5a.75.75 0 0 1-1.5 0v-1.5A.75.75 0 0 1 8 12ZM1 8a.75.75 0 0 1 .75-.75h1.5a.75.75 0 0 1 0 1.5h-1.5A.75.75 0 0 1 1 8Zm11 0a.75.75 0 0 1 .75-.75h1.5a.75.75 0 0 1 0 1.5h-1.5A.75.75 0 0 1 12 8ZM3.05 3.05a.75.75 0 0 1 1.06 0l1.06 1.06a.75.75 0 1 1-1.06 1.06L3.05 4.11a.75.75 0 0 1 0-1.06Zm7.78 7.78a.75.75 0 0 1 1.06 0l1.06 1.06a.75.75 0 0 1-1.06 1.06l-1.06-1.06a.75.75 0 0 1 0-1.06Zm2.12-7.78a.75.75 0 0 1 0 1.06l-1.06 1.06a.75.75 0 1 1-1.06-1.06l1.06-1.06a.75.75 0 0 1 1.06 0Zm-7.78 7.78a.75.75 0 0 1 0 1.06l-1.06 1.06a.75.75 0 1 1-1.06-1.06l1.06-1.06a.75.75 0 0 1 1.06 0ZM8 4.75a3.25 3.25 0 1 0 0 6.5 3.25 3.25 0 0 0 0-6.5Z"/></svg>"##;

pub const ICON_TRUETONE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM8 3a5 5 0 0 1 0 10V3Z"/></svg>"##;

pub const ICON_NIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M6.8 1.6a.65.65 0 0 1 .48.87A5.25 5.25 0 0 0 13.53 8.7a.65.65 0 0 1 .87.48A6.5 6.5 0 1 1 6.8 1.6Z"/></svg>"##;

pub const ICON_REFRESH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 2.25A5.75 5.75 0 1 0 13.6 9.3a.75.75 0 1 1 1.46.34A7.25 7.25 0 1 1 8 0.75c1.82 0 3.48.67 4.75 1.78V1.5a.75.75 0 0 1 1.5 0v3.25a.75.75 0 0 1-.75.75H10.25a.75.75 0 0 1 0-1.5h1.56A5.73 5.73 0 0 0 8 2.25Z"/></svg>"##;

pub const ICON_BATTERY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 4A1.5 1.5 0 0 0 1 5.5v5A1.5 1.5 0 0 0 2.5 12h9a1.5 1.5 0 0 0 1.5-1.5V9.75h.75a.75.75 0 0 0 .75-.75V7a.75.75 0 0 0-.75-.75H13V5.5A1.5 1.5 0 0 0 11.5 4h-9Zm0 1.5h9v5h-9v-5ZM3.75 6.5h5.5v3h-5.5v-3Z"/></svg>"##;

pub const ICON_LID: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M3 3a1.5 1.5 0 0 0-1.5 1.5v6A1.5 1.5 0 0 0 3 12h10a1.5 1.5 0 0 0 1.5-1.5v-6A1.5 1.5 0 0 0 13 3H3Zm0 1.5h10v6H3v-6ZM.75 13a.75.75 0 0 0 0 1.5h14.5a.75.75 0 0 0 0-1.5H.75Z"/></svg>"##;

pub const ICON_MESH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="3.5" cy="3.5" r="1.6" fill="#fff"/><circle cx="8" cy="3.5" r="1.6" fill="#fff" opacity=".45"/><circle cx="12.5" cy="3.5" r="1.6" fill="#fff"/><circle cx="3.5" cy="8" r="1.6" fill="#fff" opacity=".45"/><circle cx="8" cy="8" r="1.6" fill="#fff"/><circle cx="12.5" cy="8" r="1.6" fill="#fff" opacity=".45"/><circle cx="3.5" cy="12.5" r="1.6" fill="#fff"/><circle cx="8" cy="12.5" r="1.6" fill="#fff" opacity=".45"/><circle cx="12.5" cy="12.5" r="1.6" fill="#fff"/></svg>"##;

pub const ICON_CAST: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 2.5A1.5 1.5 0 0 0 1 4v6.5A1.5 1.5 0 0 0 2.5 12h2.2l1-1.5H2.5V4h11v6.5h-3.2l1 1.5h2.2a1.5 1.5 0 0 0 1.5-1.5V4a1.5 1.5 0 0 0-1.5-1.5h-11ZM8 9.2 4.8 14h6.4L8 9.2Z"/></svg>"##;

pub const ICON_CURSOR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M3.2 1.6a.65.65 0 0 1 .95-.12l8.9 7.5a.65.65 0 0 1-.33 1.14l-3.66.52-1.88 3.24a.65.65 0 0 1-1.2-.2L3.2 1.6Z"/></svg>"##;

pub const ICON_REMOTE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v7A1.5 1.5 0 0 0 2.5 12h4.75v1.5h-2a.75.75 0 0 0 0 1.5h5.5a.75.75 0 0 0 0-1.5h-2V12h4.75A1.5 1.5 0 0 0 15 10.5v-7A1.5 1.5 0 0 0 13.5 2h-11Zm0 1.5h11v7h-11v-7Zm4.2 1.7a.65.65 0 0 0-.92.92L6.66 7l-.88.88a.65.65 0 0 0 .92.92l1.34-1.34a.65.65 0 0 0 0-.92L6.7 5.2Zm2.6 0a.65.65 0 0 1 .92.92L9.34 7l.88.88a.65.65 0 0 1-.92.92L7.96 7.46a.65.65 0 0 1 0-.92L9.3 5.2Z"/></svg>"##;

pub const ICON_CLIPBOARD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M5.5 1.5A1.5 1.5 0 0 1 7 0h2a1.5 1.5 0 0 1 1.5 1.5H12A1.5 1.5 0 0 1 13.5 3v11A1.5 1.5 0 0 1 12 15.5H4A1.5 1.5 0 0 1 2.5 14V3A1.5 1.5 0 0 1 4 1.5h1.5ZM6.5 2h3v1h-3V2ZM4 3v11h8V3h-1.5v.75a.75.75 0 0 1-.75.75h-3.5a.75.75 0 0 1-.75-.75V3H4Zm1.5 4a.75.75 0 0 1 .75-.75h3.5a.75.75 0 0 1 0 1.5h-3.5A.75.75 0 0 1 5.5 7Zm0 3a.75.75 0 0 1 .75-.75h3.5a.75.75 0 0 1 0 1.5h-3.5A.75.75 0 0 1 5.5 10Z"/></svg>"##;

pub const ICON_PIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M9.8 1.5a.75.75 0 0 1 1.06 0l3.64 3.64a.75.75 0 0 1-.16 1.18l-2.6 1.55-.64 2.56a.75.75 0 0 1-1.26.35L7.6 8.54l-4.3 4.3a.75.75 0 1 1-1.06-1.06l4.3-4.3L4.3 5.24a.75.75 0 0 1 .35-1.26l2.56-.64 1.55-2.6a.75.75 0 0 1 1.04-.24Z"/></svg>"##;

pub const ICON_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M4.22 4.22a.75.75 0 0 1 1.06 0L8 6.94l2.72-2.72a.75.75 0 1 1 1.06 1.06L9.06 8l2.72 2.72a.75.75 0 1 1-1.06 1.06L8 9.06l-2.72 2.72a.75.75 0 0 1-1.06-1.06L6.94 8 4.22 5.28a.75.75 0 0 1 0-1.06Z"/></svg>"##;

pub const ICON_IMAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v9A1.5 1.5 0 0 0 2.5 14h11a1.5 1.5 0 0 0 1.5-1.5v-9A1.5 1.5 0 0 0 13.5 2h-11Zm0 1.5h11v6.2l-2.7-2.7a.75.75 0 0 0-1.06 0L6.5 10.24 5.03 8.77a.75.75 0 0 0-1.06 0L2.5 10.24V3.5Zm0 9v-.14l2-2 1.47 1.47a.75.75 0 0 0 1.06 0l3.24-3.24 3.23 3.23v.68h-11ZM5.75 5a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Z"/></svg>"##;

pub const ICON_LINK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M6.75 11.75a.75.75 0 0 1 0 1.5H5a3.75 3.75 0 0 1 0-7.5h1.75a.75.75 0 0 1 0 1.5H5a2.25 2.25 0 0 0 0 4.5h1.75Zm2.5-6a.75.75 0 0 1 0-1.5H11a3.75 3.75 0 0 1 0 7.5H9.25a.75.75 0 0 1 0-1.5H11a2.25 2.25 0 0 0 0-4.5H9.25ZM5 8.75a.75.75 0 0 1 0-1.5h6a.75.75 0 0 1 0 1.5H5Z"/></svg>"##;

pub const ICON_FILE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M3.5 1.5A1.5 1.5 0 0 0 2 3v10a1.5 1.5 0 0 0 1.5 1.5h9A1.5 1.5 0 0 0 14 13V5.62a1.5 1.5 0 0 0-.44-1.06l-2.62-2.62A1.5 1.5 0 0 0 9.88 1.5H3.5ZM3.5 3h5.75v2.5A1.25 1.25 0 0 0 10.5 6.75h2v6.25h-9V3Z"/></svg>"##;

pub const ICON_EYE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" fill-rule="evenodd" d="M8 3.25C4.5 3.25 1.75 5.6 1 8c.75 2.4 3.5 4.75 7 4.75s6.25-2.35 7-4.75c-.75-2.4-3.5-4.75-7-4.75Zm0 1.5c2.65 0 4.77 1.65 5.44 3.25-.67 1.6-2.79 3.25-5.44 3.25S3.23 9.6 2.56 8C3.23 6.4 5.35 4.75 8 4.75Zm0 1.5a1.75 1.75 0 1 0 0 3.5 1.75 1.75 0 0 0 0-3.5Z"/></svg>"##;

pub const ICON_SAVE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M8 1.75a.75.75 0 0 1 .75.75v6.44l1.97-1.97a.75.75 0 1 1 1.06 1.06l-3.25 3.25a.75.75 0 0 1-1.06 0L4.22 8.03a.75.75 0 0 1 1.06-1.06l1.97 1.97V2.5A.75.75 0 0 1 8 1.75ZM2.5 11.75a.75.75 0 0 1 .75.75v.75h9.5v-.75a.75.75 0 0 1 1.5 0v1.5a.75.75 0 0 1-.75.75h-11a.75.75 0 0 1-.75-.75v-1.5a.75.75 0 0 1 .75-.75Z"/></svg>"##;

pub const ICON_EXTERNAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M9.25 2a.75.75 0 0 0 0 1.5h2.19L7.22 7.72a.75.75 0 1 0 1.06 1.06l4.22-4.22v2.19a.75.75 0 0 0 1.5 0v-4a.75.75 0 0 0-.75-.75h-4ZM3.5 3.5A1.5 1.5 0 0 0 2 5v7.5A1.5 1.5 0 0 0 3.5 14H11a1.5 1.5 0 0 0 1.5-1.5V9.75a.75.75 0 0 0-1.5 0v2.75H3.5V5h2.75a.75.75 0 0 0 0-1.5H3.5Z"/></svg>"##;

pub const ICON_PAUSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M4.25 2.5A1.25 1.25 0 0 0 3 3.75v8.5a1.25 1.25 0 0 0 2.5 0v-8.5A1.25 1.25 0 0 0 4.25 2.5Zm7.5 0a1.25 1.25 0 0 0-1.25 1.25v8.5a1.25 1.25 0 0 0 2.5 0v-8.5a1.25 1.25 0 0 0-1.25-1.25Z"/></svg>"##;

pub const ICON_PLAY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#fff" d="M4.1 2.4a.85.85 0 0 1 1.28-.74l8.2 4.86a.85.85 0 0 1 0 1.46l-8.2 4.86A.85.85 0 0 1 4.1 12.1V2.4Z"/></svg>"##;

pub fn tinted_icon<'a, M: 'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, M> {
    widget::svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .class(theme::Svg::Custom(Rc::new(move |_| svg::Style {
            color: Some(color),
        })))
        .into()
}

/// Theme- and density-aware frosted glass section card matching COSMIC's native theme system
/// across Dark/Light modes and Compact/Standard/Spacious densities.
pub fn frosted_card<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    widget::container(content)
        .padding([8, 11])
        .width(Length::Fill)
        .class(theme::Container::Custom(Box::new(|t| {
            let c = t.cosmic();
            let mut bg = Color::from(c.background(t.transparent).component.base);
            bg.a = if c.is_dark { 0.34 } else { 0.50 };
            let mut border_col = Color::from(c.background(t.transparent).divider);
            border_col.a = if c.is_dark { 0.30 } else { 0.22 };
            widget::container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    radius: c.corner_radii.radius_s.into(),
                    width: 1.0,
                    color: border_col,
                },
                ..Default::default()
            }
        })))
        .into()
}

fn draw_series(
    frame: &mut canvas::Frame<Renderer>,
    samples: &[f32],
    max_val: f32,
    color: Color,
    w: f32,
    h: f32,
    pad_x: f32,
    pad_y: f32,
    stroke_width: f32,
    fill_alpha: f32,
    show_dot: bool,
) {
    if samples.is_empty() {
        return;
    }
    let inner_w = (w - pad_x * 2.0).max(1.0);
    let inner_h = (h - pad_y * 2.0).max(1.0);
    let scale = max_val.max(1.0);
    let n = samples.len();

    let points: Vec<Point> = if n == 1 {
        let y = h - pad_y - (samples[0] / scale).clamp(0.0, 1.0) * inner_h;
        vec![Point::new(pad_x, y), Point::new(w - pad_x, y)]
    } else {
        samples
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = pad_x + (i as f32 / (n - 1) as f32) * inner_w;
                let norm = (v / scale).clamp(0.0, 1.0);
                let y = h - pad_y - norm * inner_h;
                Point::new(x, y)
            })
            .collect()
    };

    let mut area = canvas::path::Builder::new();
    let bottom_y = h - pad_y + 1.0;
    area.move_to(Point::new(points[0].x, bottom_y));
    for pt in &points {
        area.line_to(*pt);
    }
    area.line_to(Point::new(points[points.len() - 1].x, bottom_y));
    area.close();

    frame.fill(&area.build(), Color { a: fill_alpha, ..color });

    let mut line = canvas::path::Builder::new();
    line.move_to(points[0]);
    for pt in &points[1..] {
        line.line_to(*pt);
    }
    frame.stroke(
        &line.build(),
        canvas::Stroke::default()
            .with_color(color)
            .with_width(stroke_width)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round),
    );

    if show_dot && let Some(&last) = points.last() {
        let halo = canvas::Path::circle(last, 4.0);
        frame.fill(&halo, Color { a: 0.28, ..color });
        let dot = canvas::Path::circle(last, 2.2);
        frame.fill(&dot, color);
    }
}

/// GPU-rendered smooth area line chart for popover telemetry cards.
#[derive(Debug, Clone)]
pub struct AreaChart {
    pub samples: Vec<f32>,
    pub max_val: f32,
    pub color: Color,
    pub stroke_width: f32,
}

impl AreaChart {
    pub fn card(samples: Vec<f32>, max_val: f32, color: Color) -> Self {
        Self {
            samples,
            max_val,
            color,
            stroke_width: 1.75,
        }
    }
}

impl<M> canvas::Program<M, Theme, Renderer> for AreaChart {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 2.0 {
            return vec![frame.into_geometry()];
        }

        let bg = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), 6.0.into());
        frame.fill(&bg, Color::from_rgba(1.0, 1.0, 1.0, 0.035));

        let guide = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
        for frac in [0.25_f32, 0.5, 0.75] {
            let y = h * frac;
            let line = canvas::Path::line(Point::new(4.0, y), Point::new(w - 4.0, y));
            frame.stroke(&line, canvas::Stroke::default().with_color(guide).with_width(1.0));
        }

        draw_series(
            &mut frame,
            &self.samples,
            self.max_val,
            self.color,
            w,
            h,
            4.0,
            4.0,
            self.stroke_width,
            0.22,
            true,
        );

        vec![frame.into_geometry()]
    }
}

/// Dual-series GPU-rendered area chart (e.g. Network Download/Upload, Disk Read/Write).
#[derive(Debug, Clone)]
pub struct DualAreaChart {
    pub primary: Vec<f32>,
    pub secondary: Vec<f32>,
    pub max_val: f32,
    pub primary_color: Color,
    pub secondary_color: Color,
}

impl<M> canvas::Program<M, Theme, Renderer> for DualAreaChart {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 2.0 {
            return vec![frame.into_geometry()];
        }

        let bg = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), 6.0.into());
        frame.fill(&bg, Color::from_rgba(1.0, 1.0, 1.0, 0.035));

        let guide = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
        for frac in [0.25_f32, 0.5, 0.75] {
            let y = h * frac;
            let line = canvas::Path::line(Point::new(4.0, y), Point::new(w - 4.0, y));
            frame.stroke(&line, canvas::Stroke::default().with_color(guide).with_width(1.0));
        }

        draw_series(
            &mut frame,
            &self.secondary,
            self.max_val,
            self.secondary_color,
            w,
            h,
            4.0,
            4.0,
            1.5,
            0.14,
            true,
        );
        draw_series(
            &mut frame,
            &self.primary,
            self.max_val,
            self.primary_color,
            w,
            h,
            4.0,
            4.0,
            1.75,
            0.20,
            true,
        );

        vec![frame.into_geometry()]
    }
}

/// Crisp GPU-rendered rounded fill bar (used for top-bar RAM micro-bar, per-core bars & storage bars).
#[derive(Debug, Clone, Copy)]
pub struct FillBar {
    pub fraction: f32,
    pub color: Color,
}

impl<M> canvas::Program<M, Theme, Renderer> for FillBar {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 1.0 {
            return vec![frame.into_geometry()];
        }

        let r = (h / 2.0).min(4.0);
        let track = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into());
        frame.fill(&track, Color::from_rgba(1.0, 1.0, 1.0, 0.14));

        let fill_w =
            (w * self.fraction.clamp(0.0, 1.0)).max(if self.fraction > 0.01 { h } else { 0.0 });
        if fill_w > 0.5 {
            let fill =
                canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(fill_w, h), r.into());
            frame.fill(&fill, self.color);
        }

        vec![frame.into_geometry()]
    }
}

/// Multi-segment horizontal breakdown bar (macOS Activity Monitor style memory breakdown).
#[derive(Debug, Clone)]
pub struct SegmentedBar {
    pub segments: Vec<(f32, Color)>,
}

impl<M> canvas::Program<M, Theme, Renderer> for SegmentedBar {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 1.0 {
            return vec![frame.into_geometry()];
        }

        let r = (h / 2.0).min(4.0);
        let track = canvas::Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into());
        frame.fill(&track, Color::from_rgba(1.0, 1.0, 1.0, 0.12));

        let mut x = 0.0_f32;
        let gap = 1.5_f32;
        for (idx, &(frac, color)) in self.segments.iter().enumerate() {
            let seg_w = (w * frac.clamp(0.0, 1.0)).min((w - x).max(0.0));
            if seg_w < 1.5 {
                continue;
            }
            let draw_w = if idx + 1 < self.segments.len() {
                (seg_w - gap).max(1.0)
            } else {
                seg_w
            };
            let rect = canvas::Path::rounded_rectangle(
                Point::new(x, 0.0),
                Size::new(draw_w, h),
                (r * 0.75).into(),
            );
            frame.fill(&rect, color);
            x += seg_w;
            if x >= w {
                break;
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Battery-matched 14px framed micro-chart for top-bar telemetry history.
/// Uses the same outer capsule geometry, stroke weight, corner radius, and inner halo inset
/// as `MacBatteryBadge` so top-bar telemetry reads as one cohesive native icon family.
#[derive(Debug, Clone)]
pub struct FramedMiniChart {
    pub samples: Vec<f32>,
    pub max_val: f32,
    pub color: Color,
    pub border_color: Color,
    pub fg_on: Color,
    pub is_dark: bool,
}

impl<M> canvas::Program<M, Theme, Renderer> for FramedMiniChart {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w < 10.0 || h < 8.0 {
            return vec![frame.into_geometry()];
        }

        let stroke_w = (h * 0.092).clamp(1.15, 1.65);
        let half_s = stroke_w * 0.5;
        let rect_x = half_s;
        let rect_y = half_s;
        let rect_w = (w - stroke_w).max(6.0);
        let rect_h = (h - stroke_w).max(6.0);
        let radius = (rect_h * 0.30).clamp(3.2, 6.0);

        let body_path = canvas::Path::rounded_rectangle(
            Point::new(rect_x, rect_y),
            Size::new(rect_w, rect_h),
            radius.into(),
        );

        // Subtle translucent glass backdrop matching COSMIC panel depth
        frame.fill(
            &body_path,
            Color {
                a: if self.is_dark { 0.075 } else { 0.06 },
                ..self.fg_on
            },
        );

        // Inner waveform strictly inside halo inset (identical visual grammar to MacBatteryBadge)
        let inset_x = stroke_w * 1.45;
        let inset_y = stroke_w * 1.35;
        let in_x = rect_x + inset_x;
        let in_y = rect_y + inset_y;
        let in_w = (rect_w - inset_x * 2.0).max(2.0);
        let in_h = (rect_h - inset_y * 2.0).max(2.0);

        if !self.samples.is_empty() {
            let scale = self.max_val.max(1.0);
            let n = self.samples.len();
            let bottom_y = in_y + in_h;
            // Gentle baseline floor so idle 1-4% CPU stays visibly alive inside the capsule
            let min_lift = (in_h * 0.14).clamp(1.1, 2.0);
            let usable_h = (in_h - min_lift).max(1.0);

            let points: Vec<Point> = if n == 1 {
                let norm = (self.samples[0] / scale).clamp(0.0, 1.0);
                let y = bottom_y - min_lift - norm * usable_h;
                vec![Point::new(in_x, y), Point::new(in_x + in_w, y)]
            } else {
                self.samples
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        let x = in_x + (i as f32 / (n - 1) as f32) * in_w;
                        let norm = (v / scale).clamp(0.0, 1.0);
                        let y = bottom_y - min_lift - norm * usable_h;
                        Point::new(x, y)
                    })
                    .collect()
            };

            let mut area = canvas::path::Builder::new();
            area.move_to(Point::new(points[0].x, bottom_y));
            for pt in &points {
                area.line_to(*pt);
            }
            area.line_to(Point::new(points[points.len() - 1].x, bottom_y));
            area.close();
            frame.fill(&area.build(), Color { a: 0.38, ..self.color });

            let mut line = canvas::path::Builder::new();
            line.move_to(points[0]);
            for pt in &points[1..] {
                line.line_to(*pt);
            }
            frame.stroke(
                &line.build(),
                canvas::Stroke::default()
                    .with_color(self.color)
                    .with_width(1.4)
                    .with_line_cap(canvas::LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );

            if let Some(&last) = points.last() {
                frame.fill(&canvas::Path::circle(last, 1.35), self.color);
            }
        }

        // Crisp outer capsule border drawn last for razor-sharp Retina edges
        frame.stroke(
            &body_path,
            canvas::Stroke::default()
                .with_color(self.border_color)
                .with_width(stroke_w),
        );

        vec![frame.into_geometry()]
    }
}

/// Battery-matched 14px framed vertical level gauge (for top-bar Memory utilization).
/// Shares identical height, stroke thickness, halo inset, and corner softness with
/// `FramedMiniChart` and `MacBatteryBadge`.
#[derive(Debug, Clone, Copy)]
pub struct FramedLevelGauge {
    pub fraction: f32,
    pub color: Color,
    pub border_color: Color,
    pub fg_on: Color,
    pub is_dark: bool,
}

impl<M> canvas::Program<M, Theme, Renderer> for FramedLevelGauge {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w < 6.0 || h < 8.0 {
            return vec![frame.into_geometry()];
        }

        let stroke_w = (h * 0.092).clamp(1.15, 1.65);
        let half_s = stroke_w * 0.5;
        let rect_x = half_s;
        let rect_y = half_s;
        let rect_w = (w - stroke_w).max(4.0);
        let rect_h = (h - stroke_w).max(6.0);
        let radius = (rect_w * 0.36).clamp(2.4, 4.5);

        let body_path = canvas::Path::rounded_rectangle(
            Point::new(rect_x, rect_y),
            Size::new(rect_w, rect_h),
            radius.into(),
        );

        frame.fill(
            &body_path,
            Color {
                a: if self.is_dark { 0.075 } else { 0.06 },
                ..self.fg_on
            },
        );

        let frac = self.fraction.clamp(0.0, 1.0);
        if frac > 0.01 {
            let halo = stroke_w * 1.15;
            let in_x = rect_x + halo;
            let in_y = rect_y + halo;
            let in_w = (rect_w - halo * 2.0).max(2.0);
            let in_h = (rect_h - halo * 2.0).max(2.0);
            let inner_r = (radius - halo * 0.85).max(1.0);

            let fill_h = (in_h * frac).clamp(inner_r.max(1.8), in_h);
            let fill_y = in_y + (in_h - fill_h);
            let top_r = if frac >= 0.92 {
                inner_r
            } else {
                (inner_r * 0.35).max(0.75)
            };
            let fill_path = canvas::Path::rounded_rectangle(
                Point::new(in_x, fill_y),
                Size::new(in_w, fill_h),
                cosmic::iced::border::Radius {
                    top_left: top_r,
                    top_right: top_r,
                    bottom_right: inner_r,
                    bottom_left: inner_r,
                },
            );
            frame.fill(&fill_path, self.color);
        }

        frame.stroke(
            &body_path,
            canvas::Stroke::default()
                .with_color(self.border_color)
                .with_width(stroke_w),
        );

        vec![frame.into_geometry()]
    }
}

/// Compact 2-line stacked throughput badge (macOS Stats / iStat Menus style) for Network ↓/↑
/// and optional Disk R/W with crisp vector directional glyphs and right-aligned native font.
#[derive(Debug, Clone)]
pub struct StackedRateBadge {
    pub top_value: String,
    pub bottom_value: String,
    pub top_accent: Color,
    pub bottom_accent: Color,
    pub fg_on: Color,
    pub is_network: bool,
}

impl<M> canvas::Program<M, Theme, Renderer> for StackedRateBadge {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w < 18.0 || h < 12.0 {
            return vec![frame.into_geometry()];
        }

        let y_top = h * 0.245;
        let y_bot = h * 0.755;
        let font_px = (h * 0.48).clamp(9.4, 13.5);
        let mut num_font: Font = cosmic::font::default();
        num_font.weight = Weight::Medium;
        let text_col = Color {
            a: 0.95,
            ..self.fg_on
        };

        let text_x = if self.is_network {
            let tri_w = (h * 0.26).clamp(5.0, 7.0);
            let tri_h = (h * 0.20).clamp(3.8, 5.2);
            let cx = tri_w * 0.5 + 0.5;

            // Downward solid triangle (download)
            let mut down = canvas::path::Builder::new();
            down.move_to(Point::new(cx - tri_w * 0.5, y_top - tri_h * 0.45));
            down.line_to(Point::new(cx + tri_w * 0.5, y_top - tri_h * 0.45));
            down.line_to(Point::new(cx, y_top + tri_h * 0.55));
            down.close();
            frame.fill(&down.build(), self.top_accent);

            // Upward solid triangle (upload)
            let mut up = canvas::path::Builder::new();
            up.move_to(Point::new(cx - tri_w * 0.5, y_bot + tri_h * 0.45));
            up.line_to(Point::new(cx + tri_w * 0.5, y_bot + tri_h * 0.45));
            up.line_to(Point::new(cx, y_bot - tri_h * 0.55));
            up.close();
            frame.fill(&up.build(), self.bottom_accent);

            tri_w + 4.5
        } else {
            let mut tag_font: Font = cosmic::font::default();
            tag_font.weight = Weight::Semibold;
            let tag_px = (font_px * 0.90).max(8.5);
            frame.fill_text(canvas::Text {
                content: "R".into(),
                position: Point::new(0.5, y_top),
                color: self.top_accent,
                size: Pixels(tag_px),
                font: tag_font,
                align_x: cosmic::iced::widget::text::Alignment::Left,
                align_y: alignment::Vertical::Center,
                ..Default::default()
            });
            frame.fill_text(canvas::Text {
                content: "W".into(),
                position: Point::new(0.5, y_bot),
                color: self.bottom_accent,
                size: Pixels(tag_px),
                font: tag_font,
                align_x: cosmic::iced::widget::text::Alignment::Left,
                align_y: alignment::Vertical::Center,
                ..Default::default()
            });

            tag_px + 3.0
        };

        // Left-aligned directly beside the directional arrows so short rates ("0B", "21K")
        // never leave an empty gap between the glyph and the value.
        frame.fill_text(canvas::Text {
            content: self.top_value.clone(),
            position: Point::new(text_x, y_top),
            color: text_col,
            size: Pixels(font_px),
            font: num_font,
            align_x: cosmic::iced::widget::text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            ..Default::default()
        });
        frame.fill_text(canvas::Text {
            content: self.bottom_value.clone(),
            position: Point::new(text_x, y_bot),
            color: text_col,
            size: Pixels(font_px),
            font: num_font,
            align_x: cosmic::iced::widget::text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            ..Default::default()
        });

        vec![frame.into_geometry()]
    }
}

pub fn framed_mini_chart<'a, M: 'a>(
    samples: Vec<f32>,
    max_val: f32,
    color: Color,
    border_color: Color,
    fg_on: Color,
    is_dark: bool,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(FramedMiniChart {
        samples,
        max_val,
        color,
        border_color,
        fg_on,
        is_dark,
    })
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .into()
}

pub fn framed_level_gauge<'a, M: 'a>(
    fraction: f32,
    color: Color,
    border_color: Color,
    fg_on: Color,
    is_dark: bool,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(FramedLevelGauge {
        fraction,
        color,
        border_color,
        fg_on,
        is_dark,
    })
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .into()
}

pub fn stacked_rate_badge<'a, M: 'a>(
    top_value: String,
    bottom_value: String,
    top_accent: Color,
    bottom_accent: Color,
    fg_on: Color,
    is_network: bool,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(StackedRateBadge {
        top_value,
        bottom_value,
        top_accent,
        bottom_accent,
        fg_on,
        is_network,
    })
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .into()
}

pub fn area_chart<'a, M: 'a>(chart: AreaChart, width: Length, height: f32) -> Element<'a, M> {
    canvas::Canvas::new(chart)
        .width(width)
        .height(Length::Fixed(height))
        .into()
}

pub fn dual_area_chart<'a, M: 'a>(
    primary: Vec<f32>,
    secondary: Vec<f32>,
    max_val: f32,
    primary_color: Color,
    secondary_color: Color,
    width: Length,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(DualAreaChart {
        primary,
        secondary,
        max_val,
        primary_color,
        secondary_color,
    })
    .width(width)
    .height(Length::Fixed(height))
    .into()
}

pub fn fill_bar<'a, M: 'a>(
    fraction: f32,
    color: Color,
    width: Length,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(FillBar { fraction, color })
        .width(width)
        .height(Length::Fixed(height))
        .into()
}

pub fn segmented_bar<'a, M: 'a>(
    segments: Vec<(f32, Color)>,
    width: Length,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(SegmentedBar { segments })
        .width(width)
        .height(Length::Fixed(height))
        .into()
}
