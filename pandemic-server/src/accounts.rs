//! Shared accounts (design doc §8): token checks, bot account IDs, the health
//! gate for rated play and the match ledger's background delivery. Only
//! present when `ACCOUNTS_INTERNAL_URL` is set; without it the server keeps
//! its room-token behavior unchanged.

use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use game_accounts::client::{BackgroundTasks, unix_now};
use game_accounts::{
    AccountId, AccountsClient, AuthError, BotProfile, ClientConfig, Health, HttpTransport, Player,
};
use pandemic_core::bot::Strategy;
use tokio::task::JoinHandle;

use crate::store::Store;

/// The rating pool of rated Pandemic rooms (§7.7).
pub const POOL: &str = "pandemic:coop";

/// Whether a failed check says nothing about the player: the server has lost
/// touch with accounts, or has not heard of the signing key yet.
pub fn cannot_check(error: &AuthError) -> bool {
    matches!(
        error,
        AuthError::NeedsSnapshot | AuthError::UnknownKey | AuthError::InvalidJwks
    )
}

pub struct Accounts {
    pub client: AccountsClient,
    /// Browser-facing accounts origin, for the sign-in frame.
    pub public_url: String,
    /// Rated rooms may be created (`PANDEMIC_RATED_ROOMS=1`).
    pub rated_rooms: bool,
    bots: RwLock<Vec<BotProfile>>,
    tasks: Mutex<Option<(BackgroundTasks, JoinHandle<()>)>>,
}

impl Accounts {
    pub fn new(client: AccountsClient, public_url: String, rated_rooms: bool) -> Arc<Self> {
        Arc::new(Self {
            client,
            public_url,
            rated_rooms,
            bots: RwLock::new(Vec::new()),
            tasks: Mutex::new(None),
        })
    }

    /// Connect from the environment when `ACCOUNTS_INTERNAL_URL` is set.
    /// Any other missing or bad setting is an error, so a misconfigured
    /// server fails at startup instead of silently running without accounts.
    pub async fn from_env(store: Option<&Store>) -> Result<Option<Arc<Self>>, String> {
        if std::env::var("ACCOUNTS_INTERNAL_URL").is_err() {
            return Ok(None);
        }
        let config = ClientConfig::from_env().map_err(|e| e.to_string())?;
        let store = store.ok_or("accounts need STATE_DIR for the match ledger")?;
        let transport = HttpTransport::new(&config.internal_url, config.credential)
            .map_err(|e| e.to_string())?;
        let public_url = config.public_url.trim_end_matches('/').to_string();
        let client = AccountsClient::with_transport(
            &public_url,
            &config.game_id,
            store.accounts_store(),
            Arc::new(transport),
            unix_now(),
        )
        .await
        .map_err(|e| e.to_string())?;
        let rated = std::env::var("PANDEMIC_RATED_ROOMS").is_ok_and(|v| v == "1" || v == "true");
        Ok(Some(Self::new(client, public_url, rated)))
    }

    /// Start delivery, health polling, the event stream and the bot cache.
    pub async fn start(self: &Arc<Self>) {
        self.refresh_bots(true).await;
        let background = self.client.start();
        let me = Arc::downgrade(self);
        let bots = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let Some(me) = me.upgrade() else { return };
                me.refresh_bots(false).await;
            }
        });
        *self.tasks.lock().unwrap_or_else(|e| e.into_inner()) = Some((background, bots));
    }

    /// Stop the background tasks and note a clean shutdown for clock credit.
    pub async fn shutdown(&self) {
        if let Some((background, bots)) =
            self.tasks.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            bots.abort();
            drop(background);
        }
        if let Err(e) = self.client.store().record_shutdown(unix_now()).await {
            tracing::warn!("recording the shutdown failed: {e}");
        }
    }

    /// Reload the bot accounts; `fetch` asks accounts instead of the cache
    /// the client's own background task keeps.
    pub async fn refresh_bots(&self, fetch: bool) {
        let bots = if fetch {
            match self.client.refresh_bots().await {
                Ok(bots) => Ok(bots),
                Err(_) => self.client.bots().await,
            }
        } else {
            self.client.bots().await
        };
        match bots {
            Ok(bots) => *self.bots.write().unwrap_or_else(|e| e.into_inner()) = bots,
            Err(e) => tracing::warn!("reading the bot accounts failed: {e}"),
        }
    }

    pub fn verify(&self, token: &str) -> Result<Player, AuthError> {
        self.client.verify(token)
    }

    /// The bot account that plays `strategy` (§8.6), once accounts listed it.
    pub fn bot_account(&self, strategy: Strategy) -> Option<AccountId> {
        let bots = self.bots.read().unwrap_or_else(|e| e.into_inner());
        bots.iter()
            .find(|b| {
                b.strategy.eq_ignore_ascii_case(strategy.id())
                    || strategy
                        .account_name()
                        .is_some_and(|n| b.name.eq_ignore_ascii_case(n))
            })
            .map(|b| b.account_id)
    }

    /// Rated games open only while accounts is reachable (§8.5).
    pub fn rated_available(&self) -> bool {
        matches!(self.client.status(), Health::Up)
    }

    pub fn penalties_allowed(&self) -> bool {
        self.client.penalties_allowed()
    }
}
