<script lang="ts">
  // Settings → Account → Connected apps (owner, 2026/12/22): the apps signed in to this account,
  // cyex deck and registered third-party apps alike (the APP kind of mySessions; browsers and the
  // API token have their own places). Each one signs out on its own, so removing a single app no
  // longer means Sign out everywhere. The consent pages link here (#connected-apps).
  import { onMount } from 'svelte';
  import PanelState from '$lib/admin/ui/PanelState.svelte';
  import { gql } from '$lib/api';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import { serverMessage } from '$lib/components/problem';
  import { count, date } from '$lib/format';
  import type { MySessionsQuery } from '$lib/gql/graphql';
  import { MY_SESSIONS, REVOKE_SESSION } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';

  type AppSession = MySessionsQuery['mySessions'][number];
  let apps = $state<AppSession[] | null>(null);
  let problem = $state('');
  let busy = $state<string | null>(null);

  async function load() {
    problem = '';
    try {
      apps = (await gql(MY_SESSIONS, {})).mySessions.filter((s) => s.kind === 'APP');
    } catch (err) {
      problem = err instanceof Error ? err.message : serverMessage();
    }
  }
  onMount(load);

  async function signOut(a: AppSession) {
    busy = a.id;
    try {
      await gql(REVOKE_SESSION, { id: a.id });
      apps = (apps ?? []).filter((x) => x.id !== a.id);
      notify(`Signed out of ${a.device}.`);
    } catch (err) {
      fail(err);
    } finally {
      busy = null;
    }
  }

  const hint = (a: AppSession) => `Signed in ${date(a.createdAt)} · Last used ${date(a.lastSeenAt)} · Access ends ${date(a.expiresAt)}`;
</script>

<Section title="Connected apps" id="connected-apps" count={apps ? count(apps.length) : undefined} lead="Apps signed in to your account. Sign out removes one app; the rest stay signed in.">
  {#if problem || !apps}
    <PanelState {problem} what="connected apps" onretry={load} />
  {:else if apps.length === 0}
    <p class="empty">No apps are signed in.</p>
  {:else}
    {#each apps as a (a.id)}
      <Row label={a.device} hint={hint(a)} truncate>
        <Confirm label="Sign out" name={a.device} confirm="Click again to sign out" busy={busy !== null} onconfirm={() => signOut(a)} />
      </Row>
    {/each}
  {/if}
</Section>

<style>
  .empty { margin: 0; padding: 10px 0; font-size: var(--t-small); color: var(--muted); border-bottom: 1px solid var(--border); }
</style>
