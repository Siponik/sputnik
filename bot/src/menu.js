import { prompt } from './input.js';
const labels = [['☀️ Сегодня', '📅 Неделя'], ['🔥 Привычки', '📰 Сводка'], ['🔎 Поиск', '🌙 Итоги дня'], ['🔄 Статус', '⚙️ Настройки']];
export const keyboard = { keyboard: labels, resize_keyboard: true, is_persistent: true };
const commands = ['today', 'week', 'habits', 'brief', 'search', 'evening', 'status', 'settings'];
export const menuCommand = text => commands[labels.flat().indexOf(text)];
export const button = (text, callback_data) => ({ text, callback_data });
const pageSize = 6;
const clip = s => Array.from(String(s ?? '')).slice(0, 100).join('');
export const addDays = (day, n) => new Date(Date.parse(day) + n * 86400000).toISOString().slice(0, 10);
const date = day => day.slice(5).split('-').reverse().join('.');
const refresh = view => button('Обновить', 'm:' + view);

export async function screen(data, { store, user, chat, now, day, esc, show, tg }) {
  const [, view, pageStr = '0', stamp, index, action] = data.split(':');
  const st = await store.state(chat);
  const age = st?.at ? Math.max(0, Math.floor((now - st.at) / 60000)) : null;
  const status = age === null ? 'Жду первую синхронизацию' :
    'Данные обновлены ' + (age < 1 ? 'только что' : age < 60 ? age + ' мин назад' : Math.floor(age / 60) + ' ч назад');
  if (view === 'status') {
    const count = store.inboxCount ? await store.inboxCount(chat) : (await store.inbox(chat)).length;
    return show(status + '\nДействий в очереди · ' + count + '\nДля синхронизации открой Спутник на компьютере.', [[refresh(view)]]);
  }
  if (view === 'unlink') return show('Отключить Спутник? Черновики и действия в очереди будут удалены.', [
    [button('Отключить', 'm:confirm:0:' + now), button('Отмена', 'm:settings')] ]);
  if (view === 'confirm') {
    if (!(now >= +stamp && now - +stamp < 300000 && +stamp >= (user.created || 0))) return 'Подтверждение устарело';
    await store.unlink(chat);
    return show('Чат отключён. Подключить снова — /start', []);
  }
  if (view === 'settings') {
    const meta = await store.draftMeta(chat) || {};
    if (pageStr === 'mute' || pageStr === 'resume') {
      user.muted = pageStr === 'mute';
      await store.setMuted(chat, user.muted);
    }
    if (pageStr === 'ask' || pageStr === 'auto') {
      meta.ask = pageStr === 'ask';
      await store.setDraftMeta(chat, meta);
    }
    return show('<b>Настройки</b> · ' + esc(user.tz) + '\nВремя сводки — /brief 8:00, отключить — /brief выкл\nИтоги дня — /evening 21:00, отключить — /evening выкл\nГолосовой ввод — /voice', [
      [button(user.muted ? 'Включить напоминания' : 'Приостановить напоминания', 'm:settings:' + (user.muted ? 'resume' : 'mute'))],
      [button(meta.ask ? 'Создавать сразу' : 'Спрашивать перед созданием', 'm:settings:' + (meta.ask ? 'auto' : 'ask'))],
      [button('Отключить чат', 'm:unlink')] ]);
  }
  if (!st) return show(status + '. Открой Спутник на компьютере.', [[refresh(view)]]);
  const find = view.startsWith('find');
  const search = find && (await store.draftMeta(chat))?.search;
  if (find && (search?.view !== view || now - search.at > 1800000)) return show('Поиск устарел. Введи /search заново.', []);
  const normalize = s => String(s || '').toLowerCase().replaceAll('ё', 'е');
  const habits = view === 'habits';
  if (habits && st.habitDay !== day) return show('Нет данных о привычках за сегодня. Обнови Спутник и запусти синхронизацию.', [[refresh(view)]]);
  const version = (st.at || 0).toString(36) + day.replaceAll('-', '');
  if (stamp && stamp !== version) return show('Список изменился. Открой актуальные данные.', [[refresh(view)]]);
  const list = habits ? st.habits : (st.today || []).filter(t => find
      ? normalize(t.title + ' ' + t.list).includes(normalize(search.query))
      : t.due && t.due <= addDays(day, view === 'week' ? 6 : 0))
    .sort((a,b) => a.due.localeCompare(b.due) || (a.time || '99').localeCompare(b.time || '99'));
  const page = Math.max(0, Math.min(Number(pageStr) || 0, Math.ceil(list.length / pageSize) - 1));
  const prefix = 'm:' + view + ':' + page + ':' + version;
  const back = [button('← К списку', prefix)];
  if (index !== undefined) {
    const item = list[index];
    if (!item || !(habits ? item.habitId : item.taskId && item.listId)) return 'Обнови приложение и список';
    const target = habits ? { habitId: item.habitId, day } : { taskId: item.taskId, listId: item.listId };
    const key = prefix + ':' + index + ':';
    const editable = !habits && st.protocol === 2;
    if (editable && ['title','due','slot'].includes(action)) {
      return prompt(action, { ...target, title: item.title, version: st.at }, { chat, store, tg, now });
    }
    if (editable && /^p[0-3]$/.test(action)) {
      await store.addInbox(chat, { ...target, type: 'edit', field: 'priority', value: +action[1], at: now });
      return show('Изменение приоритета в очереди.', [back]);
    }
    if (editable && action === 'edit') {
      return show('<b>' + esc(clip(item.title)) + '</b>\nПриоритет · ' + (Number(item.priority) || 'нет') + '\nВыбери поле или новый приоритет.', [
        [button('Название', key + 'title'), button('Дата', key + 'due'), button('Время', key + 'slot')],
        [0,1,2,3].map(p => button(p ? '!'.repeat(p) : 'Без приоритета', key + 'p' + p)),
        [button('← К задаче', key.slice(0,-1))]]);
    }
    if (['done','undone','1','7'].includes(action)) {
      const move = action === '1' || action === '7';
      if (move && habits) return 'Недоступно';
      const due = move && addDays(action === '7' && item.due > day ? item.due : day, +action);
      await store.addInbox(chat, { ...target, title: item.title, at: now, type: move ? 'move' : action, ...(move ? { due } : {}) });
      const undo = move ? [] : [[button('↩ Отменить', key + (action === 'done' ? 'undone' : 'done'))]];
      return show(esc(clip(item.title)) + '\n' + (move ? 'Перенос на ' + date(due) : action === 'done' ? 'Отметка выполнения' : 'Отмена отметки') + ' в очереди. Жду синхронизацию.', [...undo, back]);
    }
    return show('<b>' + esc(clip(item.title)) + '</b>\n' + (habits ? 'Серия · ' + item.streak : esc(clip(item.list)) + ' · ' + date(item.due) + ' ' + esc(clip(item.time))), [
      [item.done ? button('Снять отметку', key + 'undone') : button('✓ Готово', key + 'done')],
      ...editable ? [[button('✏️ Изменить', key + 'edit')]] : [],
      ...habits ? [] : [[button('На завтра', key + '1'), button('+7 дней', key + '7')]], back ]);
  }
  const lines = ['<b>' + (find ? 'Поиск · ' + esc(search.query) : habits ? 'Привычки' : view === 'week' ? 'Неделя' : 'Сегодня') + ' · ' + list.length + '</b>'];
  const keys = [];
  let group;
  list.slice(page * pageSize, (page + 1) * pageSize).forEach((item, i) => {
    const heading = habits ? '' : item.due < day ? 'Просрочено' : item.due === day ? 'Сегодня' : date(item.due);
    if (heading && heading !== group) lines.push('\n<b>' + heading + '</b>');
    group = heading;
    const info = habits ? (item.done ? '✅ ' : '▫️ ') : (item.due < day ? date(item.due) + ' ' : '') + (item.time ? esc(clip(item.time).slice(0,5)) + ' ' : '');
    lines.push((i+1) + '. ' + info + esc(clip(item.title)) + (habits ? ' 🔥 ' + Number(item.streak) : ''));
    if (habits || item.taskId && item.listId) keys.push(button(String(i+1), prefix + ':' + (page * pageSize + i)));
  });
  if (!list.length) lines.push(habits ? 'На сегодня привычек нет' : 'Задач нет');
  if (list.length && !keys.length) lines.push('Для действий нужны актуальные данные из новой версии Спутника.');
  if (keys.length) lines.push('\nВыбери номер, чтобы открыть карточку.');
  lines.push('\n<i>' + status + '</i>');
  const nav = [refresh(view)];
  if (page) nav.unshift(button('←', 'm:' + view + ':' + (page-1)));
  if ((page+1)*pageSize < list.length) nav.push(button('→', 'm:' + view + ':' + (page+1)));
  return show(lines.join('\n'), keys.length ? [keys, nav] : [nav]);
}
