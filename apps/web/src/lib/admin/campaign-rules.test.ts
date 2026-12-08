import { describe, expect, it } from 'vitest';
import { CAMPAIGN_PLACEHOLDER, fillTemplate, firedText, givesText, idOf, ruleMessage, tidy } from './campaign-rules';

const label = (t: string) => (t === 'EMOTE_IMPORT' ? 'Imported emotes' : t);
const campaigns = [{ id: 'C1', name: 'Import trial' }];

describe('campaign rules', () => {
  it('says what a rule opens', () => {
    expect(givesText({ givesCampaignId: 'C1' }, campaigns, label)).toBe('Opens Import trial');
    expect(givesText({ givesCampaignId: 'C9' }, campaigns, label)).toBe('Opens campaign C9 (not found)');
    expect(givesText({ givesTrigger: 'EMOTE_IMPORT' }, campaigns, label)).toBe('Opens every “Imported emotes” campaign');
    expect(givesText({}, campaigns, label)).toBe('Opens nothing');
  });

  it('counts fires', () => {
    expect(firedText(0)).toBe('Never fired');
    expect(firedText(1)).toBe('Fired for 1 account');
    expect(firedText(1200)).toBe('Fired for 1.200 accounts');
  });

  it('fills a template with a campaign', () => {
    const t = `{"gives":{"campaign":"${CAMPAIGN_PLACEHOLDER}"}}`;
    expect(fillTemplate(t, 'C1')).toBe('{"gives":{"campaign":"C1"}}');
    expect(fillTemplate(t, null)).toBe(t);
  });

  it('tidies JSON that reads and reads ids', () => {
    expect(tidy('{"a":1}')).toBe('{\n  "a": 1\n}');
    expect(tidy('{oops')).toBe('{oops');
    expect(idOf('{"id":"emote-import"}')).toBe('emote-import');
    expect(idOf('{"id":""}')).toBeNull();
    expect(idOf('nope')).toBeNull();
  });

  it('keeps the server’s problem lines', () => {
    const bad = Object.assign(new Error('when[0].op: "gte" doesn’t apply'), { code: 'bad_rule' });
    expect(ruleMessage(bad)).toBe('when[0].op: "gte" doesn’t apply');
    expect(ruleMessage(Object.assign(new Error('x'), { code: 'forbidden' }))).toMatch(/permission/);
    expect(ruleMessage('x')).toMatch(/Nothing was changed/);
  });
});
