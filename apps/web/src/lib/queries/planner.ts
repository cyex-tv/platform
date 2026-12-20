import { graphql } from '../gql';

export const PLANNER_FIELDS = graphql(`
  fragment PlannerFields on PlannerTask {
    id title notes milestone assigneeId assigneeName deadline status revision
  }
`);
export const PLANNER_TASKS = graphql(`
  query PlannerTasks {
    plannerTasks { ...PlannerFields }
  }
`);
export const SAVE_PLANNER_TASK = graphql(`
  mutation SavePlannerTask($input: PlannerTaskInput!, $id: String, $revision: Int) {
    savePlannerTask(input: $input, id: $id, revision: $revision) { ...PlannerFields }
  }
`);
export const DELETE_PLANNER_TASK = graphql(`
  mutation DeletePlannerTask($id: String!, $revision: Int!) {
    deletePlannerTask(id: $id, revision: $revision) { ...PlannerFields }
  }
`);
