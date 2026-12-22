// Only replies to a specific bot prompt may change an existing task.
const help = {
  title: 'Новое название, до 250 символов',
  due: 'Новый срок в формате ДД.ММ.ГГГГ',
  slot: 'Интервал, например 09:00–10:30. Чтобы убрать время, отправь «-»',
  search: 'Что искать среди задач недели и просроченных? Введи название задачи или списка',
};

export async function prompt(field, target, { chat, store, tg, now }) {
  const name = target ? ' · ' + target.title.slice(0, 100) : '';
  const r = await tg('sendMessage', { chat_id: chat, text: '✍ ' + help[field] + name,
    reply_markup: { force_reply: true, selective: true } });
  const meta = await store.draftMeta(chat) || {};
  meta.prompt = { field, target, at: now, id: r.result.message_id };
  await store.setDraftMeta(chat, meta);
}

export function parseEdit(field, raw) {
  const text = raw.trim();
  if (field === 'title' && text && Array.from(text).length <= 250) return text;
  if (field === 'due') {
    const m = /^(\d{1,2})\.(\d{1,2})\.(20\d\d)$/.exec(text);
    if (!m) return;
    const day = [m[3], m[2].padStart(2,'0'), m[1].padStart(2,'0')].join('-');
    if (Number.isFinite(Date.parse(day)) && new Date(day).toISOString().startsWith(day)) return day;
  }
  if (field === 'slot') {
    if (text === '-') return null;
    const m = /^([01]\d|2[0-3]):([0-5]\d)\s*[-–—]\s*([01]\d|2[0-3]):([0-5]\d)$/.exec(text);
    if (m && m[1]+m[2] < m[3]+m[4]) return { s: m[1]+':'+m[2], e: m[3]+':'+m[4] };
  }
}

export async function search(raw, { chat, store, now, say, open }) {
  const query = raw.trim();
  if (!query || query.length > 100) return say('Укажи от 1 до 100 символов, например /search отчёт');
  const meta = await store.draftMeta(chat) || {};
  const view = 'find' + now.toString(36);
  await store.setDraftMeta(chat, { ...meta, search: { view, query, at: now } });
  return open(view);
}

export async function reply(msg, ctx) {
  const { chat, store, now, say } = ctx;
  const meta = await store.draftMeta(chat) || {};
  const p = meta.prompt;
  if (!p || p.id !== msg.reply_to_message.message_id || now - p.at > 600000) {
    if (msg.reply_to_message.text?.startsWith('✍ ')) {
      await say('Запрос устарел. Открой карточку или поиск заново.');
      return true;
    }
    return false;
  }
  if (p.field === 'search') {
    await search(msg.text || '', ctx);
    return true;
  }
  const st = await store.state(chat);
  const { taskId, listId } = p.target;
  if (st?.protocol !== 2 || st.at !== p.target.version || !st.today.some(t => t.taskId === taskId && t.listId === listId)) {
    await say('Данные изменились. Открой задачу заново.');
    return true;
  }
  const value = parseEdit(p.field, msg.text || '');
  if (value === undefined) {
    await prompt(p.field, p.target, ctx);
    return true;
  }
  const change = p.field === 'due' ? { type: 'move', due: value } : { type: 'edit', field: p.field, value };
  await store.addInbox(chat, { taskId, listId, ...change, at: now }, 'reply:' + p.id);
  delete meta.prompt;
  await store.setDraftMeta(chat, meta);
  await say('Изменение в очереди. Жду синхронизацию со Спутником.');
  return true;
}
