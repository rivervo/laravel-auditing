//! The middleware that gives audits the request's user, URL, IP address and user agent.

use futures_util::future::BoxFuture;
use http::request::Parts;
use laravel::auth::{Auth, Authenticatable};
use laravel::axum::extract::FromRequestParts;
use laravel::http::{Middleware, Next, Request, Response};
use laravel::model::Model;

use crate::auditable::{RequestInfo, integer_key, remember_request};

/// Finds the logged-in user of a request: its morph name and key.
pub(crate) type ResolveUser = fn(&mut Parts) -> BoxFuture<'_, Option<(String, i64)>>;

/// The logged-in `U` of a request: PHP's `UserResolver`.
pub(crate) fn resolve_user<U: Authenticatable + Model>(parts: &mut Parts) -> BoxFuture<'_, Option<(String, i64)>> {
    Box::pin(async move {
        let auth = Auth::<U>::from_request_parts(parts, &()).await.ok()?;
        let user = auth.user().await.ok()??;
        Some((U::META.morph.to_owned(), integer_key(&user)?))
    })
}

/// Remembers the request's user, full URL, IP address and user agent for the audits made while
/// handling it: PHP's `UserResolver`, `UrlResolver`, `IpAddressResolver` and `UserAgentResolver`.
/// [`AuditingServiceProvider`](crate::AuditingServiceProvider) adds it to the `web` and `api`
/// groups.
#[derive(Clone, Copy)]
pub struct AuditingMiddleware {
    pub(crate) resolve_user: Option<ResolveUser>,
}

impl Middleware for AuditingMiddleware {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let url = request.full_url();
        let ip_address = request.ip().to_string();
        let user_agent = request.header("user-agent").map(str::to_owned);
        let (mut parts, body) = request.into_http().into_parts();
        let user = match self.resolve_user {
            Some(resolve_user) => resolve_user(&mut parts).await,
            None => None,
        };
        remember_request(RequestInfo {
            user,
            url,
            ip_address,
            user_agent,
        });
        let request = Request::from_http(http::Request::from_parts(parts, body));
        Ok(next.run(request).await)
    }
}
