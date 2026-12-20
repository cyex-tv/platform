import { searchPeople } from './people.mjs';
import { err } from './sets.mjs';

let next = 1;
const tasks = new Map([['sample', {id:'sample', revision:1, title:'Review release notes', notes:'', status:'todo', milestone:'Launch', deadline:null, assigneeId:null, assigneeName:'Alex'}]]);
export function signedInPlanner(op, body, v, admin) {
  if (!['PlannerTasks', 'SavePlannerTask', 'DeletePlannerTask'].includes(op)) return null;
  if (!admin) return err('Access denied.', 'forbidden');
  if (v.id && tasks.get(v.id)?.revision !== v.revision) return err('This task changed or was deleted. Refresh before editing it again.', 'invalid_input');
  if (op === 'SavePlannerTask') {
    const id = v.id ?? String(next++);
    const user = searchPeople().find(p => p.account.id === v.input.assigneeId);
    tasks.set(id, {...v.input, id, revision:(v.revision ?? 0) + 1, assigneeId:user?.account.id ?? null, assigneeName:user?.account.displayName ?? v.input.assigneeName});
  }
  if (op === 'DeletePlannerTask') tasks.delete(v.id);
  const rows = [...tasks.values()].sort((a,b) => (a.deadline || 'z').localeCompare(b.deadline || 'z') || Number(b.id)-Number(a.id));
  return {data:{[op[0].toLowerCase()+op.slice(1)]:rows}};
}
