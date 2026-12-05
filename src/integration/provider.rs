use ::laravel::config::{Config, Env};
use ::laravel::container::{Container, Registrar};
use ::laravel::foundation::ServiceProvider;

use crate::client::PaytrClient;
use crate::integration::config::PaytrConfig;
use crate::integration::transport::LaravelTransport;

/// Registers the `paytr` config section, the package's migration (`paytr_payments`) and the [`PaytrClient`]
/// singleton, which sends through the framework's HTTP client.
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(laravel_paytr::PaytrServiceProvider);
/// })
/// ```
///
/// Then run `laravel migrate`, and add the callback route (see [`handle_callback`](crate::handle_callback)). Resolve the
/// client with `laravel::resolve::<PaytrClient>().await?` or `Inject<PaytrClient>`.
///
/// Booting fails on an invalid setting (a non-numeric `PAYTR_MERCHANT_ID`, an unknown `PAYTR_LANG`, a plain-http
/// `PAYTR_BASE_URL`). Missing credentials do not stop the boot; every call then fails with
/// [`Error::NotConfigured`](crate::Error::NotConfigured).
#[derive(Debug, Clone, Copy, Default)]
pub struct PaytrServiceProvider;

::laravel::db::migrations!(fn migrations = "database/migrations");

impl ServiceProvider for PaytrServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());

        app.singleton(async |app| {
            let settings = app
                .config()
                .section::<PaytrConfig>()
                .settings()
                .map_err(|error| ::laravel::Error::msg(format!("paytr: {error}")))?;

            PaytrClient::with_transport(settings, LaravelTransport)
                .map_err(|error| ::laravel::Error::msg(format!("paytr: {error}")))
        });

        app.discover(env!("CARGO_CRATE_NAME"));
    }

    async fn boot(&self, app: &Container) -> ::laravel::Result<()> {
        let settings = app
            .config()
            .section::<PaytrConfig>()
            .settings()
            .map_err(|error| ::laravel::Error::msg(format!("paytr: {error}")))?;

        settings
            .validate()
            .map_err(|error| ::laravel::Error::msg(format!("paytr: {error}")))?;

        if !settings.is_configured() {
            tracing::warn!("paytr: PAYTR_MERCHANT_ID, PAYTR_MERCHANT_KEY or PAYTR_MERCHANT_SALT is not set");
        }

        Ok(())
    }
}
