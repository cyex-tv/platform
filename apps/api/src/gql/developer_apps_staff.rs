//! GraphQL: developer apps for staff (ADR 0100).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{
    DeveloperAppFilter, DeveloperAppSort, DeveloperAppStats, StaffDeveloperApp,
    StaffDeveloperAppPage,
};

use super::{api_error, caller, state};
use crate::developer_apps_staff as apps;

#[derive(Default)]
pub struct StaffAppQuery;

#[Object]
impl StaffAppQuery {
    /// Every developer app, newest first unless `sort` says otherwise. Needs `apps.view`,
    /// `apps.scopes` or `apps.revoke`. `perPage` is 1 to 100, default 50.
    async fn developer_apps(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = 1)] page: u32,
        per_page: Option<u32>,
        filter: Option<DeveloperAppFilter>,
        #[graphql(default_with = "DeveloperAppSort::Newest")] sort: DeveloperAppSort,
    ) -> Result<StaffDeveloperAppPage> {
        apps::list(
            state(ctx),
            caller(ctx)?,
            page,
            per_page,
            filter.as_ref(),
            sort,
        )
        .await
        .map_err(api_error)
    }

    /// One developer app; null when there is none with that ID. Needs `apps.view`, `apps.scopes`
    /// or `apps.revoke`.
    async fn developer_app(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<Option<StaffDeveloperApp>> {
        apps::get(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// What a developer app is used for over the last `days` UTC days (1 to 90, default 30), in
    /// numbers: never who uses it. Null when there is none with that ID. Needs `apps.view`,
    /// `apps.scopes` or `apps.revoke`.
    async fn developer_app_stats(
        &self,
        ctx: &Context<'_>,
        id: String,
        days: Option<u32>,
    ) -> Result<Option<DeveloperAppStats>> {
        apps::stats(state(ctx), caller(ctx)?, &id, days)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct StaffAppMutation;

#[Object]
impl StaffAppMutation {
    /// Revoke a developer app: everyone signed in with it is signed out and nobody can sign in
    /// with it until it is restored. Its owner is told, with the reason if you give one, and can't
    /// undo it. Not your own app (`own_app`), nor one of someone at or above your role. Needs
    /// `apps.revoke`. Audited.
    async fn revoke_developer_app(
        &self,
        ctx: &Context<'_>,
        id: String,
        reason: Option<String>,
    ) -> Result<StaffDeveloperApp> {
        apps::revoke(state(ctx), caller(ctx)?, &id, reason.as_deref())
            .await
            .map_err(api_error)
    }

    /// Restore a revoked developer app. People have to sign in with it again. Its owner is told.
    /// Needs `apps.revoke`. Audited.
    async fn restore_developer_app(
        &self,
        ctx: &Context<'_>,
        id: String,
    ) -> Result<StaffDeveloperApp> {
        apps::restore(state(ctx), caller(ctx)?, &id)
            .await
            .map_err(api_error)
    }

    /// Set a developer app's scopes (at least one). A scope taken off stops working at once for
    /// everyone signed in, and the owner can't put it back. One added counts only for new
    /// sign-ins, each with its own consent. The owner is told. Needs `apps.scopes`. Audited.
    async fn set_developer_app_scopes(
        &self,
        ctx: &Context<'_>,
        id: String,
        scopes: Vec<String>,
    ) -> Result<StaffDeveloperApp> {
        apps::set_scopes(state(ctx), caller(ctx)?, &id, &scopes)
            .await
            .map_err(api_error)
    }
}
