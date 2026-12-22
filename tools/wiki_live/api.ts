// The live viewer's write endpoint. Two routes, both for this machine only:
//   GET  /api/source?id=<article id>  or  ?folder=<folder path>   where the text lives and what it holds now
//   POST /api/save   {kind, key, base, text}                       writes one slot (source.ts) and nothing else
//   POST /api/create {kind: page|folder, ..., dry}                 adds a page type or a folder README entry (create.ts); dry only reports the code
// The file is never named by the caller: it is found from the page id or folder in code/content/wiki (source.ts), so there is no path to
// aim at anything else. A request must come from a loopback address, name a loopback host and (for a POST) carry no foreign origin.
import { createFolder, createPage } from './create';
import { resolve, type SaveRequest, save } from './source';

const LOOPBACK_IP = new Set(['127.0.0.1', '::1', '::ffff:127.0.0.1']);
const LOOPBACK_HOST = new Set(['localhost', '127.0.0.1', '[::1]']);

export function isLocal(req: Request, ip: string | undefined): boolean {
  if (!ip || !LOOPBACK_IP.has(ip)) return false;
  const url = new URL(req.url);
  if (!LOOPBACK_HOST.has(url.hostname)) return false;
  const origin = req.headers.get('origin');
  if (origin !== null) {
    try {
      const o = new URL(origin);
      if (!LOOPBACK_HOST.has(o.hostname) || o.port !== url.port) return false;
    } catch {
      return false;
    }
  }
  return true;
}

const json = (body: unknown, status = 200) =>
  Response.json(body, { status, headers: { 'cache-control': 'no-store' } });

export async function handleApi(
  req: Request,
  ip: string | undefined,
  repo: string,
): Promise<Response | null> {
  const url = new URL(req.url);
  if (!url.pathname.startsWith('/api/')) return null;
  if (!isLocal(req, ip))
    return json(
      { error: 'This endpoint is for the machine running the viewer.' },
      403,
    );

  if (url.pathname === '/api/source' && req.method === 'GET') {
    const id = url.searchParams.get('id');
    const folder = url.searchParams.get('folder');
    try {
      const target = folder !== null ? { folder } : id ? { id } : null;
      if (!target) return json({ error: 'Name an id or a folder.' }, 400);
      return json(resolve(repo, target));
    } catch (e) {
      return json(
        { error: String((e as Error).message ?? e), generated: true },
        404,
      );
    }
  }

  if (url.pathname === '/api/save' && req.method === 'POST') {
    if (!(req.headers.get('content-type') ?? '').startsWith('application/json'))
      return json({ error: 'JSON only.' }, 415);
    let body: Partial<SaveRequest>;
    try {
      body = await req.json();
    } catch {
      return json({ error: 'Not JSON.' }, 400);
    }
    const kinds = ['page', 'readme', 'generated'];
    if (
      !body ||
      !kinds.includes(body.kind as string) ||
      typeof body.key !== 'string' ||
      typeof body.base !== 'string' ||
      typeof body.text !== 'string'
    ) {
      return json({ error: 'Expected {kind, key, base, text}.' }, 400);
    }
    const result = save(repo, body as SaveRequest);
    // The caller needs the outcome and the saved text, not the whole file.
    if (result.ok)
      return json({ ok: true, text: result.text, file: result.file });
    return json(result, 409);
  }

  if (url.pathname === '/api/create' && req.method === 'POST') {
    if (!(req.headers.get('content-type') ?? '').startsWith('application/json'))
      return json({ error: 'JSON only.' }, 415);
    let body: Record<string, unknown>;
    try {
      body = await req.json();
    } catch {
      return json({ error: 'Not JSON.' }, 400);
    }
    const dry = body.dry !== false;
    const str = (k: string) =>
      typeof body[k] === 'string' ? (body[k] as string) : '';
    const result =
      body.kind === 'page'
        ? createPage(
            repo,
            {
              id: str('id'),
              title: str('title'),
              path: str('path'),
              summary: str('summary'),
            },
            dry,
          )
        : body.kind === 'folder'
          ? createFolder(repo, str('path'), dry)
          : { ok: false as const, error: 'Expected kind page or folder.' };
    return json(result, result.ok ? 200 : 409);
  }

  return json({ error: 'No such endpoint.' }, 404);
}
