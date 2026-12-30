<script lang="ts">
  import Icon from '$lib/components/Icon.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Badge, Paint } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import { codeGroups, isUnlimited, redeemLink } from '$lib/admin/shop-codes';
  import { zoneLabel } from '$lib/admin/zone';

  type When = { day: string; time: string } | null;
  type Props = {
    own: boolean;
    ticketCode: string;
    copyable: boolean;
    many: number;
    hasDays: boolean;
    daysBad: boolean;
    daysLine: string;
    itemName: string | null;
    eventNames: string[];
    badges: Badge[];
    paints: Paint[];
    from: When;
    until: When;
    startsBad: boolean;
    expiresBad: boolean;
    usesN: number;
    /** The total limit over all codes, when one is set. */
    maxTotal: number | null;
    oncopy: (link: boolean) => void;
  };
  let { own, ticketCode, copyable, many, hasDays, daysBad, daysLine, itemName, eventNames, badges, paints, from, until, startsBad, expiresBad, usesN, maxTotal, oncopy }: Props = $props();
</script>

<div class="tk">
  <div class="tk-top">
    <div class="tk-brand" aria-hidden="true">
      <Mark size={18} />
      <span>cyex.tv</span>
      <span class="tk-state">Redeem code</span>
    </div>
    <div class="tk-row">
      <p class="tk-code" class:empty={own && !ticketCode} aria-hidden="true">
        {#if ticketCode}{#each own ? [ticketCode] : codeGroups(ticketCode) as g, i (i)}<span>{g}</span>{/each}{:else}Your code{/if}
      </p>
      {#if own && copyable}
        <span class="tk-copy">
          <button class="ui-btn secondary small" type="button" onclick={() => oncopy(false)}><Icon name="copy" size={14} />Copy</button>
          <button class="ui-btn secondary small" type="button" onclick={() => oncopy(true)}><Icon name="link" size={14} />Copy link</button>
        </span>
      {/if}
    </div>
    {#if !own}<p class="tk-note">{many ? `Example of ${count(many)} codes like this` : 'Example'} · made when you create {many ? 'them' : 'it'}</p>{/if}
  </div>
  <div class="tk-cut" aria-hidden="true"></div>
  <ul class="tk-gives" aria-hidden="true">
    {#if hasDays}
      <li><span class="art"><Icon name="calendar" size={18} /></span><span class="tk-nm"><span class="n">cyex.tv subscription</span><span class="k" class:bad={daysBad}>{daysLine}</span></span></li>
    {/if}
    {#if itemName}
      <li><span class="art"><Icon name="shopping-bag" size={18} /></span><span class="tk-nm"><span class="n"><bdi>{clean(itemName)}</bdi></span><span class="k">Shop item, everything in it</span></span></li>
    {/if}
    {#each eventNames as t (t)}
      <li><span class="art"><Icon name="ticket" size={18} /></span><span class="tk-nm"><span class="n"><bdi>{clean(t)}</bdi></span><span class="k">Event set, with its badges and paints</span></span></li>
    {/each}
    {#each badges as b (b.id)}
      <li><span class="art"><BadgeIcon badge={b} size={24} /></span><span class="tk-nm"><span class="n"><bdi>{clean(badgeName(b))}</bdi></span><span class="k">Badge, yours for good</span></span></li>
    {/each}
    {#each paints as p (p.id)}
      <li><span class="art"><Icon name="palette" size={18} /></span><span class="tk-nm"><span class="n"><PaintedName name={p.name} paint={p} /></span><span class="k">Paint, yours for good</span></span></li>
    {/each}
    {#if !hasDays && !itemName && !eventNames.length && !badges.length && !paints.length}
      <li class="tk-none">No reward chosen yet</li>
    {/if}
  </ul>
  <dl class="tk-facts" aria-hidden="true">
    <div>
      <dt>From</dt>
      {#if startsBad}<dd class="bad">To fix</dd>{:else if from}<dd>{from.day}<small>{from.time}</small></dd>{:else}<dd>Now<small>once created</small></dd>{/if}
    </div>
    <div>
      <dt>Until</dt>
      {#if expiresBad}<dd class="bad">To fix</dd>{:else if until}<dd>{until.day}<small>{until.time}</small></dd>{:else}<dd>Never<small>no expiry</small></dd>{/if}
    </div>
    <div>
      <dt>Uses</dt>
      {#if !(usesN >= 1)}<dd class="bad">To fix</dd>{:else}<dd>{isUnlimited(usesN) ? 'Unlimited' : count(usesN)}<small>{maxTotal ? `per code, ${count(maxTotal)} in all` : usesN === 1 ? 'one redeem' : many ? 'per code' : 'once per account'}</small></dd>{/if}
    </div>
  </dl>
  <div class="tk-foot" aria-hidden="true">
    <span>{redeemLink('').replace(/^https?:\/\//, '').replace(/\?.*$/, '')}</span>
    <span>{zoneLabel()}</span>
  </div>
</div>

<style>
  .tk { --notch: 8px; position: relative; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface); font-size: var(--t-small); }
  .tk-top { display: grid; gap: 12px; padding: 16px 16px 20px; }
  .tk-brand { display: flex; align-items: center; gap: 8px; font-weight: 600; }
  .tk-state { margin-left: auto; font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .tk-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-width: 0; }
  .tk-code { min-width: 0; display: flex; flex-wrap: wrap; gap: 0 .6ch; margin: 0; font-family: var(--font-mono); font-size: clamp(24px, 3vw, 30px); font-weight: 600; letter-spacing: .06em; line-height: 1.15; overflow-wrap: anywhere; }
  .tk-code.empty { color: var(--muted); font-family: var(--font-ui, inherit); font-weight: 400; letter-spacing: 0; }
  .tk-copy { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 6px; }
  .tk-note { margin: -4px 0 0; font-size: var(--t-fine); color: var(--muted); }
  .tk-cut { position: relative; height: 0; margin: 0 calc(var(--notch) + 8px); border-top: 1px dashed var(--border-strong); }
  .tk-cut::before, .tk-cut::after { content: ''; position: absolute; top: calc(-1 * var(--notch) - 1px); width: var(--notch); height: calc(2 * var(--notch)); border: 1px solid var(--border-strong); background: var(--elevated); }
  .tk-cut::before { left: calc(-1 * var(--notch) - 8px - 1px); border-left: 0; border-radius: 0 var(--notch) var(--notch) 0; }
  .tk-cut::after { right: calc(-1 * var(--notch) - 8px - 1px); border-right: 0; border-radius: var(--notch) 0 0 var(--notch); }
  .tk-gives { display: grid; gap: 12px; margin: 0; padding: 20px 16px 16px; list-style: none; }
  .tk-gives li { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .art { display: grid; place-items: center; flex: none; width: 32px; height: 32px; border: 1px solid var(--border); border-radius: var(--radius); color: var(--muted); }
  .tk-nm { display: grid; min-width: 0; line-height: 1.3; }
  .tk-nm .n { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tk-nm .k { font-size: var(--t-fine); color: var(--muted); }
  .tk-none { color: var(--muted); }
  .tk-facts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin: 0; padding: 0 16px 16px; }
  .tk-facts div { display: grid; align-content: start; gap: 2px; min-width: 0; }
  .tk-facts dt { font-size: var(--text-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .tk-facts dd { display: grid; margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; }
  .tk-facts small { font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .tk .bad { color: var(--red); }
  .tk-foot { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 12px; padding: 8px 16px; border-top: 1px solid var(--border); font-size: var(--t-fine); color: var(--muted); }
</style>
