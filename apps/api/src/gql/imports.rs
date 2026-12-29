//! GraphQL: importing your own emotes from 7TV, BTTV and FFZ (ADR 0043).

use async_graphql::{Context, Object, Result};

use super::{api_error, caller, state};
use crate::import::{self, ImportJob, ImportPreview, ImportSource, Provider, StartImportInput};

#[derive(Default)]
pub struct ImportQuery;

#[Object]
impl ImportQuery {
    /// Where you can import your own emotes from: 7TV (Twitch and Kick), BTTV and FFZ (Twitch).
    /// For each: whether an account of yours was found there (looked up by the Twitch and Kick
    /// accounts you signed in with), why not, how many of your emotes could come and how many
    /// came already. Lookups are reused for 5 minutes.
    #[graphql(complexity = "20 + child_complexity")]
    async fn import_sources(&self, ctx: &Context<'_>) -> Result<Vec<ImportSource>> {
        let caller = caller(ctx)?;
        import::sources(state(ctx), caller).await.map_err(api_error)
    }

    /// The emotes you uploaded on `provider` that could come here, with where each stands there
    /// and what it gets here. Only your own: an emote counts when the provider's owner is linked
    /// to a Twitch or Kick account you signed in with. Deleted, still processing and hidden
    /// emotes aren't offered. `import_no_account`, `import_not_linked` or `import_unavailable`
    /// when the provider can't be used.
    #[graphql(complexity = "20 + child_complexity")]
    async fn import_preview(&self, ctx: &Context<'_>, provider: Provider) -> Result<ImportPreview> {
        let caller = caller(ctx)?;
        import::preview(state(ctx), caller, provider)
            .await
            .map_err(api_error)
    }

    /// One of your imports and its progress.
    async fn import_job(&self, ctx: &Context<'_>, id: String) -> Result<ImportJob> {
        let caller = caller(ctx)?;
        import::job(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct ImportMutation;

#[Object]
impl ImportMutation {
    /// Imports your own emotes from `input.provider` in the background; read `importJob` for its
    /// progress, and you get the `emote.import_finished` notification when it is done. Who owns
    /// what is looked up again now. Statuses carry over as ADR 0043 says; one you imported before
    /// and deleted here waits for review instead. Each emote gives 1 point of upload standing the
    /// first time it comes, and imports don't count against your pending uploads. One import of
    /// yours runs at a time (`import_running`), with at most 1000 emotes (`too_many`). Emotes that
    /// are here already are skipped, and so is a picture that is someone else's emote.
    async fn start_import(&self, ctx: &Context<'_>, input: StartImportInput) -> Result<ImportJob> {
        let caller = caller(ctx)?;
        import::start(state(ctx), caller, input)
            .await
            .map_err(api_error)
    }

    /// The website showed you its import prompt: it won't again (`Me.importPromptSeen`).
    async fn dismiss_import_prompt(&self, ctx: &Context<'_>) -> Result<bool> {
        let caller = caller(ctx)?;
        import::dismiss_prompt(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}
