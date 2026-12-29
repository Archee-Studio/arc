#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticAsset {
    pub(crate) content_type: &'static str,
    pub(crate) bytes: &'static [u8],
}

pub(crate) fn lookup_asset(path: &str) -> Option<StaticAsset> {
    match path {
        "/" | "/index.html" => Some(StaticAsset {
            content_type: "text/html; charset=utf-8",
            bytes: include_bytes!("../../assets/index.html"),
        }),
        "/page.css" => Some(StaticAsset {
            content_type: "text/css; charset=utf-8",
            bytes: include_bytes!("../../assets/page.css"),
        }),
        "/materials.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/materials.js"),
        }),
        "/shaders.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/shaders.js"),
        }),
        "/view.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/view.js"),
        }),
        "/glb.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/glb.js"),
        }),
        "/break.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/break.js"),
        }),
        "/knobs.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/knobs.js"),
        }),
        "/box.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/box.js"),
        }),
        "/app.js" => Some(StaticAsset {
            content_type: "application/javascript; charset=utf-8",
            bytes: include_bytes!("../../assets/app.js"),
        }),
        "/archee-sans-400.woff2" => Some(StaticAsset {
            content_type: "font/woff2",
            bytes: include_bytes!("../../assets/archee-sans-400.woff2"),
        }),
        "/archee-sans-500.woff2" => Some(StaticAsset {
            content_type: "font/woff2",
            bytes: include_bytes!("../../assets/archee-sans-500.woff2"),
        }),
        _ => None,
    }
}
