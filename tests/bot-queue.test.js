import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { d1Store } from '../bot/src/store.js';

test('D1: повторная доставка до и после ack, блокировка правок и изоляция чатов', async t => {
  const sqlite = await import('node:sqlite').catch(() => null);
  if (!sqlite) return t.skip('Requires Node SQLite');
  const db = new sqlite.DatabaseSync(':memory:');
  db.exec(readFileSync(new URL('../bot/schema.sql', import.meta.url), 'utf8'));
  const store = d1Store({
    prepare(sql) {
      const stmt = db.prepare(sql);
      let args = [];
      return {
        bind(...values) { args = values; return this; },
        run: async () => ({meta:stmt.run(...args)}),
        first: () => stmt.get(...args),
        all: () => ({results:stmt.all(...args)}),
      };
    },
    batch: queries => queries.map(q => q.all()),
  });
  const add = chat => store.addInbox(chat, {type:'add'}, 'create:1');
  const id = await add('a');
  assert.equal(await add('a'), id);
  assert.notEqual(await add('b'), id);
  assert.equal(await store.inboxCount('a'), 1);
  assert.ok(await store.updateInbox('a',id,{type:'add',text:'new'}));
  assert.equal((await store.receive('a'))[0].text,'new');
  assert.equal(await store.dropInbox('a',id),false);
  assert.equal(await store.updateInbox('a',id,{}),false);
  assert.deepEqual(await store.receive('a'), []);
  assert.equal((await store.receive('a', Date.now()+61000))[0].id,id);
  await store.ack('a',[id]);
  assert.equal(await add('a'), id);
  assert.equal(await store.inboxCount('a'),0);
  await store.link('a','hash','UTC','A');
  const task = {taskId:'t', listId:'L'};
  const habit = {habitId:'h', day:'2026-10-27'};
  await store.putState('a',{snoozed:[task,habit]},'UTC',10);
  await store.addInbox('a',{type:'done',...task},'done:1');
  assert.deepEqual((await store.state('a')).snoozed,[habit]);
  await store.addInbox('a',{type:'done',...habit},'done:2');
  assert.deepEqual((await store.state('a')).snoozed,[]);
  await store.addInbox('x',{type:'edit',field:'title'},'edit:1');
  assert.deepEqual(await store.receive('x'),[]);
  assert.equal((await store.receive('x',Date.now(),true))[0].type,'edit');
  const { eveningTick } = await import('../bot/src/evening.js');
  await store.setEvening('a',21*60);
  await store.putState('a',{today:[],at:Date.now()},'UTC',null);
  const event = { store, now:Date.parse('2026-10-27T21:00:00Z'), tg:async()=>{ throw Error('timeout'); } };
  await eveningTick(event);
  let count = 0;
  event.tg = async()=>{count++;};
  await eveningTick(event);
  await eveningTick(event);
  assert.equal(count,1);
  await store.setEvening('a',null);
  assert.deepEqual(await store.eveningUsers(),[]);
  await store.setDraftMeta('a',{voice:true,search:{at:1},prompt:{at:1}});
  await store.purge(0);
  assert.deepEqual(await store.draftMeta('a'),{voice:true});
  db.close();
});
