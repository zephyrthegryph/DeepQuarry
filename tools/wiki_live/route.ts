// Hash routing for the static wiki: no server rewrite rules, every page has a deep link.
//   #/ or empty      the home (the root folder's README and listing)
//   #/folder/<path>  a folder ("#/folder/Medical/Conditions")
//   #/<id>           an article ("#/med/cond/concussion")

export type Route =
  | { kind: 'home' }
  | { kind: 'folder'; path: string }
  | { kind: 'article'; id: string };

export function parseRoute(hash: string): Route {
  let h = hash.startsWith('#') ? hash.slice(1) : hash;
  if (h.startsWith('/')) h = h.slice(1);
  try {
    h = decodeURIComponent(h);
  } catch {
    // A malformed escape: use the text as it came.
  }
  if (!h) return { kind: 'home' };
  if (h === 'folder' || h === 'folder/') return { kind: 'home' };
  if (h.startsWith('folder/')) {
    const path = h.slice('folder/'.length).replace(/\/+$/, '');
    return path ? { kind: 'folder', path } : { kind: 'home' };
  }
  return { kind: 'article', id: h };
}

export function routeHash(route: Route): string {
  const enc = (s: string) => s.split('/').map(encodeURIComponent).join('/');
  switch (route.kind) {
    case 'home':
      return '#/';
    case 'folder':
      return `#/folder/${enc(route.path)}`;
    case 'article':
      return `#/${enc(route.id)}`;
  }
}
