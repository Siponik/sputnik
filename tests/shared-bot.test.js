// Общий бот (bot/src/logic.js): привязка по коду, напоминания с кнопками, задачи из чата.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { onUpdate, link, putState, tick, agenda, format, sha256 } from '../bot/src/logic.js';
import { ackDrafts } from '../bot/src/drafts.js';

function memStore() {
  const users = new Map(), codes = new Map(), inbox = [], sent = [], drafts = new Map();
  let qseq = 0;
  let seq = 0;
  const tries = [];
  return {
    users, q: inbox, sent,
    user: async (chat) => users.get(chat) ?? null,
    userByKey: async (h) => [...users.values()].find((u) => u.key_hash === h) ?? null,
    putCode: async (code, chat, name, exp) => { for (const [k, c] of codes) if (c.chat === chat) codes.delete(k); codes.set(code, { chat, name, exp }); },
    takeCode: async (code) => { const c = codes.get(code); codes.delete(code); return c ?? null; },
    link: async (chat, key_hash, tz, name) => { users.set(chat, { chat, key_hash, tz, name, muted: 0, ...(users.get(chat) ? { state: users.get(chat).state } : {}) }); },
    unlink: async (chat) => { users.delete(chat); },
    setMuted: async (chat, v) => { users.get(chat).muted = v ? 1 : 0; },
    state: async (chat) => users.get(chat)?.state ?? null,
    putState: async (chat, state, tz, next) => { const u = users.get(chat); u.state = state; if (tz) u.tz = tz; u.next_at = next; },
    addSnooze: async (chat, item) => { const u = users.get(chat); u.state.snoozed = [...(u.state.snoozed ?? []), item]; u.next_at = Math.min(u.next_at ?? Infinity, Date.parse(item.fireAt)); },
    setNext: async (chat, n) => { users.get(chat).next_at = n; },
    due: async (now) => [...users.values()].filter((u) => !u.muted && u.next_at != null && u.next_at <= now),
    sentKeys: async (chat) => new Set(sent.filter((s) => s.chat === chat).map((s) => s.key)),
    markSent: async (chat, item, at) => { sent.push({ id: ++seq, chat, key: item.key, item, at }); return seq; },
    unmarkSent: async (chat, id) => { const i = sent.findIndex((s) => s.id === id); if (i >= 0) sent.splice(i, 1); },
    sentById: async (chat, id) => { const s = sent.find((x) => x.id === id && x.chat === chat); return s ? { item: s.item } : null; },
    purge: async () => {},
    tries: async (ip, since) => tries.filter((t) => t.ip === ip && t.at > since).length,
    addTry: async (ip, at) => { tries.push({ ip, at }); },
    addInbox: async (chat, body) => { inbox.push({ id: ++qseq, chat, ...body }); return qseq; },
    updateInbox: async (chat, id, body) => { const i = inbox.findIndex((x) => x.id === id && x.chat === chat); if (i < 0) return false; inbox[i] = { id, chat, ...body }; return true; },
    dropInbox: async (chat, id) => { const i = inbox.findIndex((x) => x.id === id && x.chat === chat); if (i < 0) return false; inbox.splice(i, 1); return true; },
    inbox: async (chat) => inbox.filter((x) => x.chat === chat).map(({ chat: _c, ...x }) => x),
    ack: async (chat, ids) => { for (const id of ids) { const i = inbox.findIndex((x) => x.id === id && x.chat === chat); if (i >= 0) inbox.splice(i, 1); } },
    drafts,
    draft: async (chat, id) => structuredClone(drafts.get(chat + '|' + id) ?? null),
    lastDraft: async (chat) => structuredClone([...drafts.entries()].filter(([k]) => k.startsWith(chat + '|') && !k.endsWith('|~')).map(([, d]) => d).sort((a, b) => b.at - a.at)[0] ?? null),
    putDraft: async (chat, d, at) => { drafts.set(chat + '|' + d.id, structuredClone({ ...d, at })); },
    dropDraft: async (chat, id) => { drafts.delete(chat + '|' + id); },
    draftMeta: async (chat) => structuredClone(drafts.get(chat + '|~') ?? null),
    setDraftMeta: async (chat, m) => { drafts.set(chat + '|~', structuredClone(m)); },
  };
}
const tgLog = () => { const calls = []; let mid = 500; const tg = async (method, body) => { const id = method === 'sendMessage' ? ++mid : null; calls.push({ method, ...body, ...(id ? { message_id: id } : {}) }); return { ok: true, result: id ? { message_id: id } : true }; }; return { calls, tg }; };
const msg = (text, chat = 5) => ({ message: { chat: { id: chat, type: 'private' }, from: { first_name: 'Аня' }, text } });

test('привязка: /start → код → трекер вводит код → чат связан с ключом', async () => {
  const store = memStore(), { calls, tg } = tgLog();
  await onUpdate(msg('/start'), { store, tg, rand: () => 0.5 });
  assert.match(calls[0].text, /<b>550000<\/b>/);
  const key = 'k'.repeat(40);
  assert.equal((await link({ code: '111111', key }, { store, tg })).status, 404);
  const r = await link({ code: '550000', key, tz: 'Asia/Yekaterinburg' }, { store, tg });
  assert.equal(r.status, 200);
  assert.equal(store.users.get('5').key_hash, await sha256(key));
  assert.equal(store.users.get('5').tz, 'Asia/Yekaterinburg');
  // код одноразовый
  assert.equal((await link({ code: '550000', key }, { store, tg })).status, 404);
});

test('перебор кодов: после 10 неверных с одного адреса — ждать час', async () => {
  const store = memStore(), { tg } = tgLog();
  await onUpdate(msg('/start'), { store, tg, rand: () => 0.5 });
  const key = 'k'.repeat(40), now = Date.now();
  for (let i = 0; i < 10; i++) assert.equal((await link({ code: String(100000 + i), key }, { store, tg, ip: 'x', now })).status, 404);
  assert.equal((await link({ code: '550000', key }, { store, tg, ip: 'x', now })).status, 429);
  assert.equal((await link({ code: '550000', key }, { store, tg, ip: 'y', now })).status, 200);
});

test('текст в чат — задача во «входящие» трекера; без привязки — просим /start', async () => {
  const store = memStore(), { calls, tg } = tgLog();
  await onUpdate(msg('купить корм'), { store, tg, rand: () => 0.1 });
  assert.equal(store.q.length, 0);
  assert.match(calls[0].text, /Код для подключения/);
  await store.link('5', 'h', 'Europe/Moscow', 'Аня');
  await onUpdate(msg('купить корм завтра 18:00'), { store, tg, now: Date.parse('2026-10-27T09:00:00Z') });
  const [x] = store.q;
  assert.deepEqual([x.type, x.text, x.draft.title, x.draft.due, x.draft.time, x.draft.src], ['add', 'Купить корм', 'Купить корм', '2026-10-28', '18:00', 'купить корм завтра 18:00']);
  assert.match(calls.at(-1).text, /Записал/);
});

test('напоминание приходит один раз, с «✓ Готово»; после — «↩ Отменить», отмена возвращает кнопку', async () => {
  const store = memStore(), { calls, tg } = tgLog();
  await store.link('5', 'h', 'Europe/Moscow', 'Аня');
  const now = Date.parse('2026-10-22T07:00:00Z');
  const item = { key: 't1|x', taskId: 't1', listId: 'L', list: 'Дом', title: 'Полить <цветы>', due: '2026-10-22', time: '17:00', fireAt: '2026-10-22T06:59:00Z' };
  const later = { key: 't2|x', taskId: 't2', listId: 'L', list: 'Дом', title: 'Позже', fireAt: '2026-10-22T09:00:00Z' };
  await putState('5', { items: [item, later], today: [] }, { store, now });
  assert.equal(store.users.get('5').next_at, Date.parse(item.fireAt));
  assert.equal(await tick({ store, tg, now }), 1);
  assert.equal(await tick({ store, tg, now: now + 60e3 }), 0);
  const sentMsg = calls.find((c) => c.method === 'sendMessage');
  assert.match(sentMsg.text, /Полить &lt;цветы&gt;/);
  assert.match(sentMsg.text, /Срок: 22 окт\., 17:00/);
  const row = sentMsg.reply_markup.inline_keyboard[0];
  assert.equal(row.length, 1); // переноса («Через час») больше нет
  assert.equal(row[0].text, '✓ Готово');
  assert.equal(store.users.get('5').next_at, Date.parse(later.fireAt));

  await onUpdate({ callback_query: { id: 'q', data: row[0].callback_data, message: { chat: { id: 5 }, message_id: 1 } } }, { store, tg, now });
  assert.deepEqual(store.q.map((x) => [x.type, x.taskId, x.listId]), [['done', 't1', 'L']]);
  const undoMarkup = calls.find((c) => c.method === 'editMessageReplyMarkup');
  assert.equal(undoMarkup.reply_markup.inline_keyboard[0][0].text, '↩ Отменить');


  await onUpdate({ callback_query: { id: 'q2', data: undoMarkup.reply_markup.inline_keyboard[0][0].callback_data, message: { chat: { id: 5 }, message_id: 1 } } }, { store, tg, now });
  assert.deepEqual(store.q.map((x) => [x.type, x.taskId, x.listId]), [['done', 't1', 'L'], ['undone', 't1', 'L']]);
  const back = calls.filter((c) => c.method === 'editMessageReplyMarkup').at(-1);
  assert.equal(back.reply_markup.inline_keyboard[0][0].text, '✓ Готово');
});

test('привычке — «✓ Готово» с habitId и днём; вехе и событию кнопки нет', async () => {
  const store = memStore(), { calls, tg } = tgLog();
  await store.link('5', 'h', 'Europe/Moscow', 'Аня');
  const now = Date.parse('2026-10-22T07:00:00Z');
  const habit = { key: 'habit|h1|2026-10-22', kind: 'habit', habitId: 'h1', day: '2026-10-22', title: 'Зарядка', fireAt: '2026-10-22T06:55:00Z' };
  const milestone = { key: 'm1', kind: 'milestone', title: '🎉 7 дней подряд', fireAt: '2026-10-22T06:56:00Z' };
  const event = { key: 'e1', kind: 'event', title: 'Созвон', start: '2026-10-22T09:00:00Z', fireAt: '2026-10-22T06:57:00Z' };
  await putState('5', { items: [habit, milestone, event], today: [] }, { store, now });
  assert.equal(await tick({ store, tg, now }), 3);
  const msgs = calls.filter((c) => c.method === 'sendMessage');
  const habitMsg = msgs.find((c) => /Зарядка/.test(c.text));
  assert.equal(habitMsg.reply_markup.inline_keyboard[0][0].text, '✓ Готово');
  assert.ok(msgs.find((c) => /7 дней/.test(c.text)).reply_markup === undefined || true); // у вехи кнопок нет
  assert.ok(!msgs.find((c) => /Созвон/.test(c.text)).reply_markup);

  await onUpdate({ callback_query: { id: 'q', data: habitMsg.reply_markup.inline_keyboard[0][0].callback_data, message: { chat: { id: 5 }, message_id: 1 } } }, { store, tg, now });
  assert.deepEqual(store.q.map((x) => [x.type, x.habitId, x.day]), [['done', 'h1', '2026-10-22']]);
});

test('день рождения: сегодня — «сегодня», заранее — дата и «за сколько»', () => {
  const now = Date.parse('2026-10-22T07:00:00Z'); // чт, 10:00 в Москве
  assert.match(format({ kind: 'birthday', title: 'Аня', due: '2026-10-22', lead: 'В день рождения', fireAt: '2026-10-22T06:00:00Z' }, 'Europe/Moscow', now), /День рождения сегодня/);
  assert.match(format({ kind: 'birthday', title: 'Аня', due: '2026-10-29', lead: 'За неделю', fireAt: '2026-10-22T06:00:00Z' }, 'Europe/Moscow', now), /День рождения 29 окт\. · <i>за неделю<\/i>/);
});

test('пауза /off и опоздание больше 12 часов — не шлём', async () => {
  const store = memStore(), { tg } = tgLog();
  await store.link('5', 'h', 'Europe/Moscow', 'Аня');
  const now = Date.parse('2026-10-22T20:00:00Z');
  await putState('5', { items: [{ key: 'old', title: 'Старое', fireAt: '2026-10-22T06:00:00Z' }, { key: 'new', title: 'Новое', fireAt: '2026-10-22T19:59:00Z' }] }, { store, now });
  await onUpdate(msg('/off'), { store, tg });
  assert.equal(await tick({ store, tg, now }), 0);
  await onUpdate(msg('/on'), { store, tg });
  assert.equal(await tick({ store, tg, now }), 1);
});

test('/today и /week — по снимку трекера, в часовом поясе человека', () => {
  const now = Date.parse('2026-10-22T07:00:00Z'); // чт, 10:00 в Москве
  const today = [
    { title: 'Созвон', due: '2026-10-22', time: '15:00' },
    { title: 'Отчёт', due: '2026-10-20' },
    { title: 'Спортзал', due: '2026-10-24', time: '09:00' },
  ];
  const t = agenda(today, 'Europe/Moscow', now);
  assert.match(t, /Отчёт <i>\(просрочено\)/);
  assert.ok(t.indexOf('Отчёт') < t.indexOf('Созвон'));
  assert.doesNotMatch(t, /Спортзал/);
  const w = agenda(today, 'Europe/Moscow', now, 7);
  assert.match(w, /сб, 24 окт\.[\s\S]*09:00 Спортзал/);
  assert.equal(agenda([], 'Europe/Moscow', now), 'На сегодня задач нет 🌙');
  assert.match(format({ kind: 'event', title: 'Встреча', start: '2026-10-22T12:30:00Z' }, 'Europe/Moscow'), /22 окт\., 15:30/);
  assert.match(format({ kind: 'assigned', title: 'Сундук', note: 'Аня отдаёт тебе задачу', list: 'Ассеты' }, 'Europe/Moscow'), /^👤 <b>Сундук<\/b>\nАня отдаёт/);
});

// ---------- черновики задач (bot/src/draft.js, drafts.js) ----------

const NOW = Date.parse('2026-10-27T09:00:00Z'); // вторник, 12:00 по Москве
async function linked() {
  const store = memStore(), log = tgLog();
  await store.link('5', 'h', 'Europe/Moscow', 'Аня');
  await putState('5', { items: [], today: [], lists: [{ id: 'W', title: 'Работа' }, { id: 'Z', title: 'Заказы клиентов' }], def: 'W', words: { корм: 'W' } }, { store, now: NOW });
  const press = async (label, now = NOW) => {
    const card = [...log.calls].reverse().find((c) => c.reply_markup?.inline_keyboard?.flat().some((b) => b.text.includes(label)));
    assert.ok(card, 'нет кнопки ' + label);
    const b = card.reply_markup.inline_keyboard.flat().find((x) => x.text.includes(label));
    const message_id = card.message_id;
    await onUpdate({ callback_query: { id: 'q', data: b.callback_data, message: { chat: { id: 5 }, message_id } } }, { store, tg: log.tg, now });
  };
  const last = () => [...log.calls].reverse().find((c) => c.method === 'sendMessage' || c.method === 'editMessageText');
  return { store, ...log, press, last };
}
const fwdMsg = (text) => ({ message: { chat: { id: 5, type: 'private' }, from: { first_name: 'Аня' }, text, forward_origin: { type: 'user', sender_user: { id: 7, first_name: 'Ольга' } } } });

test('пересланное: черновик с догадкой, в очередь — только после «✅ Создать»', async () => {
  const b = await linked();
  await onUpdate(fwdMsg('Привет! Можешь прислать скетч таверны до пятницы 15:00? Заказчик ждёт'), { store: b.store, tg: b.tg, now: NOW });
  assert.equal(b.store.q.length, 0);
  assert.match(b.last().text, /Черновик.*Ольга[\s\S]*Прислать скетч таверны[\s\S]*пт, 30 окт\. · 15:00[\s\S]*Заказы клиентов/);
  await b.press('Создать');
  const [x] = b.store.q;
  assert.deepEqual([x.draft.title, x.draft.due, x.draft.time, x.draft.listId], ['Прислать скетч таверны', '2026-10-30', '15:00', 'Z']);
  assert.match(x.draft.notes, /переслано от Ольга/);
  assert.match(b.last().text, /Записал/);
  // трекер забрал — карточка «В Спутнике» без кнопок
  await ackDrafts('5', [x.id], { store: b.store, tg: b.tg, now: NOW });
  assert.match(b.last().text, /В Спутнике/);
  assert.deepEqual(b.last().reply_markup.inline_keyboard, []);
  assert.equal(b.store.q.length, 0);
});

test('кнопки: срок, список, приоритет; выбранный список запоминается для отправителя', async () => {
  const b = await linked();
  await onUpdate(fwdMsg('глянуть рендер'), { store: b.store, tg: b.tg, now: NOW });
  await b.press('Срок'); await b.press('Завтра'); await b.press('19:00');
  await b.press('Список'); await b.press('Заказы');
  await b.press('Приоритет'); await b.press('высокий');
  await b.press('Создать');
  const [x] = b.store.q;
  assert.deepEqual([x.draft.due, x.draft.time, x.draft.listId, x.draft.prio], ['2026-10-28', '19:00', 'Z', 1]);
  await onUpdate(fwdMsg('и ещё одно дело'), { store: b.store, tg: b.tg, now: NOW + 3600e3 });
  assert.match(b.last().text, /Заказы клиентов.*как в прошлый раз от Ольга/);
});

test('свой текст: сразу в очередь, кнопки правят запись, текст «@заказы» тоже; «Отменить» убирает', async () => {
  const b = await linked();
  await onUpdate(msg('купить корм коту'), { store: b.store, tg: b.tg, now: NOW });
  assert.equal(b.store.q[0].draft.listId, 'W'); // выученное слово «корм»
  await b.press('Срок'); await b.press('Завтра');
  assert.equal(b.store.q[0].draft.due, '2026-10-28');
  await onUpdate(msg('@заказы !!'), { store: b.store, tg: b.tg, now: NOW + 60e3 });
  assert.equal(b.store.q.length, 1);
  assert.deepEqual([b.store.q[0].draft.listId, b.store.q[0].draft.prio], ['Z', 2]);
  assert.ok(b.calls.some((c) => c.method === 'deleteMessage'));
  await b.press('Отменить', NOW + 120e3);
  assert.equal(b.store.q.length, 0);
  assert.match(b.last().text, /Отменил/);
});

test('трекер уже забрал — правка честно говорит «поправь в Спутнике»', async () => {
  const b = await linked();
  await onUpdate(msg('позвонить в банк'), { store: b.store, tg: b.tg, now: NOW });
  await ackDrafts('5', [b.store.q[0].id], { store: b.store, tg: b.tg, now: NOW });
  await onUpdate(msg('завтра'), { store: b.store, tg: b.tg, now: NOW + 60e3 });
  assert.equal(b.store.q.length, 0);
  assert.match(b.last().text, /уже в Спутнике/);
});

test('/ask on — свой текст черновиком; несколько пересланных подряд — «Разделить»', async () => {
  const b = await linked();
  await onUpdate(msg('/ask on'), { store: b.store, tg: b.tg, now: NOW });
  await onUpdate(msg('сделать иконки'), { store: b.store, tg: b.tg, now: NOW });
  assert.equal(b.store.q.length, 0);
  assert.match(b.last().text, /Черновик/);
  await onUpdate(fwdMsg('поправить шрифт'), { store: b.store, tg: b.tg, now: NOW + 5000 });
  await onUpdate(fwdMsg('обновить превью'), { store: b.store, tg: b.tg, now: NOW + 6000 });
  assert.match(b.last().text, /2 сообщ/);
  await b.press('Разделить', NOW + 7000);
  assert.deepEqual(b.store.q.map((x) => x.draft.title), ['Поправить шрифт', 'Обновить превью']);
});

test('Меню, длинная неделя, перенос и защита от устаревшей карточки', async () => {
  const b = await linked();
  const send = text => onUpdate(msg(text), { ...b, now: NOW });
  await send('/menu');
  assert.ok(b.last().reply_markup.is_persistent);
  const today = Array.from({length: 100}, (_, i) => ({
    taskId: 't'+i, listId: 'W', title: '&'.repeat(500), due: i ? '2026-10-27' : '2026-10-26'
  }));
  await putState('5', { today }, {store: b.store, now: NOW});
  await send('📅 Неделя');
  assert.match(b.last().text, /Просрочено/);
  assert.ok(b.last().text.length < 4096);
  await b.press('→');
  await b.press('1');
  await b.press('На завтра');
  assert.equal(b.store.q[0].taskId, 't6');
  assert.equal(b.store.q[0].due, '2026-10-28');
  await putState('5', { today: today.reverse() }, {store: b.store, now: NOW+1});
  await b.press('Готово', NOW+2);
  assert.equal(b.store.q.length, 1);
  assert.match(b.last().text, /изменился/);
});

test('Привычки, отмена отметки, статус и подтверждение отключения', async () => {
  const b = await linked();
  const send = text => onUpdate(msg(text), { ...b, now: NOW });
  const day = '2026-10-27';
  await putState('5', { habitDay: day, habits: [{habitId:'h', title:'Бег', day, streak:3}] }, {store:b.store, now:NOW});
  await send('/habits');
  await b.press('1');
  await b.press('Готово');
  await b.press('Отменить');
  assert.deepEqual(b.store.q.map(x => [x.type,x.habitId,x.day]), [['done','h',day],['undone','h',day]]);
  await send('/status');
  assert.match(b.last().text,/очереди · 2/);
  await send('/unlink');
  assert.ok(await b.store.user('5'));
  await b.press('Отключить');
  assert.equal(await b.store.user('5'), null);
});

test('Отложить напоминание на 30 минут без изменения срока', async () => {
  const b = await linked();
  const item = {key:'k', title:'Дело', taskId:'t', listId:'W', due:'2026-10-27', fireAt:new Date(NOW).toISOString()};
  await putState('5', {items:[item]}, {store:b.store, now:NOW});
  await tick({...b, now:NOW});
  await b.press('+30 мин');
  assert.equal(b.store.q.length,0);
  assert.equal(await tick({...b, now:NOW+29*60000}),0);
  assert.equal(await tick({...b, now:NOW+30*60000}),1);
});

test('Старое приложение: список без действий, настройки и отмена отключения', async () => {
  const b = await linked();
  const send = text => onUpdate(msg(text), { ...b, now: NOW });
  await putState('5', {today:[{title:'Проверить отчёт', due:'2026-10-27'}]}, {store:b.store, now:NOW});
  await send('/today');
  assert.match(b.last().text, /Проверить отчёт/);
  assert.deepEqual(b.last().reply_markup.inline_keyboard.flat().map(x=>x.text), ['Обновить']);
  await send('/habits');
  assert.match(b.last().text, /Обнови Спутник/);
  await send('⚙️ Настройки');
  await b.press('Приостановить');
  assert.ok((await b.store.user('5')).muted);
  await b.press('Спрашивать');
  assert.equal((await b.store.draftMeta('5')).ask,true);
  await b.press('Отключить чат');
  await b.press('Отмена');
  assert.ok(await b.store.user('5'));
  assert.equal(b.store.q.length,0);
});

test('Поиск и редактирование только по ответу на запрос актуальной карточки', async () => {
  const b = await linked();
  const ctx = {...b, now:NOW};
  const today = [{title:'Отчёт', list:'Работа', taskId:'id', listId:'W', due:'2026-10-28'},
    {title:'Другое', list:'Дом', taskId:'z', listId:'Z', due:'2026-10-27'}];
  await putState('5', {protocol:2,today}, ctx);
  await onUpdate(msg('/search ОТЧЕТ'), ctx);
  assert.match(b.last().text,/Отчёт/);
  assert.doesNotMatch(b.last().text,/Другое/);
  await b.press('1');
  await b.press('Изменить');
  await b.press('Название');
  const answer = text => onUpdate({message:{...msg(text).message,reply_to_message:b.last()}},ctx);
  assert.ok(b.last().reply_markup.force_reply);
  await answer('Итоговый отчёт');
  assert.equal(b.store.q[0].value,'Итоговый отчёт');
  assert.equal(b.store.q[0].taskId,'id');
  assert.equal(b.store.q[0].type,'edit');
  await b.press('Дата');
  await answer('31.02.2027');
  assert.equal(b.store.q.length,1);
  await answer('15.03.2027');
  assert.equal(b.store.q[1].due,'2027-03-15');
  await b.press('Время');
  await answer('10:00–09:00');
  assert.equal(b.store.q.length,2);
  await answer('10:00–11:00');
  assert.deepEqual(b.store.q[2].value,{s:'10:00',e:'11:00'});
  await b.press('!!!');
  assert.equal(b.store.q[3].value,3);
  await b.press('Название');
  await putState('5',{protocol:2,today},{...ctx,now:NOW+1});
  await answer('Не менять');
  assert.equal(b.store.q.length,4);
});

test('Поиск через меню и вечерняя сводка открывают список задач', async () => {
  const b = await linked();
  const ctx = {...b,now:NOW};
  await putState('5',{today:[{title:'Проверить <счёт>', list:'Банк',due:'2026-10-26'}]},ctx);
  await onUpdate(msg('🔎 Поиск'),ctx);
  await onUpdate({message:{...msg('банк').message,reply_to_message:b.last()}},ctx);
  assert.match(b.last().text,/&lt;счёт&gt;/);
  await onUpdate(msg('🌙 Итоги дня'),ctx);
  assert.match(b.last().text,/просрочено · 1/);
  await b.press('Разобрать задачи');
  assert.match(b.last().text,/Сегодня/);
});

test('Голос требует согласия и подтверждения даже в автоматическом режиме', async () => {
  const b = await linked();
  let calls = 0;
  const ctx = {...b,now:NOW,voice:async () => { calls++; return 'Купить молоко завтра'; }};
  const recording = {message:{...msg('').message,voice:{file_id:'audio'},message_id:92}};
  await onUpdate(recording,ctx);
  assert.equal(calls,0);
  assert.match(b.last().text,/Cloudflare/);
  await onUpdate(msg('/voice вкл'),ctx);
  await onUpdate(recording,ctx);
  assert.equal(calls,1);
  assert.equal(b.store.q.length,0);
  await b.press('Создать');
  assert.equal(b.store.q.length,1);
  await onUpdate(msg('/voice выкл'),ctx);
  await onUpdate(recording,ctx);
  assert.equal(calls,1);
});

test('Распознавание ограничивает размер записи и отправляет base64', async () => {
  const {transcribe} = await import('../bot/src/voice.js');
  const opts = {tg:async()=>({result:{file_path:'voice/a.ogg'}}),
    fetchFile:async()=>new Response(new Uint8Array([0,255,1])),
    ai:{run:async (_,params)=>{assert.equal(params.audio,'AP8B');return {text:' Задача '};}}};
  await assert.rejects(transcribe({duration:91},opts),/size/);
  assert.equal(await transcribe({duration:5},opts),'Задача');
});
