import { can } from './session.svelte';

/** Whether the account holds at least one of these (a broad permission and its finer ones). */
export function canAny(...permissions: string[]): boolean {
  return permissions.some(can);
}
