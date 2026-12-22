import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { perms, gql } = vi.hoisted(() => ({perms:new Set<string>(), gql:vi.fn()}));
vi.mock('$env/dynamic/public', () => ({env:{}}));
vi.mock('$app/navigation', () => ({goto:vi.fn()}));
vi.mock('$app/state', () => ({page:{url:new URL('http://localhost/admin/planner')}}));
vi.mock('$lib/tool/session.svelte', () => ({session:{me:{id:'me'}},can:(k:string) => perms.has(k)}));
vi.mock('$lib/api', async orig => ({...(await orig<typeof import('$lib/api')>()),gql:(...args:unknown[])=>gql(...args)}));
const task = {id:'abc',revision:1,title:'Review release',notes:'Check both themes',milestone:'Winter',status:'todo',deadline:'2027-01-01',assigneeId:'42',assigneeName:'Alex'};

beforeEach(() => {
  perms.clear();
  gql.mockReset().mockResolvedValue({plannerTasks:[task]});
});

describe('planner', () => {
  it('does not fetch tasks without access', async () => {
    render(Page);
    expect(await screen.findByText('Access denied')).toBeTruthy();
    expect(gql).not.toHaveBeenCalled();
  });
  it('allows a reader to browse the roadmap without edit controls', async () => {
    perms.add('planner.view');
    render(Page);
    expect((await screen.findByText('Alex')).closest('a')?.getAttribute('href')).toBe('/users/42');
    await fireEvent.click(screen.getByText('Roadmap'));
    expect(screen.getByRole('progressbar').getAttribute('max')).toBe('1');
    expect(screen.queryByText('Export image')).toBeNull();
    expect(screen.queryByText('New task')).toBeNull();
    expect(screen.queryByRole('checkbox')).toBeNull();
    await fireEvent.input(screen.getByRole('searchbox'),{target:{value:'unrelated'}});
    expect(screen.getByText('No matching tasks')).toBeTruthy();
  });
  it('assigns an account by ID and clears the free-text name', async () => {
    perms.add('planner.manage');
    gql.mockResolvedValueOnce({plannerTasks:[{...task,assigneeId:null}]})
       .mockResolvedValueOnce({quickSearch:{users:[{account:{id:'42',displayName:'Alex'},identities:[{login:'alex',platform:'TWITCH'}]}]}})
       .mockResolvedValueOnce({savePlannerTask:[{...task,revision:2}]});
    render(Page);
    await fireEvent.click(await screen.findByText('Edit'));
    await fireEvent.change(screen.getByLabelText('Assign by'),{target:{value:'account'}});
    const box = screen.getByRole('combobox',{name:'Assignee'});
    await fireEvent.focus(box);
    await fireEvent.input(box,{target:{value:'alex'}});
    await screen.findByRole('option',{name:/Alex/});
    await fireEvent.keyDown(box,{key:'ArrowDown'});
    await fireEvent.keyDown(box,{key:'Enter'});
    await fireEvent.click(screen.getByText('Save changes'));
    await screen.findByRole('link',{name:'Alex'});
    expect(gql.mock.calls[2][1].input).toMatchObject({assigneeId:'42',assigneeName:''});
  });
  it('creates a task for a typed name and updates it with its revision', async () => {
    perms.add('planner.manage');
    gql.mockResolvedValueOnce({plannerTasks:[]});
    const made = {...task,assigneeId:null};
    gql.mockResolvedValueOnce({savePlannerTask:[made]}).mockResolvedValueOnce({savePlannerTask:[{...made,status:'done',revision:2}]});
    render(Page);
    await screen.findByText('No tasks yet');
    await fireEvent.click(screen.getByText('New task'));
    for (const [label,value] of [['Task',task.title],['Milestone','Winter'],['Deadline',task.deadline],['Assignee','Alex']]) {
      // The deadline is a DateInput: what is typed is read on change, as a native field's value.
      await (label==='Deadline' ? fireEvent.change : fireEvent.input)(screen.getByLabelText(label),{target:{value}});
    }
    await fireEvent.click(screen.getByText('Add task'));
    await screen.findByText(task.title);
    expect(gql.mock.calls[1][1].input).toMatchObject({title:task.title,assigneeName:'Alex',assigneeId:null,milestone:'Winter',deadline:task.deadline});
    await fireEvent.click(screen.getByRole('checkbox'));
    await waitFor(()=>expect(gql.mock.calls[2][1]).toMatchObject({id:'abc',revision:1,input:{status:'done'}}));
  });
});
