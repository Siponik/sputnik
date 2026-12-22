import { test } from 'node:test';
import assert from 'node:assert/strict';
import { commands, syncCommands } from '../bot/src/commands.js';

test('Меню Telegram проверяется после записи и не перезаписывается каждую минуту', async () => {
  let saved, rows = [], calls = 0;
  const db = { prepare: () => ({ run() {}, first: () => saved,
    bind: (body, verified) => ({ run() { saved = {body, verified}; } }) }) };
  const tg = async (method, data) => {
    assert.equal(data.scope.type, 'all_private_chats');
    calls++;
    if (method === 'setMyCommands') rows = data.commands;
    return { result: rows };
  };
  await assert.rejects(syncCommands(db, async () => ({ result: [] })));
  assert.equal(saved, undefined);
  await syncCommands(db, tg, 1);
  assert.equal(calls, 3);
  assert.deepEqual(rows, commands);
  assert.equal(new Set(rows.map(r => r.command)).size, rows.length);
  await syncCommands(db, tg, 60001);
  assert.equal(calls, 3);
  await syncCommands(db, tg, 86400001);
  assert.equal(calls, 4);
});
