# Auditing for Laravel Rust

`laravel-auditing` is a port of [owen-it/laravel-auditing](https://github.com/owen-it/laravel-auditing) to [Laravel Rust](https://crates.io/crates/laravel-rust). It records every change of your models, with the user who made it, the URL, the IP address and the user agent, in an `audits` table.

> [!NOTE]
> This is a community port maintained by [Rivervo](https://github.com/rivervo). It is not an official package of owen-it. It follows owen-it/laravel-auditing **14.0.7**: the same `audits` table, events, settings and defaults, include and exclude lists, redactors and encoder, tags, threshold and `transformAudit`, with Rust naming. All credit for the design goes to the package's authors and contributors.

- [Installation](#installation)
- [Making a model auditable](#making-a-model-auditable)
- [Reading audits](#reading-audits)
- [Customizing what is audited](#customizing-what-is-audited)
- [Custom audits](#custom-audits)
- [Turning auditing off](#turning-auditing-off)
- [Settings](#settings)
- [Testing](#testing)
- [Differences from PHP](#differences-from-php)
- [Not yet ported (planned for a later release)](#not-yet-ported-planned-for-a-later-release)
- [License](#license)

## Installation

```shell
cargo add laravel-auditing
```

Register the service provider in `src/app.rs` with your user type and auditable models. It adds the `audits` migration and a middleware in the `web` and `api` groups that gives audits the request's user, URL, IP address and user agent:

```rust
use laravel_auditing::AuditingServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(
            AuditingServiceProvider::new()
                .user::<User>()
                .auditable::<Article>(),
        );
    })
```

Then run your migrations.

## Making a model auditable

```rust
use laravel_auditing::Auditable;

impl Auditable for Article {}
```

Creating, updating and deleting the model through `create!`, `update!` and `delete` now records `created`, `updated` and `deleted` audits. An update records only the changed columns, with their old and new values. As in PHP, the timestamps and JSON columns aren't audited unless you turn them on.

As in PHP, writes outside an HTTP request (commands, jobs, tests) are only audited with the `console` setting on.

## Reading audits

```rust
use laravel_auditing::Audit;

let audits = Audit::of(&article).get().await?;
let audit = &audits[0];

audit.event;              // "updated"
audit.get_modified();     // {"title": {"old": "...", "new": "..."}}
audit.get_metadata();     // audit_id, audit_event, audit_url, user_id, ...
audit.get_tags();
audit.old();              // old values
audit.new_values_map();   // new values
```

## Customizing what is audited

Override the trait's methods, PHP's model properties:

```rust
impl Auditable for Article {
    fn audit_include() -> Vec<&'static str> { vec!["title", "content"] }           // $auditInclude
    fn audit_exclude() -> Option<Vec<&'static str>> { Some(vec!["published"]) }   // $auditExclude
    fn audit_events() -> Option<Vec<&'static str>> { Some(vec!["created", "updated"]) } // $auditEvents
    fn audit_timestamps() -> Option<bool> { Some(true) }                          // $auditTimestamps
    fn audit_threshold() -> Option<u64> { Some(10) }                              // $auditThreshold

    fn attribute_modifiers() -> Vec<(&'static str, AttributeModifier)> {
        vec![
            ("password", AttributeModifier::LeftRedactor),
            ("token", AttributeModifier::Base64Encoder),
        ]
    }

    fn generate_tags(&self) -> Vec<String> {
        vec!["news".to_owned()]
    }

    fn transform_audit(&self, audit: &mut PendingAudit) {
        audit.url = None;
    }
}
```

Events can use `*`, such as `*ed`, as in PHP.

## Custom audits

Record your own event with your own values, as PHP's `AuditCustom` event and the `auditAttach`/`auditSync` helpers do:

```rust
laravel_auditing::audit_custom(&article, "attach", old, new).await?;
```

## Turning auditing off

```rust
use laravel_auditing::{disable_auditing, enable_auditing, without_auditing};

disable_auditing::<Article>();
enable_auditing::<Article>();

without_auditing::<Article, _>(false, async {
    // Article writes here aren't audited; pass true to stop every model's audits
    Ok(())
})
.await?;
```

## Settings

The `AuditConfig` section is PHP's `config/audit.php`:

| Field | PHP setting | Default |
| --- | --- | --- |
| `enabled` | `enabled` (`AUDITING_ENABLED`) | `true` |
| `events` | `events` | `created`, `updated`, `deleted`, `restored` |
| `exclude` | `exclude` | none |
| `empty_values` | `empty_values` | `true` |
| `allowed_empty_values` | `allowed_empty_values` | `retrieved` |
| `allowed_array_values` | `allowed_array_values` | `false` |
| `timestamps` | `timestamps` | `false` |
| `threshold` | `threshold` | `0` (keep all) |
| `console` | `console` | `false` |

The `Audited` event is dispatched after each audit is stored.

## Testing

```shell
cargo test --all-features
```

## Differences from PHP

- Models are registered with `AuditingServiceProvider::auditable::<M>()`; PHP's trait registers itself.
- `auditable_type` and `user_type` store morph names (snake case struct names by default), not class names. Audited models need integer keys.
- The user is the one logged in through the session guard of the type given to `user::<U>()`; PHP checks the `web` and `api` guards.
- `old_values` and `new_values` hold values as the database stores them; reading an audit doesn't cast them back through the model.
- `get_metadata` leaves out the user's attributes (`user_*`), since the user isn't loaded.
- `AttributeModifier::Custom` takes a function instead of a redactor or encoder class.
- `disable_auditing`, `enable_auditing` and `without_auditing` apply to the current request, job or command, since a Rust server handles many requests in one process; in PHP they're static for the process.

## Not yet ported (planned for a later release)

- `transitionTo` (setting a model's attributes back to an audit's values).
- The `restored` and `retrieved` events: Laravel Rust has no soft deletes or retrieved events.
- Strict mode (`$hidden` and `$visible`).
- Queued audits (`queue.enable`), other drivers, and a custom audit model or table name.
- The `Auditing` event that can cancel an audit, and the `audit:install` / `make:audit-driver` / `make:audit-resolver` commands.
- The pivot helpers (`auditAttach`, `auditDetach`, `auditSync`): use `audit_custom`.

## License

MIT. See [LICENSE.md](LICENSE.md).
