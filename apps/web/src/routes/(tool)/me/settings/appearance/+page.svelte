<script lang="ts">
  // Settings → Appearance, saved on this device: the theme (the same switch as the header's) and
  // reduced motion (System follows the OS; On turns motion down everywhere on cyex.tv; Off keeps
  // the site's motion even when the OS asks for less).
  import { onMount } from 'svelte';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { MotionPref } from '$lib/account/settings';
  import { motion, setMotion, syncMotion } from '$lib/shell/motion.svelte';
  import { pauseEmotes, setPauseEmotes, syncPauseEmotes } from '$lib/shell/pause-emotes.svelte';
  import { syncTheme, theme, toggleTheme } from '$lib/shell/theme.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';

  onMount(() => {
    syncTheme();
    syncMotion();
    syncPauseEmotes();
  });

  const THEMES = [
    { value: 'dark', label: 'Dark', icon: 'moon' },
    { value: 'light', label: 'Light', icon: 'sun' },
  ] as const;
  const MOTION: { value: MotionPref; label: string }[] = [
    { value: 'system', label: 'System' },
    { value: 'reduce', label: 'On' },
    { value: 'full', label: 'Off' },
  ];
  const HINT: Record<MotionPref, string> = {
    system: 'Follows your device’s reduced motion setting.',
    reduce: 'Disables animated transitions on cyex.tv and pauses animated emotes and paints.',
    full: 'Keeps all animations on cyex.tv, even if your device prefers reduced motion.',
  };
</script>

<svelte:head><title>Appearance - cyex.tv</title></svelte:head>

<div class="narrow">
  <PageHead title="Appearance" line="Saved on this device only." />
  <Section title="Theme">
    <Row label="Theme" hint="Choose dark or light mode. Syncs with the switch in the header.">
      <Segmented label="Theme" options={[...THEMES]} value={theme.light ? 'light' : 'dark'} onchange={(v) => { if ((v === 'light') !== theme.light) toggleTheme(); }} />
    </Row>
  </Section>
  <Section title="Motion">
    <Row label="Reduced motion">
      {#snippet hint()}<span aria-live="polite">{HINT[motion.pref]}</span>{/snippet}
      <Segmented label="Reduced motion" options={MOTION} value={motion.pref} onchange={setMotion} />
    </Row>
    <Row label="Pause animated emotes" inline for="pause-emotes"
      hint="Animated emotes show a still first frame and play while you hover or focus them. Separate from reduced motion.">
      <input id="pause-emotes" class="ui-switch" type="checkbox" role="switch" checked={pauseEmotes.on}
        onchange={(e) => setPauseEmotes(e.currentTarget.checked)} />
    </Row>
  </Section>
</div>
