//! The service provider: `AuditingServiceProvider`.

use laravel::auth::Authenticatable;
use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::event::Dispatcher;
use laravel::foundation::ServiceProvider;
use laravel::model::Model;

use crate::auditable::{Auditable, on_created, on_deleted, on_updated};
use crate::middleware::{AuditingMiddleware, ResolveUser, resolve_user};

type Listen = fn(&mut Dispatcher);

/// Registers the [`AuditConfig`](crate::AuditConfig) section, the `audits` migration, the
/// listeners of each auditable model and the [`AuditingMiddleware`]:
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(
///             AuditingServiceProvider::new()
///                 .user::<User>()
///                 .auditable::<Article>()
///                 .auditable::<Comment>(),
///         );
///     })
/// ```
#[derive(Clone, Default)]
pub struct AuditingServiceProvider {
    listeners: Vec<Listen>,
    resolve_user: Option<ResolveUser>,
}

impl AuditingServiceProvider {
    /// Creates the provider.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Audits `M`'s writes: PHP's `Auditable` trait boots the observer.
    #[must_use]
    pub fn auditable<M: Auditable>(mut self) -> Self {
        self.listeners.push(listen::<M>);
        self
    }

    /// The user type audits record as `user_type` and `user_id`: PHP's `UserResolver`.
    #[must_use]
    pub fn user<U: Authenticatable + Model>(mut self) -> Self {
        self.resolve_user = Some(resolve_user::<U>);
        self
    }
}

fn listen<M: Auditable>(events: &mut Dispatcher) {
    events
        .listen_at_dispatch(on_created::<M>)
        .listen_at_dispatch(on_updated::<M>)
        .listen_at_dispatch(on_deleted::<M>);
}

laravel::db::migrations!(fn migrations = "database/migrations");

impl ServiceProvider for AuditingServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        for listen in &self.listeners {
            listen(app.events());
        }
        let middleware = AuditingMiddleware {
            resolve_user: self.resolve_user,
        };
        app.middleware().web(|web| {
            web.append(middleware);
        });
        app.middleware().api(|api| {
            api.append(middleware);
        });
    }
}
