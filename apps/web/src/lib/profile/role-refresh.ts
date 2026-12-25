// After a role, or who holds it, changed: profiles and names already loaded here would keep the old
// colour until a reload, so they are asked for again.
import { refreshNameColors } from '$lib/cosmetics/store.svelte';
import { forgetProfile } from './data.svelte';

export function refreshRoleColors() {
  forgetProfile('profile:', 'roles:');
  refreshNameColors();
}
