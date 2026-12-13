//! NBT game data, preserving unrecognized fields.
use crate::{Error, Result};
use fastnbt::Value;
use flate2::read::GzDecoder;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

fn read(path: &Path, compressed: bool) -> Result<Value> {
    let file = File::open(path)?;
    let reader: Box<dyn Read> = if compressed {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut bytes = Vec::new();
    reader.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(Error::Invalid("NBT size"));
    }
    Ok(fastnbt::from_bytes_with_opts(
        &bytes,
        fastnbt::DeOpts::new().max_seq_len(16 * 1024 * 1024),
    )?)
}
fn get<'a>(root: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let mut value = root;
    for key in keys {
        let Value::Compound(map) = value else {
            return None;
        };
        value = map.get(*key)?;
    }
    Some(value)
}
pub struct World {
    pub name: String,
    pub last_played: i64,
    pub version: Option<String>,
    pub seed: Option<i64>,
    pub level: Value,
}
impl World {
    pub fn open(dir: &Path) -> Result<Self> {
        let level = read(&dir.join("level.dat"), true)?;
        let data = get(&level, &["Data"]).ok_or(Error::Invalid("level.dat Data"))?;
        let name = get(data, &["LevelName"])
            .and_then(Value::as_str)
            .ok_or(Error::Invalid("LevelName"))?
            .to_owned();
        let last_played = get(data, &["LastPlayed"])
            .and_then(Value::as_i64)
            .ok_or(Error::Invalid("LastPlayed"))?;
        let version = get(data, &["Version", "Name"])
            .and_then(Value::as_str)
            .map(str::to_owned);
        let mut seed = get(data, &["WorldGenSettings", "seed"]).and_then(Value::as_i64);
        let extra = dir.join("data/minecraft/world_gen_settings.dat");
        if seed.is_none() && extra.try_exists()? {
            seed = get(&read(&extra, true)?, &["data", "seed"]).and_then(Value::as_i64)
        }
        let seed = seed.or_else(|| get(data, &["RandomSeed"]).and_then(Value::as_i64));
        Ok(Self {
            name,
            last_played,
            version,
            seed,
            level,
        })
    }
}
pub struct Servers {
    root: Value,
}
impl Servers {
    pub fn open(path: &Path) -> Result<Self> {
        let root = if path.try_exists()? {
            read(path, false)?
        } else {
            Value::Compound([("servers".into(), Value::List(Vec::new()))].into())
        };
        if !matches!(get(&root, &["servers"]), Some(Value::List(_))) {
            return Err(Error::Invalid("servers.dat"));
        }
        Ok(Self { root })
    }
    pub fn list(&self) -> impl Iterator<Item = (&str, &str)> {
        let entries = match get(&self.root, &["servers"]) {
            Some(Value::List(v)) => v.as_slice(),
            _ => &[],
        };
        entries.iter().filter_map(|item| {
            Some((
                get(item, &["name"])?.as_str()?,
                get(item, &["ip"])?.as_str()?,
            ))
        })
    }
    pub fn add(&mut self, name: &str, address: &str) -> Result<()> {
        if address.trim().is_empty() {
            return Err(Error::Invalid("server address"));
        }
        if let Value::Compound(root) = &mut self.root
            && let Some(Value::List(list)) = root.get_mut("servers")
        {
            list.push(Value::Compound(
                [
                    ("name".into(), Value::String(name.into())),
                    ("ip".into(), Value::String(address.into())),
                ]
                .into(),
            ));
            return Ok(());
        }
        Err(Error::Invalid("servers.dat"))
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut file =
            tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Invalid("servers path"))?)?;
        file.write_all(&fastnbt::to_bytes(&self.root)?)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
pub struct Schematic {
    pub size: [i64; 3],
    pub author: Option<String>,
    pub name: Option<String>,
    pub root: Value,
}
impl Schematic {
    pub fn open(path: &Path) -> Result<Self> {
        let root = read(path, true)?;
        let body = get(&root, &["Schematic"]).unwrap_or(&root);
        let size = if let Some(Value::List(dim)) = get(body, &["size"]) {
            if dim.len() != 3
                || get(body, &["blocks"]).is_none()
                || get(body, &["entities"]).is_none()
            {
                return Err(Error::Invalid("structure"));
            }
            [dim[0].as_i64(), dim[1].as_i64(), dim[2].as_i64()]
        } else if let Some(enclosing) = get(body, &["Metadata", "EnclosingSize"]) {
            ["x", "y", "z"].map(|k| get(enclosing, &[k]).and_then(Value::as_i64))
        } else {
            ["Width", "Height", "Length"].map(|k| get(body, &[k]).and_then(Value::as_i64))
        };
        let [Some(x), Some(y), Some(z)] = size else {
            return Err(Error::Invalid("schematic dimensions"));
        };
        let author = get(body, &["Metadata", "Author"])
            .or_else(|| get(body, &["author"]))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let name = get(body, &["Metadata", "Name"])
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(Self {
            size: [x, y, z],
            author,
            name,
            root,
        })
    }
}
