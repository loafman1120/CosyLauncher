use crate::{CancellationToken, Error, Result, archive};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zip::{ZipWriter, write::SimpleFileOptions};

pub struct Export<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub dependencies: BTreeMap<String, String>,
    pub downloads: Vec<super::PackFile>,
}
impl Export<'_> {
    /// Export only explicitly selected game files. Call on a blocking worker.
    pub fn write(
        &self,
        dir: &Path,
        out: &Path,
        selected: &[String],
        cancel: &CancellationToken,
    ) -> Result<()> {
        if !self.dependencies.contains_key("minecraft") {
            return Err(Error::Invalid("Minecraft dependency"));
        }
        let root = dir.canonicalize()?;
        let mut temp = tempfile::NamedTempFile::new_in(
            out.parent().ok_or(Error::Invalid("pack destination"))?,
        )?;
        let mut zip = ZipWriter::new(temp.as_file_mut());
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut seen = HashSet::new();
        for file in &self.downloads {
            archive::relative(&file.path)?;
            if !seen.insert(file.path.as_str()) {
                return Err(Error::Invalid("duplicate modpack file"));
            }
        }
        let mut buf = vec![0; 65536];
        for name in selected {
            let relative = archive::relative(name)?;
            let top = name
                .split('/')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !matches!(
                top.as_str(),
                "mods"
                    | "config"
                    | "defaultconfigs"
                    | "resourcepacks"
                    | "shaderpacks"
                    | "kubejs"
                    | "scripts"
                    | "options.txt"
            ) || !seen.insert(name.as_str())
            {
                return Err(Error::Invalid("export selection"));
            }
            let path = root.join(relative).canonicalize()?;
            if !path.starts_with(&root) || !path.is_file() {
                return Err(Error::Invalid("export path"));
            }
            let mut input = File::open(path)?;
            zip.start_file(format!("client-overrides/{name}"), options)?;
            loop {
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                zip.write_all(&buf[..n])?;
            }
        }
        zip.start_file("modrinth.index.json", options)?;
        serde_json::to_writer(
            &mut zip,
            &serde_json::json!({"game":"minecraft","formatVersion":1,"name":self.name,"versionId":self.version,"dependencies":self.dependencies,"files":self.downloads}),
        )?;
        zip.finish()?.sync_all()?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        temp.persist_noclobber(out).map_err(|e| e.error)?;
        Ok(())
    }
}
