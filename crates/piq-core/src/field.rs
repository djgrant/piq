use serde::de::{value::MapAccessDeserializer, Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// A frontmatter field. Only the name affects queries. The rest tells people
/// and agents what to expect, and documents are not checked against it.
///
/// In JSON this is an object, or just the name when there are no details.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Field {
    pub name: String,
    /// `None` when the type is not known, or is not a plain JSON type
    pub kind: Option<FieldType>,
    /// Whether documents may leave the field out
    pub optional: bool,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldType {
    String,
    Number,
    Boolean,
    Array,
    Object,
}

impl FieldType {
    pub fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Array => "array",
            Self::Object => "object",
        }
    }
}

impl Field {
    /// Returns whether more than the name is known.
    pub fn has_details(&self) -> bool {
        self.kind.is_some() || self.optional || self.description.is_some()
    }
}

impl From<&str> for Field {
    fn from(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Details {
    name: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    kind: Option<FieldType>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

impl Serialize for Field {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !self.has_details() {
            return serializer.serialize_str(&self.name);
        }
        Details {
            name: self.name.clone(),
            kind: self.kind,
            optional: self.optional,
            description: self.description.clone(),
        }
        .serialize(serializer)
    }
}

// Written by hand because serde's untagged enums lose the reason for a failure
impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FieldVisitor;

        impl<'de> Visitor<'de> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a field's name, or an object with its name")
            }

            fn visit_str<E: Error>(self, name: &str) -> Result<Field, E> {
                Ok(name.into())
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Field, A::Error> {
                let details = Details::deserialize(MapAccessDeserializer::new(map))?;
                Ok(Field {
                    name: details.name,
                    kind: details.kind,
                    optional: details.optional,
                    description: details.description,
                })
            }
        }

        deserializer.deserialize_any(FieldVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::Field;

    #[test]
    fn json_keeps_the_short_form() {
        let json =
            r#"["a",{"name":"b","type":"number"},{"name":"c","optional":true,"description":"C"}]"#;
        let fields: Vec<Field> = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&fields).unwrap(), json);
        // An object without details means the same as the name
        let field: Field = serde_json::from_str(r#"{"name":"a"}"#).unwrap();
        assert_eq!(field, "a".into());
    }

    #[test]
    fn errors_name_the_problem() {
        let error = |json| serde_json::from_str::<Field>(json).unwrap_err().to_string();
        assert!(error(r#"{"name":"a","type":"date"}"#).contains("unknown variant `date`"));
        assert!(error(r#"{"type":"string"}"#).contains("missing field `name`"));
        assert!(error(r#"{"name":"a","kind":"string"}"#).contains("unknown field `kind`"));
        assert!(error("1").contains("a field's name"));
    }
}
