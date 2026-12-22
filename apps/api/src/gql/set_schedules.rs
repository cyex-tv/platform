//! GraphQL: channel set schedules (ADR 0065). For the channel's owner and their account editors
//! with `SCHEDULES` (ADR 0014, amendment 2026/12/22); editors with `SETS` or `CHANNELS` only read
//! them.

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::Platform;

use super::{api_error, caller, state};
use crate::set_schedules::{self, SetScheduleInput, SetSchedules};

#[derive(Default)]
pub struct SetScheduleQuery;

#[Object]
impl SetScheduleQuery {
    /// A channel's set schedules, its active set and what happens next. Due switches are applied
    /// first. The channel's owner and their account editors with `SCHEDULES`, `SETS` or `CHANNELS`.
    async fn channel_set_schedules(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
    ) -> Result<SetSchedules> {
        let caller = caller(ctx)?;
        set_schedules::channel_set_schedules(state(ctx), caller, platform, &id)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct SetScheduleMutation;

#[Object]
impl SetScheduleMutation {
    /// Schedule one of the channel owner's channel sets: once (`startsAt` to `endsAt`) or weekly
    /// (`days`, `startTime` to `endTime`), local to `timeZone`. When it ends the channel goes back
    /// to the set picked by hand. Refused when it overlaps another schedule (`schedule_overlap`,
    /// naming it); at most 10 per channel (`bad_schedule`). The channel's owner and their account
    /// editors with `SCHEDULES`.
    async fn add_set_schedule(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
        input: SetScheduleInput,
    ) -> Result<SetSchedules> {
        let caller = caller(ctx)?;
        set_schedules::add(state(ctx), caller, platform, &id, &input)
            .await
            .map_err(api_error)
    }

    /// Remove a schedule. When it is running, the channel goes back to its normal set now. The
    /// channel's owner and their account editors with `SCHEDULES`.
    async fn remove_set_schedule(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
        schedule_id: String,
    ) -> Result<SetSchedules> {
        let caller = caller(ctx)?;
        set_schedules::remove(state(ctx), caller, platform, &id, &schedule_id)
            .await
            .map_err(api_error)
    }
}
