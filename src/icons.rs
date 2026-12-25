use wox_plugin::WoxImage;

pub const ACTION_COPY_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg>"#;
pub const ACTION_COPY_ORIGINAL_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="8" width="13" height="13" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/><path d="M17 14.5h-5m2.5-2.5L12 14.5l2.5 2.5"/></svg>"#;
pub const ACTION_EXECUTE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2 4.5 13.5h5.5L9 22l10-13h-6z"/></svg>"#;
pub const ACTION_UPDATE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 11a8 8 0 1 0-2.34 5.66M20 4v7h-7"/></svg>"#;
pub const ACTION_PASTE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="7" width="12" height="14" rx="2"/><path d="M9 7V5h6v2M9 13h6M9 17h4"/></svg>"#;
pub const ACTION_POPUP_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 19H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v2"/><rect x="12" y="12" width="9" height="7" rx="1.5"/></svg>"#;
pub const ACTION_EDIT_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--wox-theme-icon-color)" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M13.5 6.5l4 4M4 20h4l10.5-10.5a2.83 2.83 0 1 0-4-4L4 16v4z"/></svg>"#;

pub fn copy_icon() -> WoxImage {
    WoxImage::svg(ACTION_COPY_SVG)
}

pub fn copy_original_icon() -> WoxImage {
    WoxImage::svg(ACTION_COPY_ORIGINAL_SVG)
}

pub fn execute_icon() -> WoxImage {
    WoxImage::svg(ACTION_EXECUTE_SVG)
}

pub fn refresh_icon() -> WoxImage {
    WoxImage::svg(ACTION_UPDATE_SVG)
}

pub fn paste_icon() -> WoxImage {
    WoxImage::svg(ACTION_PASTE_SVG)
}

pub fn popup_icon() -> WoxImage {
    WoxImage::svg(ACTION_POPUP_SVG)
}

pub fn edit_icon() -> WoxImage {
    WoxImage::svg(ACTION_EDIT_SVG)
}
