// Telegram's slash menu is independent of the reply keyboard in menu.js.
// Private chat scope takes precedence over the legacy Apps Script default.
export const commands = [
  ['today', '☀️ Сегодня и просроченные задачи'],
  ['week', '📅 Задачи на неделю'],
  ['search', '🔎 Найти задачу по названию или списку'],
  ['habits', '🔥 Привычки и серии'],
  ['brief', '📰 Утренняя сводка'],
  ['evening', '🌙 Итоги дня'],
  ['menu', '⌨️ Показать клавиатуру'],
  ['status', '🔄 Проверить синхронизацию'],
  ['settings', '⚙️ Настройки бота'],
  ['off', '🔕 Приостановить напоминания'],
  ['on', '🔔 Возобновить напоминания'],
  ['help', '❓ Как пользоваться ботом'],
].map(([command, description]) => ({ command, description }));

const matches = rows => rows?.length === commands.length && commands.every(
  ({ command, description }, i) => rows[i].command === command && rows[i].description === description
);

export async function syncCommands(db, tg, now = Date.now()) {
  await db.prepare('CREATE TABLE IF NOT EXISTS command_menu (id INTEGER PRIMARY KEY, body TEXT, verified INTEGER)').run();
  const saved = await db.prepare('SELECT body, verified FROM command_menu WHERE id=1').first();
  const body = JSON.stringify(commands);
  if (saved?.body === body && now - saved.verified < 86400000) return;
  const scope = { type: 'all_private_chats' };
  const check = async () => matches((await tg('getMyCommands', { scope })).result);
  if (!await check()) {
    await tg('setMyCommands', { scope, commands });
    if (!await check()) throw Error('Telegram не подтвердил меню команд');
  }
  await db.prepare('INSERT OR REPLACE INTO command_menu(id,body,verified) VALUES(1,?,?)').bind(body, now).run();
}
