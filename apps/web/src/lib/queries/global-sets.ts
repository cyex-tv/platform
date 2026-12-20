// GraphQL operations: switchable global sets (ADR 0045). Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const GLOBAL_SET_FIELDS = graphql(`
  fragment GlobalSetsFields on GlobalSets {
    activeId
    returnSetId
    returnAt
    sets {
      id
      name
      emoteCount
      capacity
      active
      createdAt
    }
    schedule {
      setId
      startsAt
      endsAt
      revertSetId
    }
  }
`);

export const GLOBAL_SETS = graphql(`
  query GlobalSets {
    globalSets {
      ...GlobalSetsFields
    }
  }
`);

export const CREATE_GLOBAL_SET = graphql(`
  mutation CreateGlobalSet($name: String!, $copyFrom: String) {
    createGlobalSet(name: $name, copyFrom: $copyFrom) {
      id
      name
    }
  }
`);

export const SET_ACTIVE_GLOBAL_SET = graphql(`
  mutation SetActiveGlobalSet($id: String!) {
    setActiveGlobalSet(id: $id, keepSchedule: true) {
      ...GlobalSetsFields
    }
  }
`);

export const SCHEDULE_GLOBAL_SET = graphql(`
  mutation ScheduleGlobalSet($id: String!, $startsAt: String!, $endsAt: String) {
    scheduleGlobalSet(id: $id, startsAt: $startsAt, endsAt: $endsAt) {
      ...GlobalSetsFields
    }
  }
`);

export const CANCEL_GLOBAL_SET_SCHEDULE = graphql(`
  mutation CancelGlobalSetSchedule {
    cancelGlobalSetSchedule {
      ...GlobalSetsFields
    }
  }
`);
