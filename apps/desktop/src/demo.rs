use serde::Deserialize;
#[derive(Deserialize)]
pub(crate) struct Demo {
    pub(crate) account: String,
    pub(crate) loader: String,
    pub(crate) mods: Vec<Resource>,
}

#[derive(Deserialize)]
pub(crate) struct Resource {
    pub(crate) name: String,
    pub(crate) color: u32,
    pub(crate) category: String,
    pub(crate) description: String,
    pub(crate) versions: Vec<String>,
    pub(crate) downloads: String,
    pub(crate) source: String,
}

impl Demo {
    pub fn load() -> serde_json::Result<Self> {
        serde_json::from_str(include_str!("../demo.json"))
    }
}
