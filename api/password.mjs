const encode = value => new TextEncoder().encode(value)
async function derive(password, salt) {
  const key = await crypto.subtle.importKey('raw', encode(password), 'PBKDF2', false, ['deriveBits'])
  // Workers limits each PBKDF2 operation to 100,000 iterations.
  let input = encode(salt)
  for (let i = 0; i < 6; i++) {
    input = await crypto.subtle.deriveBits({name:'PBKDF2', hash:'SHA-256', salt:input, iterations:100000}, key, 256)
  }
  return new Uint8Array(input)
}

export async function passwordAccount(query, now, ip, body, register) {
  const username = typeof body.username === 'string' ? body.username.trim().toLowerCase() : ''
  if (!/^[a-z0-9_]{3,32}$/.test(username) || typeof body.password !== 'string' ||
      body.password.length < 10 || body.password.length > 256)
    return {status:400, error:'Логин от 3 до 32 символов (a–z, 0–9, _), пароль от 10 до 256 символов'}
  await query('DELETE FROM login_attempts WHERE until_ms<=?', now).run()
  for (const [bucket, max] of [['ip:'+ip, 40], ['name:'+username, 10]]) {
    const row = await query(`INSERT INTO login_attempts VALUES(?,?,1)
      ON CONFLICT(bucket) DO UPDATE SET attempts=attempts+1 RETURNING attempts`, bucket, now+60000).first()
    if (row.attempts > max) return {status:429, error:'Слишком много попыток. Попробуй через минуту'}
  }
  const account = await query('SELECT * FROM password_accounts WHERE username=?', username).first()
  const salt = account?.salt ?? crypto.randomUUID()
  const bytes = await derive(body.password, salt)
  const email = username+'@sputnik.invalid'
  if (register) {
    const subject = 'local:'+crypto.randomUUID()
    const saved = await query(`INSERT INTO password_accounts VALUES(?,?,?,?)
      ON CONFLICT(username) DO NOTHING RETURNING subject`, username, subject, salt, btoa(String.fromCharCode(...bytes))).first()
    return saved ? {subject,email} : {status:409,error:'Логин занят'}
  }
  const expected = atob(account?.verifier ?? '')
  let diff = bytes.length ^ expected.length
  for (let i=0; i<bytes.length; i++) diff |= bytes[i] ^ expected.charCodeAt(i)
  if (!account || diff) return {status:401,error:'Неверный логин или пароль'}
  return {subject:account.subject,email}
}
