//! Minecraft player texture metadata and image loading.

use crate::{
    Error, Result,
    image::{ImageLoader, ResizeOptions},
};
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A texture exposed by a Minecraft profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Texture {
    pub url: String,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// The texture slots understood by Minecraft profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum TextureType {
    Skin,
    Cape,
    Elytra,
}

/// The player model used by the skin texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureModel {
    Wide,
    Slim,
}

/// Texture metadata returned by Microsoft or Yggdrasil profile APIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTextures {
    pub model: TextureModel,
    pub skin: Option<Texture>,
    pub cape: Option<Texture>,
    pub elytra: Option<Texture>,
}

impl Default for PlayerTextures {
    fn default() -> Self {
        Self {
            model: TextureModel::Wide,
            skin: None,
            cape: None,
            elytra: None,
        }
    }
}

impl PlayerTextures {
    /// Parses the `skins` and `capes` fields returned by Microsoft Services.
    pub fn from_microsoft_profile(profile: &Value) -> Result<Self> {
        let mut textures = Self::default();
        let skins = profile["skins"]
            .as_array()
            .ok_or(Error::Invalid("Minecraft profile skins"))?;
        if let Some(skin) = skins
            .iter()
            .find(|skin| skin["state"].as_str() == Some("ACTIVE"))
            .or_else(|| skins.iter().find(|skin| skin.get("state").is_none()))
        {
            textures.model = if skin["variant"]
                .as_str()
                .is_some_and(|variant| variant.eq_ignore_ascii_case("slim"))
            {
                TextureModel::Slim
            } else {
                TextureModel::Wide
            };
            textures.skin = Some(texture_from_value(skin)?);
        }
        if let Some(cape) = profile["capes"].as_array().and_then(|items| items.first()) {
            textures.cape = Some(texture_from_value(cape)?);
        }
        Ok(textures)
    }

    /// Parses the base64 encoded `textures` property from a Yggdrasil profile.
    pub fn from_yggdrasil_property(encoded: &str) -> Result<Self> {
        let bytes = base64_decode(encoded)?;
        let payload: Value = serde_json::from_slice(&bytes)?;
        let mut textures = Self::default();
        let values = payload["textures"]
            .as_object()
            .ok_or(Error::Invalid("Yggdrasil textures property"))?;
        textures.skin = values.get("SKIN").map(texture_from_value).transpose()?;
        textures.cape = values.get("CAPE").map(texture_from_value).transpose()?;
        textures.elytra = values.get("ELYTRA").map(texture_from_value).transpose()?;
        if textures
            .skin
            .as_ref()
            .and_then(|texture| texture.metadata.get("model"))
            .is_some_and(|model| model == "slim")
        {
            textures.model = TextureModel::Slim;
        }
        Ok(textures)
    }

    /// Parses a Yggdrasil profile object whose properties contain `textures`.
    pub fn from_yggdrasil_profile(profile: &Value) -> Result<Self> {
        let properties = profile["properties"]
            .as_array()
            .ok_or(Error::Invalid("Yggdrasil profile properties"))?;
        let property = properties
            .iter()
            .find(|property| property["name"].as_str() == Some("textures"))
            .ok_or(Error::Invalid("Yggdrasil textures property"))?;
        let encoded = property["value"]
            .as_str()
            .ok_or(Error::Invalid("Yggdrasil textures property"))?;
        Self::from_yggdrasil_property(encoded)
    }

    /// Downloads and decodes all present texture images.
    pub async fn load_images(
        &self,
        loader: &ImageLoader,
        options: ResizeOptions,
    ) -> Result<LoadedPlayerTextures> {
        let skin = load_texture(loader, self.skin.as_ref(), options).await?;
        let cape = load_texture(loader, self.cape.as_ref(), options).await?;
        let elytra = load_texture(loader, self.elytra.as_ref(), options).await?;
        Ok(LoadedPlayerTextures {
            model: self.model,
            skin,
            cape,
            elytra,
        })
    }
}

/// Decoded images associated with a player texture set.
#[derive(Debug)]
pub struct LoadedPlayerTextures {
    pub model: TextureModel,
    pub skin: Option<DynamicImage>,
    pub cape: Option<DynamicImage>,
    pub elytra: Option<DynamicImage>,
}

async fn load_texture(
    loader: &ImageLoader,
    texture: Option<&Texture>,
    options: ResizeOptions,
) -> Result<Option<DynamicImage>> {
    let Some(texture) = texture else {
        return Ok(None);
    };
    loader.load_url(&texture.url, options).await.map(Some)
}

fn texture_from_value(value: &Value) -> Result<Texture> {
    let url = value["url"].as_str().ok_or(Error::Invalid("texture URL"))?;
    let parsed = reqwest::Url::parse(url).map_err(|_| Error::Invalid("texture URL"))?;
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() {
        return Err(Error::Invalid("texture URL"));
    }
    let metadata = value["metadata"]
        .as_object()
        .map(|values| {
            values
                .iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|value| (key.clone(), value.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Texture {
        url: parsed.to_string(),
        metadata,
    })
}

fn base64_decode(value: &str) -> Result<Vec<u8>> {
    let mut output = Vec::with_capacity(value.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u8;
    for byte in value.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err(Error::Invalid("textures property encoding")),
        } as u32;
        buffer = (buffer << 6) | digit;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn microsoft_profile_should_parse_skin_variant_and_cape() -> Result<()> {
        let textures = PlayerTextures::from_microsoft_profile(&json!({
            "skins": [
                {"url": "https://textures.minecraft.net/texture/old", "state": "INACTIVE"},
                {"url": "https://textures.minecraft.net/texture/skin", "variant": "slim", "state": "ACTIVE"}
            ],
            "capes": [{"url": "https://textures.minecraft.net/texture/cape"}]
        }))?;
        assert_eq!(textures.model, TextureModel::Slim);
        assert_eq!(
            textures.skin.as_ref().map(|texture| texture.url.as_str()),
            Some("https://textures.minecraft.net/texture/skin")
        );
        assert!(textures.cape.is_some());
        Ok(())
    }

    #[test]
    fn yggdrasil_property_should_parse_texture_metadata() -> Result<()> {
        let payload = r#"{"textures":{"SKIN":{"url":"https://textures.minecraft.net/texture/skin","metadata":{"model":"slim"}}}}"#;
        let encoded = base64_encode(payload.as_bytes());
        let textures = PlayerTextures::from_yggdrasil_property(&encoded)?;
        assert_eq!(textures.model, TextureModel::Slim);
        assert!(textures.skin.is_some());
        Ok(())
    }

    fn base64_encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut output = String::new();
        for chunk in bytes.chunks(3) {
            let value = (u32::from(chunk[0]) << 16)
                | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
                | u32::from(*chunk.get(2).unwrap_or(&0));
            output.push(TABLE[((value >> 18) & 63) as usize] as char);
            output.push(TABLE[((value >> 12) & 63) as usize] as char);
            output.push(if chunk.len() > 1 {
                TABLE[((value >> 6) & 63) as usize] as char
            } else {
                '='
            });
            output.push(if chunk.len() > 2 {
                TABLE[(value & 63) as usize] as char
            } else {
                '='
            });
        }
        output
    }
}
