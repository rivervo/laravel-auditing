//! `Audit`: the PHP package's model.

use std::net::IpAddr;

use indexmap::IndexMap;
use laravel::db::Builder;
use laravel::model::{Model, model};
use laravel::time::Timestamp;
use serde_json::{Map, Value};

/// An audit record: the PHP package's `Audit` model, in the `audits` table.
#[model(table = "audits")]
pub struct Audit {
    /// The key.
    pub id: i64,
    /// The morph name of the user who made the change.
    pub user_type: Option<String>,
    /// The key of the user who made the change.
    pub user_id: Option<i64>,
    /// The event: `created`, `updated`, `deleted` or a custom one.
    pub event: String,
    /// The morph name of the audited model.
    pub auditable_type: String,
    /// The key of the audited model.
    pub auditable_id: i64,
    /// The old values, as JSON.
    pub old_values: Option<String>,
    /// The new values, as JSON.
    pub new_values: Option<String>,
    /// The URL of the request, or the command line.
    pub url: Option<String>,
    /// The client's IP address. PostgreSQL stores it as `inet`, as the PHP package's migration does.
    pub ip_address: Option<IpAddr>,
    /// The client's user agent.
    pub user_agent: Option<String>,
    /// The tags, joined with commas.
    pub tags: Option<String>,
    /// `created_at`.
    pub created_at: Option<Timestamp>,
    /// `updated_at`.
    pub updated_at: Option<Timestamp>,
}

fn values(json: Option<&str>) -> Map<String, Value> {
    json.and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default()
}

impl Audit {
    /// The old values, by attribute.
    #[must_use]
    pub fn old(&self) -> Map<String, Value> {
        values(self.old_values.as_deref())
    }

    /// The new values, by attribute.
    #[must_use]
    pub fn new_values_map(&self) -> Map<String, Value> {
        values(self.new_values.as_deref())
    }

    /// Each changed attribute with its `old` and `new` values: `getModified`. The new values come
    /// first, as in PHP.
    #[must_use]
    pub fn get_modified(&self) -> IndexMap<String, Map<String, Value>> {
        let mut modified: IndexMap<String, Map<String, Value>> = IndexMap::new();
        for (key, value) in self.new_values_map() {
            modified.entry(key).or_default().insert("new".to_owned(), value);
        }
        for (key, value) in self.old() {
            modified.entry(key).or_default().insert("old".to_owned(), value);
        }
        modified
    }

    /// The audit's own data: `getMetadata`, without the user's attributes.
    #[must_use]
    pub fn get_metadata(&self) -> Map<String, Value> {
        let date = |time: Option<Timestamp>| {
            time.map_or(Value::Null, |time| {
                Value::String(time.strftime("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
            })
        };
        let mut metadata = Map::new();
        metadata.insert("audit_id".to_owned(), self.id.into());
        metadata.insert("audit_event".to_owned(), self.event.clone().into());
        metadata.insert("audit_tags".to_owned(), self.tags.clone().into());
        metadata.insert("audit_created_at".to_owned(), date(self.created_at));
        metadata.insert("audit_updated_at".to_owned(), date(self.updated_at));
        metadata.insert("user_id".to_owned(), self.user_id.into());
        metadata.insert("user_type".to_owned(), self.user_type.clone().into());
        metadata.insert(
            "audit_ip_address".to_owned(),
            self.ip_address.map(|ip| ip.to_string()).into(),
        );
        metadata.insert("audit_user_agent".to_owned(), self.user_agent.clone().into());
        metadata.insert("audit_url".to_owned(), self.url.clone().into());
        metadata
    }

    /// The tags: `getTags`.
    #[must_use]
    pub fn get_tags(&self) -> Vec<String> {
        self.tags
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The audits of `model`, newest last: the `audits()` relation of PHP's `Auditable`.
    pub fn of<M: Model>(model: &M) -> Builder<Self> {
        Self::unordered_of(model).order_by(Self::id.asc())
    }

    /// The audits of `model`, in no particular order.
    pub(crate) fn unordered_of<M: Model>(model: &M) -> Builder<Self> {
        let key = crate::auditable::integer_key(model);
        Self::query()
            .filter(Self::auditable_type.eq(M::META.morph.to_owned()))
            .filter(Self::auditable_id.eq(key.unwrap_or_default()))
    }
}
