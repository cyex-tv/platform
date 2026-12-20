// GraphQL operations: channel set schedules (ADR 0065). Types come from `npm run codegen`.
import { graphql } from '../gql';

export const SET_SCHEDULES_FIELDS = graphql(`
  fragment SetSchedulesFields on SetSchedules {
    schedules {
      id
      setId
      setName
      kind
      timeZone
      startsAt
      endsAt
      days
      startTime
      endTime
    }
    activeSetId
    activeSetName
    runningId
    returnSetId
    next {
      at
      starts
      setId
      setName
    }
  }
`);

export const CHANNEL_SET_SCHEDULES = graphql(`
  query ChannelSetSchedules($platform: Platform!, $id: String!) {
    channelSetSchedules(platform: $platform, id: $id) {
      ...SetSchedulesFields
    }
  }
`);

export const ADD_SET_SCHEDULE = graphql(`
  mutation AddSetSchedule($platform: Platform!, $id: String!, $input: SetScheduleInput!) {
    addSetSchedule(platform: $platform, id: $id, input: $input) {
      ...SetSchedulesFields
    }
  }
`);

export const REMOVE_SET_SCHEDULE = graphql(`
  mutation RemoveSetSchedule($platform: Platform!, $id: String!, $scheduleId: String!) {
    removeSetSchedule(platform: $platform, id: $id, scheduleId: $scheduleId) {
      ...SetSchedulesFields
    }
  }
`);
