import { prompt, reply, search } from './input.js';
import { evening } from './evening.js';
// Общий бот Спутника — логика без Cloudflare: команды, привязка, напоминания.
// Хранилище (store) и Telegram (tg) передаются снаружи: в воркере — D1 и fetch (store.js, index.js),
// в тестах — память (tests/shared-bot.test.js).
//
// Ключей Google здесь нет. Трекер сам присылает список напоминаний и задачи на неделю (PUT /state)
// и забирает то, что человек написал боту (GET /inbox) — задачи в Google создаёт уже трекер.
// Утренняя сводка (задачи дня + новости) — brief.js. Черновики задач (пересланное, кнопки правки) — drafts.js.

import { keyboard, menuCommand, screen, button, addDays } from './menu.js';
import { briefCommand } from './brief.js';
import { onDraftMessage, onDraftButton, askCommand } from './drafts.js';
import { senderOf, parseData } from './draft.js';

export const CODE_TTL = 15 * 60e3; // код привязки живёт 15 минут
export const LATE_LIMIT = 12 * 3600e3; // опоздавшее больше чем на 12 ч не шлём
export const KEEP_SENT = 3 * 864e5;
export const LINK_TRIES = 10; // неверных кодов с одного адреса за час — потом ждать
export const MAX_STATE = 256 * 1024; // байт в PUT /state
const MONTHS = ['янв.', 'февр.', 'мар.', 'апр.', 'мая', 'июн.', 'июл.', 'авг.', 'сент.', 'окт.', 'нояб.', 'дек.'];
const DOW = ['вс', 'пн', 'вт', 'ср', 'чт', 'пт', 'сб'];

export const HELP = [
  '🛰 <b>Спутник</b>',
  'Пиши сюда задачи обычным текстом — «купить корм завтра 18:00» — они появятся в Спутнике. Под ответом — кнопки: срок, список, приоритет, напоминание.',
  'Перешли любое сообщение — пришлю черновик задачи: создашь одной кнопкой или поправишь.',
  '',
  '/menu — открыть меню, /settings — настройки',
  '/habits — привычки, /status — синхронизация',
  '/search отчёт — поиск по задачам и спискам',
  '/evening — итоги дня, /evening 21:00 — включить, /evening выкл — отключить',
  '/voice — голосовые черновики',
  '/today — задачи на сегодня',
  '/week — на неделю',
  '/brief — утренняя сводка сейчас, /brief 7:30 — время, /brief выкл — не присылать',
  '/ask on — свои сообщения тоже черновиком, /ask off — сразу задачей',
  '/off — не присылать напоминания, /on — снова присылать',
  '/unlink — отключить этот чат от Спутника',
].join('\n');

export const esc = (s) => String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** Части даты в часовом поясе человека: { y, m, d, hh, mm, dow, ymd }. */
export function parts(date, tz) {
  const f = new Intl.DateTimeFormat('en-CA', { timeZone: tz || 'Europe/Moscow', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', weekday: 'short', hourCycle: 'h23' });
  const p = Object.fromEntries(f.formatToParts(date).map((x) => [x.type, x.value]));
  const dow = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].indexOf(p.weekday);
  return { y: +p.year, m: +p.month, d: +p.day, hh: +p.hour, mm: p.minute, dow, ymd: `${p.year}-${p.month}-${p.day}` };
}
const dayText = (ymd) => { const [, m, d] = ymd.split('-').map(Number); return `${d} ${MONTHS[m - 1]}`; };

/** Текст напоминания — как у личного бота (reminders/Code.gs, format_). */
export function format(item, tz, now = Date.now()) {
  if (item.kind === 'birthday') {
    const today = item.due && item.due === parts(new Date(now), tz).ymd;
    const when = today ? 'сегодня' : `${dayText(item.due)}${item.lead ? ` · <i>${esc(item.lead.toLowerCase())}</i>` : ''}`;
    return `🎂 <b>${esc(item.title)}</b>\nДень рождения ${when}`;
  }
  if (item.kind === 'event') {
    const when = item.start ? (() => { const p = parts(new Date(item.start), tz); return `${dayText(p.ymd)}, ${p.hh}:${p.mm}`; })() : `${dayText(item.due)}, весь день`;
    return [`📅 <b>${esc(item.title)}</b>`, when, ...(item.note ? [esc(item.note)] : [])].join('\n');
  }
  if (item.kind === 'habit') { const p = parts(new Date(item.fireAt), tz); return `⏰ <b>${esc(item.title)}</b>\nПривычка · ${p.hh}:${p.mm}`; }
  const lines = [`${item.kind === 'milestone' || item.kind === 'test' ? '' : item.kind === 'assigned' ? '👤 ' : '🔔 '}<b>${esc(item.title)}</b>`];
  if (item.due) lines.push(`Срок: ${dayText(item.due)}${item.time ? `, ${item.time}` : ''}`);
  if (item.note) lines.push(esc(item.note));
  if (item.list) lines.push(`<i>${esc(item.list)}</i>`);
  return lines.join('\n');
}

/** Задачи дня из снимка трекера: today = [{ title, due: 'ГГГГ-ММ-ДД', time?: 'ЧЧ:ММ', list? }]. */
export function agenda(today, tz, now, days = 1) {
  const p0 = parts(new Date(now), tz);
  const out = [];
  for (let i = 0; i < days; i++) {
    const p = parts(new Date(now + i * 864e5), tz);
    const items = (today ?? []).filter((t) => t.due === p.ymd || (i === 0 && t.due && t.due < p0.ymd))
      .sort((a, b) => (a.due < p0.ymd ? -1 : 0) - (b.due < p0.ymd ? -1 : 0) || (a.time ?? '99').localeCompare(b.time ?? '99'));
    if (days === 1 || items.length) {
      if (days > 1) out.push(`<b>${DOW[p.dow]}, ${dayText(p.ymd)}</b>`);
      for (const t of items) out.push(`• ${t.time ? `${t.time} ` : ''}${esc(t.title)}${t.due < p0.ymd ? ' <i>(просрочено)</i>' : ''}`);
    }
  }
  if (!out.length) return days === 1 ? 'На сегодня задач нет 🌙' : 'На неделю задач нет 🌙';
  return (days === 1 ? '<b>Сегодня</b>\n' : '') + out.join('\n');
}

export const newCode = (rand = Math.random) => String(Math.floor(100000 + rand() * 900000));

export async function sha256(text) {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

/** Ближайшее время, когда у человека что-то сработает (для выборки в cron). null — нечего ждать. */
export function nextAt(state, sentKeys, now) {
  let best = null;
  for (const it of [...(state.items ?? []), ...(state.snoozed ?? [])]) {
    const at = Date.parse(it.fireAt);
    if (!at || sentKeys.has(it.key) || now - at > LATE_LIMIT) continue;
    if (best === null || at < best) best = at;
  }
  return best;
}

// ---------- сообщения из Telegram ----------

export async function onUpdate(u, { store, tg, voice, news = async () => null, now = Date.now(), rand = Math.random }) {
  if (u.callback_query) return onButton(u.callback_query, { store, tg, now });
  const msg = u.message;
  if (!msg?.chat || msg.chat.type !== 'private') return;
  const chat = String(msg.chat.id);
  const text = String(msg.text ?? msg.caption ?? '').trim();
  const say = (t, markup) => tg('sendMessage', { chat_id: chat, text: t, parse_mode: 'HTML', disable_web_page_preview: true, ...(markup ? { reply_markup: markup } : {}) });
  const user = await store.user(chat);
  const cmd = senderOf(msg) ? '' : menuCommand(msg.text) || (text.match(/^\/(\w+)/)?.[1] ?? '').toLowerCase();

  if (cmd === 'start' || (!user && !cmd && (text || senderOf(msg)))) {
    if (user && cmd === 'start') return say('Этот чат уже подключён к Спутнику ✓\n\n' + HELP, keyboard);
    const code = newCode(rand);
    await store.putCode(code, chat, msg.from?.first_name ?? '', now + CODE_TTL);
    return say(`Привет! Я бот Спутника 🛰\n\nКод для подключения: <b>${code}</b>\nВведи его в Спутнике: «Настройки» → «Telegram». Код действует 15 минут.`);
  }
  if (cmd === 'help' || cmd === 'menu') return say(HELP, user ? keyboard : undefined);
  if (!user) return say('Сначала подключи Спутник: отправь /start и введи код в приложении.');
  const open = view => screen('m:' + view, { store, user, chat, now, day: parts(new Date(now), user.tz).ymd, esc, tg,
    show: (text, rows) => say(text, { inline_keyboard: rows }) });
  const ctx = { chat, user, now, store, tg, say, open };
  const arg = menuCommand(msg.text) ? '' : text.replace(/^\/\w+(@\w+)?/, '').trim();
  if (cmd === 'evening') return evening(arg, ctx);
  if (cmd === 'search') return arg ? search(arg, ctx) : prompt('search', null, ctx);
  if (cmd === 'voice' || msg.voice) {
    const meta = await store.draftMeta(chat) || {};
    if (cmd === 'voice' && /^(off|выкл)$/i.test(arg)) {
      await store.setDraftMeta(chat, { ...meta, voice: false });
      return say('Распознавание отключено.');
    }
    if (!voice) return say('Голосовой ввод пока недоступен. Пришли задачу текстом.');
    if (cmd === 'voice' && /^(on|вкл)$/i.test(arg)) {
      await store.setDraftMeta(chat, { ...meta, voice: true });
      return say('Голосовой ввод включён. Пришли запись до 90 секунд. Отключить — /voice выкл');
    }
    if (!msg.voice || !meta.voice) return say('Для распознавания запись передаётся в Cloudflare Workers AI. Результат появится в черновике. Включить — /voice вкл, отключить — /voice выкл.');
    let transcript;
    try { transcript = await voice(msg.voice); }
    catch (e) { return say(e.message === 'size' ? 'Пришли запись до 90 секунд и 2 МБ.' : 'Не удалось распознать запись. Попробуй ещё раз или пришли текст.'); }
    if (!transcript) return say('Не расслышал задачу. Попробуй ещё раз.');
    return onDraftMessage({ text: transcript, message_id: msg.message_id }, chat, user, { store, tg, now, voice: true });
  }
  if (!cmd && msg.reply_to_message && await reply(msg, ctx)) return;
  if (['today','week','habits','settings','status','unlink','stop'].includes(cmd)) return open(cmd === 'stop' ? 'unlink' : cmd);
  if (cmd === 'brief') return briefCommand(chat, arg, { store, tg, news, now });
  if (cmd === 'ask') return askCommand(chat, text.replace(/^\/\w+(@\w+)?/, '').trim(), { store, tg });
  if (cmd === 'off') { await store.setMuted(chat, true); return say('Напоминания на паузе. Включить — /on'); }
  if (cmd === 'on') { await store.setMuted(chat, false); return say('Напоминания снова включены ✓'); }
  if (cmd) return say('Не знаю такой команды.\n\n' + HELP);
  return onDraftMessage(msg, chat, user, { store, tg, now }); // пересланное, правка карточки или новая задача
}

async function onButton(q, { store, tg, now }) {
  const chat = String(q.message?.chat?.id ?? q.from?.id ?? '');
  if (q.data?.startsWith('m:')) {
    const user = await store.user(chat);
    const show = async (text, rows) => {
      try {
        await tg('editMessageText', { chat_id: chat, message_id: q.message.message_id, text, parse_mode: 'HTML', reply_markup: { inline_keyboard: rows } });
      } catch (e) {
        if (!String(e).includes('message is not modified')) throw e;
        return 'Данные не изменились';
      }
    };
    const note = user ? await screen(q.data, { store, user, chat, now, day: parts(new Date(now), user.tz).ymd, esc, show, tg }) : 'Подключи Спутник — /start';
    return tg('answerCallbackQuery', { callback_query_id: q.id, text: note || '' });
  }
  if (parseData(q.data)) { // карточка черновика (drafts.js)
    if (!(await store.user(chat))) return tg('answerCallbackQuery', { callback_query_id: q.id, text: 'Сначала подключи Спутник: /start' });
    const note = await onDraftButton(q, chat, { store, tg, now });
    return tg('answerCallbackQuery', { callback_query_id: q.id, text: String(note || '').slice(0, 190) });
  }
  const [act, id] = String(q.data ?? '').split(':');
  const answer = (text) => tg('answerCallbackQuery', { callback_query_id: q.id, text });
  if (act === 'x') return answer(''); // подпись «уже сделано» на месте кнопки
  const sent = id ? await store.sentById(chat, +id) : null;
  if (!sent) return answer('Это напоминание уже не найти');
  const item = sent.item;
  const doneBtn = () => ({ text: '✓ Готово', callback_data: `d:${id}` });
  const undoBtn = () => ({ text: '↩ Отменить', callback_data: `u:${id}` });
  const setButtons = (btn) => tg('editMessageReplyMarkup', { chat_id: chat, message_id: q.message?.message_id, reply_markup: { inline_keyboard: [btn ? [btn] : []] } }).catch(() => {});
  if (['s10','s30','s60'].includes(act)) {
    const minutes = Number(act.slice(1));
    await store.addSnooze(chat, { ...item, key: 'later:' + id, fireAt: new Date(now + minutes * 60000).toISOString() });
    await setButtons(doneBtn());
    return answer('Напомню через ' + minutes + ' мин');
  }
  if (act === 'tom' && item.taskId && item.listId) {
    const user = await store.user(chat);
    const due = addDays(parts(new Date(now), user.tz).ymd, 1);
    await store.addInbox(chat, { type: 'move', taskId: item.taskId, listId: item.listId, due, at: now });
    await setButtons(doneBtn());
    return answer('Перенос на завтра в очереди');
  }
  if (act === 'd') {
    await store.addInbox(chat, { type: 'done', taskId: item.taskId, listId: item.listId, habitId: item.habitId, day: item.day, title: item.title, at: now });
    await setButtons(undoBtn());
    return answer('✓ Отмечу в Спутнике');
  }
  if (act === 'u') {
    await store.addInbox(chat, { type: 'undone', taskId: item.taskId, listId: item.listId, habitId: item.habitId, day: item.day, title: item.title, at: now });
    await setButtons(doneBtn());
    return answer('Отменил — верну как было');
  }
  return answer('');
}

// ---------- запросы трекера ----------

/** Трекер ввёл код: связываем чат с ключом этого человека. */
export async function link({ code, key, tz }, { store, tg, now = Date.now(), ip = '' }) {
  if (!/^\d{6}$/.test(String(code ?? '')) || String(key ?? '').length < 32) return { status: 400, body: { error: 'Нужен код из 6 цифр' } };
  // Перебор кодов: с одного адреса — не больше LINK_TRIES неверных за час.
  if ((await store.tries(ip, now - 3600e3)) >= LINK_TRIES) return { status: 429, body: { error: 'Слишком много попыток — подожди час' } };
  const c = await store.takeCode(String(code));
  if (!c || c.exp < now) { await store.addTry(ip, now); return { status: 404, body: { error: 'Код не подошёл или устарел — отправь боту /start ещё раз' } }; }
  await store.link(c.chat, await sha256(key), tz || 'Europe/Moscow', c.name);
  await tg('sendMessage', { chat_id: c.chat, text: '✓ Спутник подключён. Сюда будут приходить напоминания, а задачи можно писать мне текстом.\n\n' + HELP, reply_markup: keyboard, parse_mode: 'HTML' }).catch(() => {});
  return { status: 200, body: { ok: true, name: c.name } };
}

/** Трекер прислал напоминания и задачи на неделю. */
export async function putState(chat, body, { store, now = Date.now() }) {
  const items = Array.isArray(body?.items) ? body.items.slice(0, 500) : [];
  const today = Array.isArray(body?.today) ? body.today.slice(0, 300) : [];
  const prev = (await store.state(chat)) ?? {};
  // Списки, основной и выученные слова — для догадки в черновиках (drafts.js). Старый трекер их не шлёт — остаются прежние.
  const lists = Array.isArray(body?.lists) ? body.lists.slice(0, 100).map((l) => ({ id: String(l.id), title: String(l.title).slice(0, 80) })) : prev.lists;
  const words = body?.words && typeof body.words === 'object' ? Object.fromEntries(Object.entries(body.words).slice(0, 500)) : prev.words;
  const state = { protocol: body?.protocol, items, today, habits: Array.isArray(body?.habits) ? body.habits.slice(0, 100) : [], habitDay: body?.habitDay, snoozed: (prev.snoozed ?? []).filter((x) => now - Date.parse(x.fireAt) <= LATE_LIMIT), at: now,
    ...(lists ? { lists } : {}), ...(words ? { words } : {}), ...(body?.def || prev.def ? { def: body?.def ?? prev.def } : {}) };
  await store.putState(chat, state, body?.tz, nextAt(state, await store.sentKeys(chat), now));
  return { status: 200, body: { ok: true } };
}

/** Раз в минуту: шлём, что пришло время. */
export async function tick({ store, tg, now = Date.now() }) {
  let n = 0;
  for (const u of await store.due(now)) {
    const st = (await store.state(u.chat)) ?? {};
    const sentKeys = await store.sentKeys(u.chat);
    for (const it of [...(st.items ?? []), ...(st.snoozed ?? [])]) {
      const at = Date.parse(it.fireAt);
      if (!at || at > now || sentKeys.has(it.key)) continue;
      if (now - at <= LATE_LIMIT) {
        const id = await store.markSent(u.chat, it, now);
        // «✓ Готово» — задачам (закроет в Google Tasks) и привычкам (отметка дня в слое). После нажатия — «↩ Отменить».
        const rows = (it.kind !== 'milestone' && it.kind !== 'test' && ((it.taskId && it.listId) || it.habitId))
          ? [[{ text: '✓ Готово', callback_data: `d:${id}` }]] : [];
        if (rows.length) {
          rows.push([10, 30, 60].map(m => button('+' + m + ' мин', 's' + m + ':' + id)));
          if (it.taskId && it.listId) rows.push([button('Перенести на завтра', 'tom:' + id)]);
        }
        try {
          await tg('sendMessage', { chat_id: u.chat, text: format(it, u.tz), parse_mode: 'HTML', disable_web_page_preview: true, ...(rows.length ? { reply_markup: { inline_keyboard: rows } } : {}) });
          n++;
        } catch (e) {
          // Человек заблокировал бота — дальше не шлём, пока снова не напишет /on.
          if (/403/.test(String(e))) { await store.setMuted(u.chat, true); break; }
          await store.unmarkSent(u.chat, id); // попробуем через минуту
          continue;
        }
      } else await store.markSent(u.chat, it, now);
      sentKeys.add(it.key);
    }
    await store.setNext(u.chat, nextAt(st, sentKeys, now));
  }
  await store.purge(now - KEEP_SENT);
  return n;
}
