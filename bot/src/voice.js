// Telegram audio stays in memory. Never log the Telegram file URL (it contains the token).
export async function transcribe(voice, { tg, ai, token, fetchFile = fetch }) {
  const max = 2 * 1024 * 1024;
  if (!ai) throw Error('unavailable');
  if (voice.duration > 90 || voice.file_size > max) throw Error('size');
  const file = (await tg('getFile', { file_id: voice.file_id })).result;
  if (!file?.file_path || file.file_size > max) throw Error('size');
  const response = await fetchFile('https://api.telegram.org/file/bot' + token + '/' + file.file_path);
  if (!response.ok) throw Error('download');
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes.length > max) throw Error('size');
  let binary = '';
  for (let i=0; i<bytes.length; i+=8192) binary += String.fromCharCode(...bytes.subarray(i,i+8192));
  const result = await ai.run('@cf/openai/whisper-large-v3-turbo', { audio: btoa(binary), language: 'ru' });
  return result.text?.trim();
}
