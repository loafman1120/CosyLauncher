use serde::Deserialize;
#[derive(Deserialize)]
pub(crate) struct Demo {
    pub(crate) account: String,
}
impl Demo {
    pub fn load() -> serde_json::Result<Self> {
        serde_json::from_str(include_str!("../demo.json"))
    }
}
