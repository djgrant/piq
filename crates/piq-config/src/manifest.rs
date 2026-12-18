use crate::Input;
use indexmap::IndexMap;
use piq_core::{Collection, Field};
use serde::{de, Deserialize, Deserializer, Serialize};
use serde_json::Value as Json;

/// The manifest format this version reads.
pub const MANIFEST_VERSION: u32 = 1;

/// What a generator writes: a project's collections, and what they depend on.
/// See `spec/README.md` for the format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    /// Everything that could change the manifest if it changed
    #[serde(default)]
    pub inputs: Vec<Input>,
    /// Why the manifest must not be reused, when it depends on something that
    /// `inputs` cannot describe
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncacheable: Option<String>,
    pub collections: IndexMap<String, CollectionEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CollectionEntry {
    /// Files that the engine can query
    Files(Collection),
    /// A collection that only the generator can query
    Host(HostCollection),
}

/// A collection with its own code for running queries, such as a custom
/// resolver. The lists say what queries may name. A list that is absent means
/// that the names are not known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCollection {
    /// Why the engine cannot query it
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Vec<Field>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<Vec<String>>,
}

// Written by hand because serde's untagged enums lose the reason for a failure
impl<'de> Deserialize<'de> for CollectionEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Json::deserialize(deserializer)?;
        if json.get("host").is_some() {
            HostCollection::deserialize(json).map(Self::Host)
        } else {
            Collection::deserialize(json).map(Self::Files)
        }
        .map_err(de::Error::custom)
    }
}
