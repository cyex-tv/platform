//! GraphQL: linked accounts and IP restrictions (ADR 0097).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{IpRestriction, IpRestrictionInput, LinkedAccount, SeenAddress};

use super::{api_error, caller, client_ip, state};
use crate::linked_accounts;

#[derive(Default)]
pub struct LinkedAccountQuery;

#[Object]
impl LinkedAccountQuery {
    /// Accounts that look like the same person's, the surest first (at most 100), from the last 90
    /// days. A hint, never proof. Accounts at or above your own highest role are left out. Needs
    /// `users.linked_accounts`.
    async fn linked_accounts(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<LinkedAccount>> {
        linked_accounts::linked(state(ctx), caller(ctx)?, &account_id)
            .await
            .map_err(api_error)
    }

    /// The IP addresses an account was used from on the website in the last 90 days, the latest
    /// first (at most 100). Needs `users.linked_accounts` or `users.restrict_ips`.
    async fn account_addresses(
        &self,
        ctx: &Context<'_>,
        account_id: String,
    ) -> Result<Vec<SeenAddress>> {
        linked_accounts::addresses(state(ctx), caller(ctx)?, &account_id)
            .await
            .map_err(api_error)
    }

    /// Every running restriction on an IP address, the newest first. Needs `users.restrict_ips`.
    async fn ip_restrictions(&self, ctx: &Context<'_>) -> Result<Vec<IpRestriction>> {
        linked_accounts::running(state(ctx), caller(ctx)?)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct LinkedAccountMutation;

#[Object]
impl LinkedAccountMutation {
    /// Restrict an IP address, for good or until a time; one of the same kind is replaced. Not
    /// your own address, nor one used by someone at or above your role. Needs
    /// `users.restrict_ips`. Audited, without the address.
    async fn place_ip_restriction(
        &self,
        ctx: &Context<'_>,
        input: IpRestrictionInput,
    ) -> Result<IpRestriction> {
        linked_accounts::place(state(ctx), caller(ctx)?, client_ip(ctx), &input)
            .await
            .map_err(api_error)
    }

    /// Lift a restriction on an IP address early. False when it is over already. Needs
    /// `users.restrict_ips`. Audited.
    async fn lift_ip_restriction(&self, ctx: &Context<'_>, id: String) -> Result<bool> {
        linked_accounts::lift(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }
}
