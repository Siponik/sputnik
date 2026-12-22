# Общий бот Спутника

Один Telegram-бот для всех, кто поставил Спутник. Живёт на Cloudflare Workers (бесплатный тариф),
база — Cloudflare D1 `sputnik-bot`. Ключей Google здесь нет: приложение само присылает напоминания и задачи
на неделю (`PUT /state`) и забирает то, что человек написал боту (`GET /inbox`, `POST /ack`).

Личный бот на Apps Script (`reminders/`) продолжает работать как раньше.

- `src/logic.js` — команды, привязка по коду, напоминания (тесты — `tests/shared-bot.test.js`)
- `src/draft.js` — догадка по сообщению (своему или пересланному) и карточка черновика с кнопками, без Telegram и базы (тесты — `tests/draft.test.js`)
- `src/drafts.js` — черновики в чате: пересланное → карточка → «✅ Создать», правка кнопками и текстом, «✅ В Спутнике» после `POST /ack`; таблица `drafts` создаётся сама
- `src/store.js` — таблицы D1 (`schema.sql`)
- `src/brief.js` — утренняя сводка: задачи дня + новости из `https://siponik.github.io/sputnik/news/data.json` (тесты — `tests/bot-brief.test.js`), команда `/brief`
- `src/index.js` — адреса воркера и cron раз в минуту

## Привязка

Человек пишет боту `/start` → бот даёт код из 6 цифр (15 минут) → человек вводит код в Спутнике
(«Настройки» → «Напоминания» → «Telegram») → трекер шлёт `POST /link { code, key }`, где `key` — случайный
ключ, который трекер хранит в слое (`settings.tgbot`). В базе — только sha256 ключа.

## Выкладка (PowerShell, папка `bot`)

```
npx wrangler login
npx wrangler deploy
Get-Content ..\bot-token.txt -Raw | npx wrangler secret put BOT_TOKEN
$sec = -join ((48..57) + (97..122) | Get-Random -Count 32 | % { [char]$_ }); $sec | npx wrangler secret put TG_SECRET
$tok = (Get-Content ..\bot-token.txt -Raw).Trim()
Invoke-RestMethod "https://api.telegram.org/bot$tok/setWebhook" -Method Post -Body @{ url = "<адрес воркера>/tg"; secret_token = $sec; allowed_updates = '["message","callback_query"]' }
```

`bot-token.txt` (токен от @BotFather) исключён `.gitignore` и в репозиторий не попадает.
Таблицы уже созданы; заново — `npx wrangler d1 execute sputnik-bot --remote --file schema.sql`.

## Личный бот владельца

Бот один: тот же, что у личного бота на Apps Script. Вебхук Telegram смотрит на воркер, а сообщения из чата
владельца (`OWNER_CHAT`) воркер пересылает в Apps Script (`OWNER_HOOK` — прежний адрес вебхука
`https://script.google.com/macros/s/…/exec?k=…`, взять из `getWebhookInfo` до переключения). Всё личное
(задачи в Google, /review, /time, сводка) работает как раньше. `apps-script.yml` вебхук на *.workers.dev не трогает.

```
"<id чата>" | npx wrangler secret put OWNER_CHAT
"<прежний адрес вебхука>" | npx wrangler secret put OWNER_HOOK
```

## Меню и очередь в beta

Сначала обновите Worker, затем приложение. Старый клиент присылает списки без идентификаторов. Бот показывает их без кнопок изменения. Чтобы открыть клавиатуру в уже подключённом чате, отправьте /menu.

- /today и /week показывают по шесть задач. Кнопки привязаны к версии снимка и дню.
- /habits показывает запланированные на сегодня привычки и серии. Доступны отметка и отмена.
- /status показывает возраст снимка и длину очереди. Клиент отправляет снимок при изменениях, поэтому возраст снимка может превышать время с последней проверки очереди.
- /settings управляет напоминаниями, подтверждением задач и отключением чата.
- Под напоминаниями можно отложить сигнал на 10, 30 или 60 минут. Перенос задачи на завтра меняет срок при синхронизации.

Таблица bot_receipts создаётся автоматически. Повторные запросы на добавление используют сохранённый номер операции в течение трёх дней. GET /inbox резервирует до 100 записей на минуту. С момента выдачи карточка закрыта для изменения. После сохранения локальных данных клиент подтверждает применённые операции через POST /ack. Отправка в Google проходит через обычную очередь приложения.
