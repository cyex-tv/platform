//! Event gift goals (ADR 0053): cosmetics an account earns by gifting subscriptions during an
//! event. Not built yet; [`recount`] is called wherever a buyer's paid gifts change (a gift
//! paid, a gift refunded) so the goals can hook in without touching the payment code again.

use cyex_tv_shared::error::ApiResult;
use sqlx::PgConnection;
use uuid::Uuid;

/// Brings `buyer`'s gift goal cosmetics in line with their paid gifts, in the caller's
/// transaction. Nothing to do until event gift goals exist.
pub async fn recount(_conn: &mut PgConnection, _buyer: Uuid) -> ApiResult<()> {
    Ok(())
}
