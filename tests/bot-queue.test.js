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
        run: () => ({meta:stmt.run(...args)}),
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
  db.close();
});
