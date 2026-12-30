//! A port of the PHP package's `AuditingTest` and `AuditTest`, where they map.

use laravel::model::{create, model, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_auditing::{
    AttributeModifier, Audit, AuditConfig, Auditable, AuditingServiceProvider, PendingAudit, audit_custom,
    without_auditing,
};
use serde_json::{Map, json};

#[model]
pub struct Article {
    pub id: i32,
    pub title: String,
    pub content: String,
    pub published: bool,
    pub reviewed_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Auditable for Article {
    fn generate_tags(&self) -> Vec<String> {
        vec!["news".to_owned(), "featured".to_owned()]
    }
}

#[model(table = "articles")]
pub struct ArticleExcludes {
    pub id: i32,
    pub title: String,
    pub content: String,
    pub published: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Auditable for ArticleExcludes {
    fn audit_exclude() -> Option<Vec<&'static str>> {
        Some(vec!["published"])
    }

    fn audit_threshold() -> Option<u64> {
        Some(2)
    }

    fn attribute_modifiers() -> Vec<(&'static str, AttributeModifier)> {
        vec![
            ("title", AttributeModifier::LeftRedactor),
            ("content", AttributeModifier::Base64Encoder),
        ]
    }

    fn transform_audit(&self, audit: &mut PendingAudit) {
        audit.url = Some("transformed".to_owned());
    }
}

laravel::db::migrations!(fn migrations = "tests/database/migrations");

fn configure(config: impl Fn(&mut AuditConfig) + Send + Sync + 'static) -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("DATABASE_URL", "sqlite::memory:")])
        .with_providers(|providers| {
            providers.add(
                AuditingServiceProvider::new()
                    .auditable::<Article>()
                    .auditable::<ArticleExcludes>(),
            );
        })
        .with_config(move |settings, _| config(settings.section_mut::<AuditConfig>()))
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/articles", async || -> laravel::Result<String> {
                    let article = article().await;
                    Ok(article.id.to_string())
                });
            });
        })
        .with_migrations(migrations())
        .refresh_database()
}

/// Model writes in tests happen outside a request, as PHP's tests with `audit.console` on.
fn create() -> Application {
    configure(|config| config.console = true).create()
}

async fn article() -> Article {
    create!(Article {
        title: "How To Audit Eloquent Models",
        content: "First step: install the laravel-auditing package.",
        published: false
    })
    .await
    .expect("an article")
}

#[laravel::test(app = create)]
async fn it_will_audit_models_when_created_updated_and_deleted(_app: Application) -> laravel::Result<()> {
    let mut article = article().await;
    let audits = Audit::of(&article).get().await?;
    assert_eq!(audits.len(), 1);
    let created = &audits[0];
    assert_eq!(created.event, "created");
    assert_eq!(created.auditable_type, "article");
    assert_eq!(created.old_values.as_deref(), Some("[]"));
    let new = created.new_values_map();
    assert_eq!(new["title"], json!("How To Audit Eloquent Models"));
    assert_eq!(new["published"], json!(false));
    assert!(!new.contains_key("created_at"));
    assert_eq!(created.get_tags(), ["news", "featured"]);
    assert_eq!(created.ip_address, Some("127.0.0.1".parse().unwrap()));

    update!(article { title: "Audit Models" }).await?;
    let updated = Audit::of(&article).get().await?.pop().expect("an update audit");
    assert_eq!(updated.event, "updated");
    let modified = updated.get_modified();
    assert_eq!(modified.len(), 1);
    assert_eq!(modified["title"]["old"], json!("How To Audit Eloquent Models"));
    assert_eq!(modified["title"]["new"], json!("Audit Models"));

    let copy = article.clone();
    article.delete().await?;
    let deleted = Audit::of(&copy).get().await?.pop().expect("a delete audit");
    assert_eq!(deleted.event, "deleted");
    assert_eq!(deleted.new_values.as_deref(), Some("[]"));
    assert_eq!(deleted.old()["title"], json!("Audit Models"));
    Ok(())
}

fn create_without_console() -> Application {
    configure(|_| {}).create()
}

#[laravel::test(app = create_without_console)]
async fn it_will_not_audit_outside_requests_unless_console_is_on(_app: Application) -> laravel::Result<()> {
    let article = article().await;
    assert!(Audit::of(&article).get().await?.is_empty());
    Ok(())
}

fn create_disabled() -> Application {
    configure(|config| {
        config.console = true;
        config.enabled = false;
    })
    .create()
}

#[laravel::test(app = create_disabled)]
async fn it_will_not_audit_when_disabled(_app: Application) -> laravel::Result<()> {
    let article = article().await;
    assert!(Audit::of(&article).get().await?.is_empty());
    Ok(())
}

fn create_with_timestamps() -> Application {
    configure(|config| {
        config.console = true;
        config.timestamps = true;
        config.events = vec!["created".to_owned()];
    })
    .create()
}

#[laravel::test(app = create_with_timestamps)]
async fn it_audits_timestamps_and_only_the_configured_events(_app: Application) -> laravel::Result<()> {
    let mut article = article().await;
    update!(article { title: "Changed" }).await?;
    let audits = Audit::of(&article).get().await?;
    assert_eq!(audits.len(), 1);
    assert!(audits[0].new_values_map().contains_key("created_at"));
    Ok(())
}

fn create_without_empty() -> Application {
    configure(|config| {
        config.console = true;
        config.empty_values = false;
    })
    .create()
}

#[laravel::test(app = create_without_empty)]
async fn empty_audits_are_skipped_when_empty_values_is_off(_app: Application) -> laravel::Result<()> {
    let article = article().await;
    audit_custom(&article, "custom", Map::new(), Map::new()).await?;
    assert_eq!(Audit::of(&article).get().await?.len(), 1);
    Ok(())
}

#[laravel::test(app = create)]
async fn excludes_modifiers_threshold_and_transform(_app: Application) -> laravel::Result<()> {
    let mut article = create!(ArticleExcludes {
        title: "secret-password",
        content: "hello",
        published: true
    })
    .await?;
    let audit = Audit::of(&article).get().await?.pop().expect("an audit");
    let new = audit.new_values_map();
    assert!(!new.contains_key("published"));
    assert_eq!(new["title"], json!("#############rd"));
    assert_eq!(new["content"], json!("aGVsbG8="));
    assert_eq!(audit.url.as_deref(), Some("transformed"));

    update!(article { content: "a" }).await?;
    update!(article { content: "b" }).await?;
    let audits = Audit::of(&article).get().await?;
    assert_eq!(audits.len(), 2);
    assert!(audits.iter().all(|audit| audit.event == "updated"));
    Ok(())
}

#[laravel::test(app = create)]
async fn custom_audits_and_without_auditing(_app: Application) -> laravel::Result<()> {
    let article = article().await;
    let mut new = Map::new();
    new.insert("categories".to_owned(), json!([1, 2]));
    let audit = audit_custom(&article, "attach", Map::new(), new)
        .await?
        .expect("an audit");
    assert_eq!(audit.event, "attach");
    assert_eq!(audit.new_values_map()["categories"], json!([1, 2]));

    let quiet = without_auditing::<Article, _>(false, async { Ok(self::article().await) }).await?;
    assert!(Audit::of(&quiet).get().await?.is_empty());
    let after = self::article().await;
    assert_eq!(Audit::of(&after).get().await?.len(), 1);

    let metadata = audit.get_metadata();
    assert_eq!(metadata["audit_event"], json!("attach"));
    assert_eq!(metadata["user_id"], json!(null));
    Ok(())
}

#[laravel::test(app = create_without_console)]
async fn requests_are_audited_with_their_url_ip_and_user_agent(app: Application) -> laravel::Result<()> {
    let response = app.post("/api/articles").header("user-agent", "TestBrowser").await;
    response.assert_ok();
    let id: i32 = response.text().parse().expect("an id");
    let article = Article::query().find_or_fail(id).await?;
    let audit = Audit::of(&article).get().await?.pop().expect("an audit");
    assert!(
        audit.url.as_deref().is_some_and(|url| url.ends_with("/api/articles")),
        "{:?}",
        audit.url
    );
    assert!(audit.ip_address.is_some());
    assert_eq!(audit.user_agent.as_deref(), Some("TestBrowser"));
    assert_eq!(audit.user_id, None);
    Ok(())
}
