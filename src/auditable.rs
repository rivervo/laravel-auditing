//! `Auditable`: the PHP package's trait, observer and auditor.

use std::net::{IpAddr, Ipv4Addr};

use base64::Engine as _;
use laravel::db::Value;
use laravel::event::Event;
use laravel::model::{Created, Deleted, Model, Updated, create};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

use crate::audit::Audit;
use crate::config::{self, AuditConfig};

const REQUEST_KEY: &str = "laravel_auditing.request";

/// Changes an attribute's value before it's stored: PHP's `AttributeRedactor` and
/// `AttributeEncoder` classes, given in `attributeModifiers`.
#[derive(Debug, Clone, Copy)]
pub enum AttributeModifier {
    /// Keeps the last tenth of the value and masks the rest with `#`: `LeftRedactor`.
    LeftRedactor,
    /// Keeps the first tenth of the value and masks the rest with `#`: `RightRedactor`.
    RightRedactor,
    /// Stores the value base64-encoded: `Base64Encoder`.
    Base64Encoder,
    /// A custom function of the value.
    Custom(fn(&Json) -> Json),
}

impl AttributeModifier {
    /// Applies the modifier to a value.
    #[must_use]
    pub fn apply(&self, value: &Json) -> Json {
        let text = || match value {
            Json::String(text) => text.clone(),
            Json::Null => String::new(),
            other => other.to_string(),
        };
        match self {
            Self::LeftRedactor => Json::String(redact(&text(), true)),
            Self::RightRedactor => Json::String(redact(&text(), false)),
            Self::Base64Encoder => Json::String(base64::engine::general_purpose::STANDARD.encode(text())),
            Self::Custom(modify) => modify(value),
        }
    }
}

/// PHP's `LeftRedactor::redact` and `RightRedactor::redact`, on bytes as `strlen` and `substr`.
fn redact(value: &str, left: bool) -> String {
    let bytes = value.as_bytes();
    let total = bytes.len();
    let tenth = total.div_ceil(10);
    let length = if total > tenth { total - tenth } else { 1 };
    if left {
        let kept = String::from_utf8_lossy(bytes.get(length..).unwrap_or_default()).into_owned();
        format!("{}{kept}", "#".repeat(total.saturating_sub(kept.len())))
    } else {
        let kept = String::from_utf8_lossy(&bytes[..total.saturating_sub(length)]).into_owned();
        format!("{kept}{}", "#".repeat(total.saturating_sub(kept.len())))
    }
}

/// An audit about to be stored: the array PHP's `toAudit()` returns. [`Auditable::transform_audit`]
/// may change it.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingAudit {
    /// `old_values`.
    pub old_values: Map<String, Json>,
    /// `new_values`.
    pub new_values: Map<String, Json>,
    /// `event`.
    pub event: String,
    /// `auditable_type`.
    pub auditable_type: String,
    /// `auditable_id`.
    pub auditable_id: i64,
    /// `user_type`.
    pub user_type: Option<String>,
    /// `user_id`.
    pub user_id: Option<i64>,
    /// `tags`, joined with commas.
    pub tags: Option<String>,
    /// `url`.
    pub url: Option<String>,
    /// `ip_address`.
    pub ip_address: Option<IpAddr>,
    /// `user_agent`.
    pub user_agent: Option<String>,
}

/// An audit was stored: `Audited`.
#[derive(Debug, Clone, Event)]
pub struct Audited {
    /// The audit.
    pub audit: Audit,
}

/// A model whose changes are audited: the PHP package's `Auditable` trait. Implement it, then
/// register the model with
/// [`AuditingServiceProvider::auditable`](crate::AuditingServiceProvider::auditable):
///
/// ```ignore
/// impl Auditable for Article {
///     fn audit_exclude() -> Option<Vec<&'static str>> {
///         Some(vec!["published"])
///     }
/// }
/// ```
pub trait Auditable: Model + Serialize {
    /// Only these attributes are audited, when not empty: `$auditInclude`.
    fn audit_include() -> Vec<&'static str> {
        Vec::new()
    }

    /// These attributes aren't audited: `$auditExclude`. `None` uses the `exclude` setting.
    fn audit_exclude() -> Option<Vec<&'static str>> {
        None
    }

    /// The events audited: `$auditEvents`. `None` uses the `events` setting.
    fn audit_events() -> Option<Vec<&'static str>> {
        None
    }

    /// Audit the timestamps: `$auditTimestamps`. `None` uses the `timestamps` setting.
    fn audit_timestamps() -> Option<bool> {
        None
    }

    /// How many audits to keep: `$auditThreshold`. `None` uses the `threshold` setting.
    fn audit_threshold() -> Option<u64> {
        None
    }

    /// Redactors and encoders by attribute: `$attributeModifiers`.
    fn attribute_modifiers() -> Vec<(&'static str, AttributeModifier)> {
        Vec::new()
    }

    /// Tags stored with each audit: `generateTags`.
    fn generate_tags(&self) -> Vec<String> {
        Vec::new()
    }

    /// Changes an audit before it's stored: `transformAudit`.
    fn transform_audit(&self, _audit: &mut PendingAudit) {}
}

/// What a request tells an audit: the user, URL, IP address and user agent. The
/// [`AuditingMiddleware`](crate::AuditingMiddleware) stores it for the request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RequestInfo {
    pub user: Option<(String, i64)>,
    pub url: String,
    pub ip_address: IpAddr,
    pub user_agent: Option<String>,
}

pub(crate) fn remember_request(info: RequestInfo) {
    laravel::context::add_hidden(REQUEST_KEY, info);
}

fn request_info() -> Option<RequestInfo> {
    laravel::context::Context::current()?;
    laravel::context::get_hidden::<RequestInfo>(REQUEST_KEY)
}

const GLOBALLY_DISABLED_KEY: &str = "laravel_auditing.globally_disabled";

fn disabled_key<M: 'static>() -> String {
    format!("laravel_auditing.disabled.{}", std::any::type_name::<M>())
}

fn flag(key: &str) -> bool {
    laravel::context::Context::current().is_some() && laravel::context::get_hidden::<bool>(key).unwrap_or(false)
}

fn set_flag(key: &str, value: bool) {
    if laravel::context::Context::current().is_some() {
        laravel::context::add_hidden(key, value);
    }
}

/// Stops auditing `M` for the rest of the current request, job or command: `disableAuditing`.
pub fn disable_auditing<M: 'static>() {
    set_flag(&disabled_key::<M>(), true);
}

/// Audits `M` again: `enableAuditing`.
pub fn enable_auditing<M: 'static>() {
    set_flag(&disabled_key::<M>(), false);
}

/// Whether auditing `M` is off: `isAuditingDisabled`.
#[must_use]
pub fn is_auditing_disabled<M: 'static>() -> bool {
    flag(GLOBALLY_DISABLED_KEY) || flag(&disabled_key::<M>())
}

/// Runs `work` without auditing `M`, or any model when `globally`: `withoutAuditing`.
///
/// # Errors
///
/// Returns `work`'s error.
pub async fn without_auditing<M: 'static, T>(
    globally: bool,
    work: impl Future<Output = laravel::Result<T>>,
) -> laravel::Result<T> {
    let was_disabled = flag(&disabled_key::<M>());
    disable_auditing::<M>();
    set_flag(GLOBALLY_DISABLED_KEY, globally);
    let result = work.await;
    set_flag(GLOBALLY_DISABLED_KEY, false);
    if !was_disabled {
        enable_auditing::<M>();
    }
    result
}

/// The model's key as an integer, for `auditable_id`.
pub(crate) fn integer_key<M: Model>(model: &M) -> Option<i64> {
    let key = M::META.key.name();
    let field = M::META.columns.iter().find(|field| field.name == key)?;
    match (field.value)(model) {
        Value::SmallInteger(value) => value.map(i64::from),
        Value::Integer(value) => value.map(i64::from),
        Value::BigInteger(value) => value,
        Value::UnsignedInteger(value) => value.and_then(|value| i64::try_from(value).ok()),
        _ => None,
    }
}

/// A column's value as JSON, as the database stores it.
fn value_to_json(value: &Value<'_>) -> Json {
    fn json<T: Serialize>(value: &Option<T>) -> Json {
        serde_json::to_value(value).unwrap_or(Json::Null)
    }
    match value {
        Value::Boolean(value) => json(value),
        Value::SmallInteger(value) => json(value),
        Value::Integer(value) => json(value),
        Value::BigInteger(value) => json(value),
        Value::UnsignedInteger(value) => json(value),
        Value::Real(value) => json(value),
        Value::Double(value) => json(value),
        Value::Text(value) => json(value),
        Value::Date(value) => value.map_or(Json::Null, |date| Json::String(date.to_string())),
        Value::Time(value) => value.map_or(Json::Null, |time| Json::String(time.to_string())),
        Value::DateTime(value) => value.map_or(Json::Null, |time| {
            Json::String(time.strftime("%Y-%m-%d %H:%M:%S").to_string())
        }),
        Value::Timestamp(value) => value.map_or(Json::Null, |time| {
            Json::String(time.strftime("%Y-%m-%d %H:%M:%S").to_string())
        }),
        Value::Decimal(value) => value
            .as_ref()
            .map_or(Json::Null, |decimal| Json::String(decimal.to_string())),
        Value::Json(value) => json(value),
        Value::Uuid(value) => json(value),
        Value::Ulid(value) => json(value),
        _ => Json::Null,
    }
}

fn is_array_value(value: &Value<'_>) -> bool {
    matches!(value, Value::Json(Some(_))) && matches!(value_to_json(value), Json::Array(_) | Json::Object(_))
}

/// `resolveAuditExclusions` and `isAttributeAuditable`.
fn is_auditable<M: Auditable>(column: &str, value: &Value<'_>, config: &AuditConfig) -> bool {
    let exclude: Vec<String> = M::audit_exclude().map_or_else(
        || config.exclude.clone(),
        |exclude| exclude.into_iter().map(str::to_owned).collect(),
    );
    if exclude.iter().any(|excluded| excluded == column) {
        return false;
    }
    if !M::audit_timestamps().unwrap_or(config.timestamps)
        && (M::META.created_at.is_some_and(|stamp| stamp.name == column)
            || M::META.updated_at.is_some_and(|stamp| stamp.name == column))
    {
        return false;
    }
    if is_array_value(value) && !config.allowed_array_values {
        return false;
    }
    let include = M::audit_include();
    include.is_empty() || include.contains(&column)
}

/// Whether `event` matches one of the audited events, where `*` matches anything.
fn is_event_auditable<M: Auditable>(event: &str, config: &AuditConfig) -> bool {
    let events: Vec<String> = M::audit_events().map_or_else(
        || config.events.clone(),
        |events| events.into_iter().map(str::to_owned).collect(),
    );
    events.iter().any(|pattern| glob_contains(pattern, event))
}

/// PHP's `preg_match('/'.str_replace('*', '.*', $pattern).'/', $event)`: an unanchored match.
fn glob_contains(pattern: &str, event: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        return true;
    }
    let mut rest = event;
    for part in parts {
        match rest.find(part) {
            Some(index) => rest = &rest[index + part.len()..],
            None => return false,
        }
    }
    true
}

fn all_values<M: Auditable>(model: &M, config: &AuditConfig) -> Map<String, Json> {
    let mut values = Map::new();
    for field in M::META.columns {
        let value = (field.value)(model);
        if is_auditable::<M>(field.name, &value, config) {
            values.insert(field.name.to_owned(), value_to_json(&value));
        }
    }
    values
}

/// Records an audit of `model` for `event`: `Auditor::execute`.
///
/// # Errors
///
/// Fails when storing the audit fails.
pub async fn audit<M: Auditable>(
    model: &M,
    event: &str,
    old: Map<String, Json>,
    new: Map<String, Json>,
    custom: bool,
) -> laravel::Result<Option<Audit>> {
    let config = config::current();
    if !config.enabled || is_auditing_disabled::<M>() {
        return Ok(None);
    }
    if !custom && !is_event_auditable::<M>(event, &config) {
        return Ok(None);
    }
    let request = request_info();
    if request.is_none() && !config.console {
        return Ok(None);
    }

    let (mut old, mut new) = (old, new);
    if !custom {
        for (attribute, modifier) in M::attribute_modifiers() {
            for values in [&mut old, &mut new] {
                if let Some(value) = values.get_mut(attribute) {
                    *value = modifier.apply(value);
                }
            }
        }
    }

    if !config.empty_values
        && !config.allowed_empty_values.iter().any(|allowed| allowed == event)
        && old.is_empty()
        && new.is_empty()
    {
        return Ok(None);
    }

    let request = request.unwrap_or_else(|| RequestInfo {
        user: None,
        url: std::env::args().collect::<Vec<_>>().join(" "),
        ip_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
        user_agent: None,
    });
    let tags = model.generate_tags().join(",");
    let mut pending = PendingAudit {
        old_values: old,
        new_values: new,
        event: event.to_owned(),
        auditable_type: M::META.morph.to_owned(),
        auditable_id: integer_key(model).unwrap_or_default(),
        user_type: request.user.as_ref().map(|(morph, _)| morph.clone()),
        user_id: request.user.as_ref().map(|(_, id)| *id),
        tags: (!tags.is_empty()).then_some(tags),
        url: Some(request.url),
        ip_address: Some(request.ip_address),
        user_agent: request.user_agent,
    };
    model.transform_audit(&mut pending);

    let json = |values: &Map<String, Json>| serde_json::to_string(values).unwrap_or_else(|_| "[]".to_owned());
    let stored = create!(Audit {
        user_type: pending.user_type.clone(),
        user_id: pending.user_id,
        event: pending.event.clone(),
        auditable_type: pending.auditable_type.clone(),
        auditable_id: pending.auditable_id,
        old_values: Some(php_json(&json(&pending.old_values))),
        new_values: Some(php_json(&json(&pending.new_values))),
        url: pending.url.clone(),
        ip_address: pending.ip_address,
        user_agent: pending.user_agent.clone(),
        tags: pending.tags.clone(),
    })
    .await?;

    prune::<M>(model, &config).await?;
    laravel::event::dispatch(Audited { audit: stored.clone() }).await?;
    Ok(Some(stored))
}

/// PHP's `json_encode([])` is `[]`, not `{}`.
fn php_json(json: &str) -> String {
    if json == "{}" { "[]".to_owned() } else { json.to_owned() }
}

/// `Database::prune`: keeps the newest `threshold` audits of the model.
async fn prune<M: Auditable>(model: &M, config: &AuditConfig) -> laravel::Result<()> {
    let threshold = M::audit_threshold().unwrap_or(config.threshold);
    if threshold == 0 {
        return Ok(());
    }
    let keep: Vec<i64> = Audit::unordered_of(model)
        .order_by(Audit::id.desc())
        .limit(threshold)
        .pluck(Audit::id)
        .await?;
    Audit::unordered_of(model)
        .filter(Audit::id.is_not_in(keep))
        .delete()
        .await?;
    Ok(())
}

/// Records a custom audit with your own old and new values: PHP's `AuditCustom` event, which
/// `auditAttach` and the other pivot helpers use.
///
/// # Errors
///
/// Fails when storing the audit fails.
pub async fn audit_custom<M: Auditable>(
    model: &M,
    event: &str,
    old: Map<String, Json>,
    new: Map<String, Json>,
) -> laravel::Result<Option<Audit>> {
    audit(model, event, old, new, true).await
}

pub(crate) async fn on_created<M: Auditable>(event: laravel::event::Event<Created<M>>) -> laravel::Result<()> {
    let config = config::current();
    let new = all_values(&event.model, &config);
    audit(&event.model, "created", Map::new(), new, false).await?;
    Ok(())
}

pub(crate) async fn on_updated<M: Auditable>(event: laravel::event::Event<Updated<M>>) -> laravel::Result<()> {
    let config = config::current();
    let mut old = Map::new();
    let mut new = Map::new();
    for change in &event.changes {
        if is_auditable::<M>(change.column, &change.new, &config) {
            old.insert(change.column.to_owned(), value_to_json(&change.old));
            new.insert(change.column.to_owned(), value_to_json(&change.new));
        }
    }
    audit(&event.model, "updated", old, new, false).await?;
    Ok(())
}

pub(crate) async fn on_deleted<M: Auditable>(event: laravel::event::Event<Deleted<M>>) -> laravel::Result<()> {
    let config = config::current();
    let old = all_values(&event.model, &config);
    audit(&event.model, "deleted", old, Map::new(), false).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_like_php() {
        assert_eq!(redact("secret-password", true), "#############rd");
        assert_eq!(redact("secret-password", false), "se#############");
        assert_eq!(redact("a", true), "#");
        assert_eq!(
            AttributeModifier::Base64Encoder.apply(&Json::String("hello".into())),
            "aGVsbG8="
        );
    }

    #[test]
    fn matches_events_like_php() {
        assert!(glob_contains("created", "created"));
        assert!(glob_contains("*ted", "deleted"));
        assert!(glob_contains("*", "anything"));
        assert!(!glob_contains("updated", "created"));
    }
}
