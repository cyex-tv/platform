import { graphql } from '../gql';

export const SET_HISTORY = graphql(`
  query SetHistory($setId: String!) {
    setHistory(setId: $setId) {
      version
      actions { actorId actorName action name nextName at }
      snapshots { at total added removed unavailable }
    }
  }
`);

export const RESTORE_SET = graphql(`
  mutation RestoreSetSnapshot($setId: String!, $at: String!, $expectedVersion: String!) {
    restoreSetSnapshot(setId: $setId, at: $at, expectedVersion: $expectedVersion)
  }
`);
