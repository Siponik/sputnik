import { parts, esc } from './logic.js';
import { button } from './menu.js';

function summary(st, day, now) {
  if (!st) return ['Жду данные из Спутника. Открой приложение на компьютере.'];
  const tasks = st.today.filter(t => t.due && t.due <= day);
  const lines = ['🌙 <b>Итоги дня</b>', 'Открытые задачи · ' + tasks.length + '  /  просрочено · ' + tasks.filter(t => t.due < day).length];
  for (const t of tasks.slice(0, 5)) lines.push('• ' + esc(Array.from(t.title || '').slice(0, 90).join('')));
  if (tasks.length > 5) lines.push('Ещё ' + (tasks.length - 5));
  if (st.habitDay === day) lines.push('Привычки · ' + st.habits.filter(h => h.done).length + ' из ' + st.habits.length);
  const minutes = Math.max(0, Math.floor((now - st.at) / 60000));
  lines.push('<i>По данным приложения ' + (minutes < 60 ? minutes + ' мин' : Math.floor(minutes/60) + ' ч') + ' назад</i>');
  return [lines.join('\n'), { inline_keyboard: [[button('Разобрать задачи', 'm:today'), button('Привычки', 'm:habits')]] }];
}

export async function evening(arg, { store, user, chat, now, say }) {
  if (!arg) return say(...summary(await store.state(chat), parts(new Date(now), user.tz).ymd, now));
  if (/^(выкл|off)$/i.test(arg)) {
    await store.setEvening(chat, null);
    return say('Вечерняя сводка отключена.');
  }
  const time = /^([01]?\d|2[0-3]):([0-5]\d)$/.exec(arg);
  if (!time) return say('Включить — /evening 21:00, отключить — /evening выкл');
  await store.setEvening(chat, +time[1]*60 + +time[2]);
  return say('Вечерняя сводка ежедневно в ' + arg + ' · ' + esc(user.tz));
}

export async function eveningTick({ store, tg, now = Date.now() }) {
  for (const u of await store.eveningUsers()) {
    const p = parts(new Date(now), u.tz);
    const diff = p.hh*60 + Number(p.mm) - u.at;
    if (diff < 0 || diff > 15 || u.sent === p.ymd) continue;
    const [text, reply_markup] = summary(await store.state(u.chat), p.ymd, now);
    if (!await store.claimEvening(u.chat, p.ymd)) continue;
    try {
      await tg('sendMessage', { chat_id: u.chat, text, reply_markup, parse_mode: 'HTML' });
    } catch (e) {
      if (/403/.test(String(e))) await store.setMuted(u.chat, true);
      else await store.retryEvening(u.chat, p.ymd);
    }
  }
}
