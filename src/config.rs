//! The package's settings: `config/audit.php`.

use laravel::config::Section;

/// The package's settings: `config/audit.php`, with the same defaults.
#[derive(Debug, Clone, Section)]
pub struct AuditConfig {
    /// Turns auditing on or off: `enabled`, `AUDITING_ENABLED`.
    #[env("AUDITING_ENABLED", default = true)]
    pub enabled: bool,

    /// The events that make an audit, `*` matching anything: `events`.
    #[section(default = ["created", "updated", "deleted", "restored"].map(str::to_owned).to_vec())]
    pub events: Vec<String>,

    /// Attributes never audited, unless a model has its own list: `exclude`.
    #[section(default = Vec::new())]
    pub exclude: Vec<String>,

    /// Store audits whose old and new values are both empty: `empty_values`.
    #[section(default = true)]
    pub empty_values: bool,

    /// Events stored even when empty: `allowed_empty_values`.
    #[section(default = vec!["retrieved".to_owned()])]
    pub allowed_empty_values: Vec<String>,

    /// Audit JSON (array) attributes: `allowed_array_values`.
    #[section(default = false)]
    pub allowed_array_values: bool,

    /// Audit the `created_at` and `updated_at` columns: `timestamps`.
    #[section(default = false)]
    pub timestamps: bool,

    /// How many audits to keep per model, `0` for all: `threshold`.
    #[section(default = 0)]
    pub threshold: u64,

    /// Audit writes made outside an HTTP request, such as in commands and jobs: `console`.
    #[section(default = false)]
    pub console: bool,
}

/// The application's settings, or the defaults outside an application.
pub(crate) fn current() -> AuditConfig {
    if laravel::context::Context::current().is_none() {
        return AuditConfig::default();
    }

    laravel::config().get::<AuditConfig>().cloned().unwrap_or_default()
}
